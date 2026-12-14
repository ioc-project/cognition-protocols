//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! The A2A binding: `a2a_binding` holds what `docs/protocols/accord/a2a-binding.md` fixes, and the fixtures of `tests/fixtures/a2a` are Parts
//! and the AgentCard skill that a host compares its A2A types with.
//!
//! The Parts are what a session writes: `generate` drives one through every phase, and takes each request from the session and each
//! reply from the answer a specialist gives it. `UPDATE_FIXTURES=1 cargo test --test a2a_binding` writes the files; a normal run compares them.
//!
//! The binding document is outside the crate. When it is missing, the tests that read it say so and pass, unless the variable `CI` is set.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ioc_accord::a2a_binding::{is_media_type, skill, MEDIA_TYPE, SKILL_ID};
use ioc_accord::messages::{find_check, reply_check};
use ioc_accord::session::{InitArgs, Session};
use serde_json::{json, Value};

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
    let path = root_file("docs/protocols/accord/a2a-binding.md")?;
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
fn the_parts_of_the_document_are_an_accord_request_and_the_reply_to_it() {
    let Some(doc) = doc() else { return };
    let parts: Vec<Value> = fenced(&doc, "json")
        .iter()
        .map(|b| serde_json::from_str::<Value>(b).expect("a JSON block"))
        .filter(|v| v["mediaType"].is_string())
        .collect();
    assert_eq!(parts.len(), 2, "the request and the reply of the document");
    let text = |i: usize| {
        assert!(is_media_type(parts[i]["mediaType"].as_str().unwrap()));
        parts[i]["text"].as_str().unwrap().to_string()
    };
    let (request, reply) = (text(0), text(1));
    // the check of the example is a placeholder, the same as in the receiver skill and in the guidance: its form is what is checked
    let (head, _) = request.split_once("\n\n").expect("a header, a blank line and a body");
    assert!(find_check(head).is_some_and(|c| c.len() == 8), "a delivery header with a check");
    assert_eq!(reply.lines().next(), Some(head), "the reply echoes the header");
    assert!(serde_json::from_str::<Value>(reply.split_once("\n\n").unwrap().1).unwrap().is_object(), "the reply is a JSON object");
}

// ----------------------------------------------------------------------------------------------------------------------------------
// the fixtures
// ----------------------------------------------------------------------------------------------------------------------------------

fn part(text: &str) -> Value {
    json!({"text": text, "mediaType": MEDIA_TYPE})
}

fn json_text(v: &Value) -> String {
    format!("{}\n", serde_json::to_string_pretty(v).unwrap())
}

/// The reply of a specialist to a phase request: the delivery line echoed, a blank line, and the object the handler specifies.
fn reply_to(request: &str, body: &Value) -> String {
    let line = request.lines().next().unwrap();
    format!("{line}\n\n{body}")
}

/// A session driven through every phase, with the Parts it sends and the Parts it gets, by file name under `fixtures/a2a`.
fn generate() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut put = |name: &str, text: &str| files.insert(format!("{name}.json"), json_text(&part(text)));

    let mut s = Session::new();
    let out = s
        .init(&InitArgs {
            specialists: "telemetry,ops".into(),
            key_terms: "error_rate,latency".into(),
            task: "cut the error rate of checkout".into(),
            state_id: Some("a1b2c3d4".into()),
            ..InitArgs::default()
        })
        .unwrap();
    let mut messages = out["messages"].clone();
    let both = |messages: &Value| ["telemetry", "ops"].map(|a| messages[a].as_str().unwrap().to_string());

    // CONVENE
    let [request, _] = both(&messages);
    put("convene-request", &request);
    let reply = reply_to(
        &request,
        &json!({"agent": "telemetry", "roles": ["sre"], "capabilities": ["metrics"], "access_scopes": ["read"], "holdings_summary": "dashboards"}),
    );
    put("convene-reply", &reply);
    s.handle("telemetry", &reply, None, None).unwrap();
    let [_, ops] = both(&messages);
    messages = s.handle("ops", &reply_to(&ops, &json!({"agent": "ops", "roles": ["dev"]})), None, None).unwrap()["messages"].clone();

    // FRAME, two rounds; the fixtures are those of the first
    for round in 0..2 {
        let [request, ops] = both(&messages);
        let atoms = json!({"agent": "telemetry", "atoms": [{"text": "error rate too high", "type": "objective"}]});
        let reply = reply_to(&request, &atoms);
        if round == 0 {
            put("frame-request", &request);
            put("frame-reply", &reply);
        }
        s.handle("telemetry", &reply, None, None).unwrap();
        let atoms = json!({"agent": "ops", "atoms": [{"text": "Error rate too high!"}, {"text": "deploys are slow"}]});
        messages = s.handle("ops", &reply_to(&ops, &atoms), None, None).unwrap()["messages"].clone();
    }

    // GROUND: the two definitions of `latency` are near, not equal, so the merge asks for CLARIFY
    let [request, ops] = both(&messages);
    put("ground-request", &request);
    let units = json!({"error_rate": "fraction 0-1", "latency": "time in milliseconds taken to answer one request"});
    let reply = reply_to(&request, &json!({"agent": "telemetry", "units": units}));
    put("ground-reply", &reply);
    s.handle("telemetry", &reply, Some(json!(["the error rate of checkout"])), Some(json!(["error rate too high"]))).unwrap();
    let units = json!({"error_rate": "fraction 0-1", "latency": "time in seconds between a request and its response"});
    let out = s.handle("ops", &reply_to(&ops, &json!({"agent": "ops", "units": units})), None, None).unwrap();
    assert_eq!(out["phase"], "clarify", "the definitions of latency must be in the near-match band: {out}");
    messages = out["messages"].clone();

    // CLARIFY
    let [request, ops] = both(&messages);
    put("clarify-request", &request);
    let extended = json!({"agent": "telemetry", "term": "latency", "extended_definition": "the time from the request to the last byte",
                          "distinguishing_context": "measured at the edge, for the client"});
    let reply = reply_to(&request, &extended);
    put("clarify-reply", &reply);
    s.handle("telemetry", &reply, None, None).unwrap();
    let extended = json!({"agent": "ops", "term": "latency", "extended_definition": "the time the service spends on one request",
                          "distinguishing_context": "measured inside the service"});
    messages = s.handle("ops", &reply_to(&ops, &extended), None, None).unwrap()["messages"].clone();

    // VERIFY
    let [request, ops] = both(&messages);
    put("verify-request", &request);
    let holds = json!({"agent": "telemetry", "holds": ["the error rate of checkout"],
                       "checks": [{"criterion": "error rate under 1% over a day", "covers": ["error rate too high"]}]});
    let reply = reply_to(&request, &holds);
    put("verify-reply", &reply);
    s.handle("telemetry", &reply, None, None).unwrap();
    let out = s.handle("ops", &reply_to(&ops, &json!({"agent": "ops", "holds": [], "checks": []})), None, None).unwrap();
    assert_eq!(out["status"], "LOCKED");

    // EXECUTION: no delivery header, and a reply that is free text
    let assignment = "report the error rate of checkout over the last day";
    let request = s.execution_message("telemetry", assignment).unwrap()["message"].as_str().unwrap().to_string();
    put("execution-request", &request);
    put("execution-reply", "LOCK_STATUS: RECEIVED\n\nThe error rate of checkout over the last day is 0.4%.");

    files.insert("skill.json".to_string(), json_text(&skill()));
    files
}

