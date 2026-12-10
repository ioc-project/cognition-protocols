//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! The A2A binding: `a2a_binding` holds what `docs/protocols/concord/a2a-binding.md` fixes, and the fixtures of `spec/fixtures/a2a` are Parts
//! and the AgentCard skill that a host compares its A2A types with.
//!
//! The document and the fixtures are outside the crate. When they are missing, the tests that read them say so and pass, unless the
//! variable `CI` is set; what is built in memory is checked in every case.

use std::path::{Path, PathBuf};

use ioc_concord::a2a_binding::{is_media_type, skill, MEDIA_TYPE, SKILL_ID};
use ioc_concord::wire::{check_ok, locate, parse_message, peek};
use serde_json::Value;

fn root_file(relative: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(relative);
    if path.exists() {
        return Some(path);
    }
    assert!(std::env::var_os("CI").is_none(), "{} is missing, and this is a CI run: it must be there", path.display());
    eprintln!("{} is missing: nothing to check", path.display());
    None
}

/// The bodies of the fenced blocks of `markdown` whose opening line is ```` ```<lang> ````.
fn fenced(markdown: &str, lang: &str) -> Vec<String> {
    let (mut blocks, mut current) = (Vec::new(), None::<String>);
    for line in markdown.lines() {
        match (&mut current, line.trim_start()) {
            (None, l) if l == format!("```{lang}") => current = Some(String::new()),
            (Some(_), "```") => blocks.extend(current.take()),
            (Some(body), _) => {
                body.push_str(line);
                body.push('\n');
            }
            (None, _) => {}
        }
    }
    blocks
}

fn doc() -> Option<String> {
    let path = root_file("docs/protocols/concord/a2a-binding.md")?;
    Some(std::fs::read_to_string(path).expect("the binding document"))
}

#[test]
fn the_media_type_line_of_the_document_is_the_constant() {
    let Some(doc) = doc() else { return };
    let blocks: Vec<String> =
        fenced(&doc, "").into_iter().map(|b| b.trim().to_string()).filter(|b| b.starts_with("application/")).collect();
    assert_eq!(blocks, [MEDIA_TYPE], "the document must show the media type once, as the one line of a block");
}

#[test]
fn the_skill_of_the_document_is_the_skill_of_the_library() {
    let Some(doc) = doc() else { return };
    let objects: Vec<Value> = fenced(&doc, "json").iter().map(|b| serde_json::from_str(b).expect("a JSON block")).collect();
    let skills: Vec<&Value> = objects.iter().filter(|v| v["id"] == SKILL_ID).collect();
    assert_eq!(skills.len(), 1, "one block of the document is the skill");
    assert_eq!(*skills[0], skill());
    let card = objects.iter().find(|v| v["skills"].is_array()).expect("the complete AgentCard example");
    assert_eq!(card["skills"], Value::Array(vec![skill()]), "the skill of the AgentCard example");
}

#[test]
fn the_part_of_the_document_is_a_concord_message() {
    let Some(doc) = doc() else { return };
    let part: Value = fenced(&doc, "json")
        .iter()
        .map(|b| serde_json::from_str::<Value>(b).expect("a JSON block"))
        .find(|v| v["mediaType"].is_string())
        .expect("the Part of the document");
    assert!(is_media_type(part["mediaType"].as_str().unwrap()));
    let text = part["text"].as_str().unwrap();
    assert_eq!(locate(text).as_deref(), Ok(text), "the text is one document");
}

fn a2a_dir() -> Option<PathBuf> {
    root_file("protocols/concord/spec/fixtures/a2a")
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).expect("JSON")
}

#[test]
fn the_skill_fixture_is_the_skill() {
    let Some(dir) = a2a_dir() else { return };
    assert_eq!(read(&dir.join("skill.json")), skill());
}

#[test]
fn each_part_fixture_carries_the_document_of_a_wire_fixture_verbatim() {
    let Some(dir) = a2a_dir() else { return };
    let wire = dir.join("../wire");
    let mut kinds = std::collections::BTreeSet::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Some(stem) = name.strip_prefix("part-").and_then(|n| n.strip_suffix(".json")) else { continue };
        seen += 1;
        let part = read(&path);
        assert_eq!(part.as_object().unwrap().len(), 2, "{name}: a Part of `text` and `mediaType`");
        assert!(is_media_type(part["mediaType"].as_str().unwrap()), "{name}: the media type");
        let text = part["text"].as_str().unwrap();
        let on_wire = std::fs::read_to_string(wire.join(format!("{stem}.xml"))).expect("the wire fixture of the Part");
        assert_eq!(text, on_wire.trim_end_matches('\n'), "{name}: the text is the wire fixture, as it is");
        assert_eq!(locate(text).as_deref(), Ok(text), "{name}: one document");
        // an error, a resend and a cancel carry no `check`
        let has_check = peek(text).is_some_and(|root| root.attr("check").is_some());
        assert!(!has_check || check_ok(text), "{name}: the check holds");
        let schema = serde_json::json!({"description": "a short plan, in lower case", "pattern": "^[a-z ]+$", "maxLength": 80});
        let message = parse_message(text, (!stem.starts_with("init")).then_some(&schema)).unwrap_or_else(|e| panic!("{name}: {e}"));
        kinds.insert(message.kind().as_str());
    }
    assert_eq!(seen, 10, "a Part for each message of the wire fixtures");
    for kind in ["init", "init-reply", "score", "repair", "result", "error", "resend", "cancel"] {
        assert!(kinds.contains(kind), "no Part fixture of the kind {kind}: {kinds:?}");
    }
}