#[test]
fn a_request_carries_the_check_of_its_body_and_a_reply_echoes_the_header() {
    let files = generate();
    let text_of = |name: &str| -> String {
        let value: Value = serde_json::from_str(&files[&format!("{name}.json")]).unwrap();
        assert!(is_media_type(value["mediaType"].as_str().unwrap()), "{name}: the media type");
        value["text"].as_str().unwrap().to_string()
    };
    for phase in ["convene", "frame", "ground", "clarify", "verify"] {
        let (request, reply) = (text_of(&format!("{phase}-request")), text_of(&format!("{phase}-reply")));
        let (head, body) = request.split_once("\n\n").expect("a header, a blank line and a body");
        assert_eq!(find_check(head), Some(reply_check(body).as_str()), "{phase}: the check of the body");
        assert_eq!(reply.lines().next(), Some(head), "{phase}: the reply echoes the header");
        assert_eq!(reply.lines().nth(1), Some(""), "{phase}: a blank line, then the object");
        assert!(serde_json::from_str::<Value>(reply.split_once("\n\n").unwrap().1).unwrap().is_object(), "{phase}: a JSON object");
    }
    // the execution request and its reply carry no header
    assert!(find_check(&text_of("execution-request")).is_none());
    assert!(text_of("execution-request").starts_with("EXECUTION_REQUEST\n\n"));
    assert!(text_of("execution-reply").starts_with("LOCK_STATUS: RECEIVED\n\n"));
}

/// `generate` hands each reply to `Session::handle`, which refuses a wrong check or a reply without the keys of its phase: that every
/// reply is accepted is what lets it run to the lock.
#[test]
fn the_fixtures_cover_each_phase_with_a_request_and_a_reply() {
    let files = generate();
    for phase in ["convene", "frame", "ground", "clarify", "verify", "execution"] {
        for side in ["request", "reply"] {
            assert!(files.contains_key(&format!("{phase}-{side}.json")), "no {phase}-{side}");
        }
    }
    assert!(files["execution-reply.json"].contains("LOCK_STATUS: RECEIVED"));
}

#[test]
fn the_files_are_what_the_session_writes() {
    let files = generate();
    let Some(dir) = root_file("packages/ioc-accord-rs/tests/fixtures") else { return };
    let dir = dir.join("a2a");
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, content) in &files {
            std::fs::write(dir.join(name), content).unwrap();
        }
        eprintln!("{} fixtures written to {}", files.len(), dir.display());
    }
    let mut differences = Vec::new();
    for (name, content) in &files {
        match std::fs::read_to_string(dir.join(name)) {
            Err(_) => differences.push(format!("{name}: the file is missing")),
            Ok(on_disk) if &on_disk != content => differences.push(format!("{name}: differs from what the session writes")),
            Ok(_) => {}
        }
    }
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if !files.contains_key(&name) {
                differences.push(format!("{name}: not written by the session"));
            }
        }
    }
    assert!(differences.is_empty(), "{} fixtures differ:\n  {}", differences.len(), differences.join("\n  "));
}
