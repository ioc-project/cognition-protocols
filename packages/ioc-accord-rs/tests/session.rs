//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! A session end to end: self-driving through every phase, the delivery checks and what a failed command keeps, and the commands of
//! the phase-by-phase mode.

use ioc_accord::messages::find_check;
use ioc_accord::session::{InitArgs, Session};
use serde_json::{json, Value};

fn start(specialists: &str, key_terms: &str) -> (Session, Value) {
    let mut s = Session::new();
    let out = s
        .init(&InitArgs {
            specialists: specialists.into(),
            key_terms: key_terms.into(),
            action_tool: "deploy".into(),
            task: "cut the p95 latency".into(),
            state_id: Some("0badcafe".into()),
        })
        .unwrap();
    (s, out)
}

/// The reply of an agent to the message it was sent: the delivery line echoed, then the body.
fn answer(message: &Value, body: Value) -> String {
    let line = message.as_str().unwrap().lines().next().unwrap();
    format!("{line}\n{body}")
}

#[test]
fn a_self_driving_session_runs_from_convene_to_the_locked_contract() {
    let (mut s, out) = start("ops,dev", "latency");
    assert_eq!(out["status"], "SEND");
    assert_eq!(out["awaiting"], json!(["ops", "dev"]));
    assert_eq!(s.state()["state_id"], "0badcafe");
    assert!(out["messages"]["ops"].as_str().unwrap().starts_with("<accord-delivery state=\"0badcafe\" check=\""));

    let mut messages = out["messages"].clone();
    s.handle("ops", &answer(&messages["ops"], json!({"agent": "ops", "roles": ["sre"]})), None, None).unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "roles": ["SRE "]})), None, None).unwrap();
    assert_eq!(out["phase"], "frame_0");
    assert_eq!(out["flagged_items"], json!(["duplicate exclusive role 'sre' claimed by ['ops', 'dev']"]));
    messages = out["messages"].clone();

    for round in 0..2 {
        let a = json!({"agent": "ops", "atoms": [{"text": "p95 latency too high", "type": "risk"}]});
        let b = json!({"agent": "dev", "atoms": [{"text": "P95 latency too high!"}, {"text": "deploys are slow"}]});
        s.handle("ops", &answer(&messages["ops"], a), None, None).unwrap();
        let out = s.handle("dev", &answer(&messages["dev"], b), None, None).unwrap();
        assert_eq!(out["round"], round + 1);
        messages = out["messages"].clone();
    }
    assert_eq!(s.phase_key().unwrap(), "ground");
    assert_eq!(s.state()["frame"][0]["support"], 2);

    s.handle("ops", &answer(&messages["ops"], json!({"agent": "ops", "units": {"latency": "milliseconds"}})), None, None).unwrap();
    // the frame has no `objective` atom to take the lists from: they go to the call that completes GROUND, where the VERIFY requests
    // are built, and VERIFY is not skipped
    let rk = Some(json!(["k1", "k2"]));
    let oc = Some(json!(["p95 under 200ms"]));
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "units": {"latency": "ms"}})), rk, oc).unwrap();
    assert_eq!(out["phase"], "verify");
    messages = out["messages"].clone();

    let a = json!({"agent": "ops", "holds": ["k1"], "checks": [{"criterion": "load test", "covers": ["p95 under 200ms"]}]});
    s.handle("ops", &answer(&messages["ops"], a), None, None).unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "holds": [], "checks": []})), None, None).unwrap();
    assert_eq!(out["status"], "LOCKED");
    let contract = &out["locked_intent_contract"];
    assert_eq!(contract["status"], "INTENT-LOCKED");
    assert_eq!(contract["verifiable_objective"]["owners"], json!({"k1": "ops"}));
    assert_eq!(out["gaps"], json!(["k2"]));
    // both were given to `handle`, so there is nothing to say about coverage
    assert!(!contract["flagged_items"].as_array().unwrap().iter().any(|f| f.as_str().is_some_and(|s| s.starts_with("coverage_untested"))));

    let exec = s.execution_message("dev", "  ship it \n").unwrap();
    assert!(exec["message"].as_str().unwrap().ends_with("ASSIGNMENT: ship it"));
    let again = s.handle("ops", "anything", None, None).unwrap();
    assert_eq!(again, json!({"status": "LOCKED", "phase": "locked", "awaiting": [], "messages": {}}));

    // the state file reads back to the same session
    assert_eq!(Session::load(&s.dump()).unwrap(), s);
}

#[test]
fn a_missing_check_is_refused_once_and_the_count_survives_the_refusal() {
    let (mut s, _) = start("ops", "");
    let body = json!({"agent": "ops", "roles": []}).to_string();
    let err = s.handle("ops", &body, None, None).unwrap_err();
    assert!(err.is_refusal());
    assert_eq!(s.state()["check_fail"], json!({"convene:ops": 1}));
    assert!(err.hint().starts_with("The reply is missing"));

    let out = s.handle("ops", &body, None, None).unwrap();
    assert_eq!(out["phase"], "frame_0");
    assert_eq!(s.state()["check_fail"], json!({}));
    assert_eq!(s.state()["handle_replies"]["convene"]["ops"], body);
}

#[test]
fn a_wrong_check_or_a_reply_of_the_wrong_shape_changes_nothing() {
    let (mut s, out) = start("ops", "");
    let before = s.clone();
    let wrong = "<accord-delivery state=\"x\" check=\"deadbeef\"></accord-delivery>\n{\"agent\": \"ops\", \"roles\": []}";
    let err = s.handle("ops", wrong, Some(json!(["k"])), None).unwrap_err();
    assert!(!err.is_refusal());
    assert!(err.message().contains("does not match its check (expected"));
    assert_eq!(s, before);

    let check = find_check(out["messages"]["ops"].as_str().unwrap()).unwrap().to_string();
    let summary = format!("<accord-delivery check=\"{check}\">\n{{\"agent\": \"ops\", \"summary\": \"fine\"}}");
    let err = s.handle("ops", &summary, None, None).unwrap_err();
    assert_eq!(
        err.message(),
        "handle: the reply from ops carries none of the agent-card fields. CONVENE needs an agent card: `agent`, plus `roles`, \
         `capabilities`, `access_scopes` and `holdings_summary`. Nothing was recorded."
    );
    assert_eq!(s, before);
}

#[test]
fn a_reply_nested_beyond_any_limit_is_refused_like_any_reply_that_is_not_an_object() {
    let (mut s, out) = start("ops", "");
    let line = out["messages"]["ops"].as_str().unwrap().lines().next().unwrap().to_string();
    // the object between the first `{` and the last `}` is what the reader tries when the whole text is not JSON
    let reply = format!("{line}\n{{\"agent\": \"ops\", \"x\": {}}}", "[".repeat(200_000));
    let before = s.clone();
    let err = s.handle("ops", &reply, None, None).unwrap_err();
    assert!(err.message().contains("is not a JSON object"), "{err}");
    assert_eq!(s, before);
}

#[test]
fn handle_needs_a_task() {
    let mut s = Session::new();
    let err = s.handle("a", "x", None, None).unwrap_err();
    assert_eq!(err.message(), "handle: no task in state — run init --task first");
    assert!(err.hint().starts_with("Run `init` first"));
}

#[test]
fn the_phase_by_phase_commands_build_the_same_contract() {
    let mut s = Session::new();
    let out = s.init(&InitArgs { specialists: "ops, dev,".into(), key_terms: "latency".into(), ..InitArgs::default() }).unwrap();
    assert_eq!(out["next_command"], "roster");
    assert!(out.get("messages").is_none());
    assert_eq!(s.state()["state_id"], "");

    s.roster(&json!(["{\"agent\": \"ops\"}", {"agent": "dev", "roles": ["x"]}])).unwrap();
    let err = s.frame(&json!(["prose"])).unwrap_err();
    assert!(err.message().starts_with("frame: none of the responses"));
    assert_eq!(s.state()["frame_rounds"], 0);
    let out = s.frame(&json!([{"agent": "ops", "atoms": [{"text": "a"}, {"text": "b"}, {"text": "c"}, {"text": "d"}]}])).unwrap();
    assert_eq!(out["coverage"], json!({"good_turing_missing_mass": 1.0, "chao1": 10.0, "coverage": 0.0}));
    assert_eq!(out["next_command"], "frame");

    let err = s.glossary(&json!(["prose"]), None).unwrap_err();
    assert!(err.message().contains("(latency)"));
    let out = s.glossary(&json!([{"agent": "ops", "units": {"latency": "ms"}}]), None).unwrap();
    assert_eq!(out["next_command"], "verify");

    let out = s.verify(&json!([{"agent": "ops", "holds": ["k1"]}]), None, None).unwrap();
    assert_eq!(out["knowledge_map"], json!([{"item": "k1", "held_by": ["ops"], "gap": false}]));
    let flagged = &out["locked_intent_contract"]["flagged_items"];
    assert!(flagged.as_array().unwrap().iter().any(|f| f == "fragile_frame: all 4 atoms are unverified singletons"));
    assert!(out["next"]["note"].as_str().unwrap().ends_with("then call the action tool once the replies arrive"));
    assert_eq!(s.lock().unwrap(), out["locked_intent_contract"]);
    assert_eq!(s.status().unwrap()["locked"], true);
}

// A task status that carries no ACCORD Part (the A2A binding) reaches `handle` as an empty reply: no delivery header, so it is the case
// of a reply that does not echo it. The tests are in FRAME: the roster merge of CONVENE writes the defects of the roster over the list, so
// a defect recorded there does not outlive the phase.

/// A session of one specialist that has answered CONVENE and is in the first round of FRAME.
fn in_frame() -> Session {
    let (mut s, out) = start("ops", "");
    let out = s.handle("ops", &answer(&out["messages"]["ops"], json!({"agent": "ops", "roles": ["sre"]})), None, None).unwrap();
    assert_eq!(out["phase"], "frame_0");
    s
}

#[test]
fn an_empty_reply_is_a_reply_without_a_delivery_header_refused_once_then_recorded_with_a_defect() {
    let mut s = in_frame();
    let err = s.handle("ops", "", None, None).unwrap_err();
    assert!(err.is_refusal());
    assert!(err.message().contains("carried no `<accord-delivery>` check line"), "{}", err.message());
    assert_eq!(s.state()["check_fail"], json!({"frame_0:ops": 1}));
    assert_eq!(s.state()["defects"], json!([]), "nothing is recorded the first time");
    assert!(s.state()["handle_replies"].get("frame_0").is_none());

    s.handle("ops", "", None, None).unwrap();
    assert_eq!(s.state()["check_fail"], json!({}));
    assert_eq!(s.state()["handle_replies"]["frame_0"]["ops"], "", "the empty reply is the answer, and it contributes nothing");
    let defects = s.state()["defects"].as_array().unwrap();
    assert_eq!(defects.len(), 1);
    assert_eq!(
        (&defects[0]["kind"], &defects[0]["agent"], &defects[0]["phase"]),
        (&json!("unverified_reply"), &json!("ops"), &json!("frame_0"))
    );
}

#[test]
fn an_empty_reply_is_counted_with_the_replies_that_lack_the_header() {
    let mut s = in_frame();
    let body = json!({"agent": "ops", "atoms": []}).to_string();
    // the first attempt is refused whatever it is; the second, a reply of whitespace only, is then recorded as an empty reply
    assert!(s.handle("ops", &body, None, None).unwrap_err().is_refusal());
    s.handle("ops", " \n\t ", None, None).unwrap();
    assert_eq!(s.state()["handle_replies"]["frame_0"]["ops"], "");
    assert_eq!(s.state()["defects"].as_array().unwrap().len(), 1);
}

// A host that runs the initiator with no model: the key terms are given by the caller, the lists VERIFY works from are taken from the
// problem frame by the session, and the run stops at the lock, with no assignment and no EXECUTION request.

/// The text of a list of a VERIFY request (`REQUIRED_KNOWLEDGE`, `OBJECTIVE_CLAUSES`).
fn list_in(message: &Value, label: &str) -> Value {
    let text = message.as_str().unwrap();
    let start = text.find(&format!("{label}: ")).unwrap_or_else(|| panic!("no {label}")) + label.len() + 2;
    let end = start + text[start..].find("\n\n").unwrap();
    serde_json::from_str(&text[start..end]).unwrap()
}

/// A session of two specialists that has run CONVENE and two rounds of FRAME with `ops_atoms` and `dev_atoms`, and is in GROUND.
/// The messages of GROUND come back with it.
fn in_ground(ops_atoms: Value, dev_atoms: Value) -> (Session, Value) {
    let (mut s, out) = start("ops,dev", "latency");
    let mut messages = out["messages"].clone();
    s.handle("ops", &answer(&messages["ops"], json!({"agent": "ops", "roles": ["sre"]})), None, None).unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "roles": ["dev"]})), None, None).unwrap();
    messages = out["messages"].clone();
    for _ in 0..2 {
        s.handle("ops", &answer(&messages["ops"], json!({"agent": "ops", "atoms": ops_atoms})), None, None).unwrap();
        let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "atoms": dev_atoms})), None, None).unwrap();
        messages = out["messages"].clone();
    }
    assert_eq!(s.phase_key().unwrap(), "ground");
    (s, messages)
}

/// The two replies that complete GROUND, the second with the lists given to `handle`.
fn ground(s: &mut Session, messages: &Value, lists: Option<(Value, Value)>) -> Value {
    s.handle("ops", &answer(&messages["ops"], json!({"agent": "ops", "units": {"latency": "ms"}})), None, None).unwrap();
    let (rk, oc) = lists.unzip();
    s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "units": {"latency": "ms"}})), rk, oc).unwrap()
}

fn flagged(contract: &Value) -> Vec<&str> {
    contract["flagged_items"].as_array().unwrap().iter().filter_map(Value::as_str).collect()
}

fn typical_atoms() -> (Value, Value) {
    let ops = json!([
        {"text": "p95 latency below 200ms", "type": "objective"},
        {"text": "no downtime during the change", "type": "constraint"},
        {"text": "the deploy pipeline is healthy", "type": "assumption"},
        {"text": "the current p95 per service", "type": "required-knowledge"}
    ]);
    let dev = json!([
        {"text": "p95 latency below 200ms", "type": "objective"},
        {"text": "a rollback script", "type": "deliverable"},
        {"text": "error rate under 1 percent", "type": "objective"}
    ]);
    (ops, dev)
}

#[test]
fn a_run_with_no_model_takes_the_verify_lists_from_the_frame_and_ends_at_the_lock() {
    let (ops, dev) = typical_atoms();
    let (mut s, messages) = in_ground(ops, dev);

    // `handle` is given no list: the VERIFY requests carry the `objective` and `required-knowledge` atoms of the frame
    let out = ground(&mut s, &messages, None);
    assert_eq!(out["phase"], "verify");
    for agent in ["ops", "dev"] {
        let message = &out["messages"][agent];
        assert_eq!(list_in(message, "OBJECTIVE_CLAUSES"), json!(["p95 latency below 200ms", "error rate under 1 percent"]));
        assert_eq!(list_in(message, "REQUIRED_KNOWLEDGE"), json!(["the current p95 per service"]));
    }
    let messages = out["messages"].clone();

    let a = json!({"agent": "ops", "holds": ["the current p95 per service"],
                   "checks": [{"criterion": "load test", "covers": ["p95 latency below 200ms"]}]});
    s.handle("ops", &answer(&messages["ops"], a), None, None).unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "holds": [], "checks": []})), None, None).unwrap();

    // the run ends here: the contract is locked, and the caller reports it (`execution_message` is never called)
    assert_eq!(out["status"], "LOCKED");
    let contract = &out["locked_intent_contract"];
    assert_eq!(contract["status"], "INTENT-LOCKED");
    let checks = contract["verifiable_objective"]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0]["assigned_to"], "ops");
    assert_eq!(contract["verifiable_objective"]["owners"], json!({"the current p95 per service": "ops"}));
    assert!(
        !flagged(contract).iter().any(|f| f.starts_with("coverage_untested") || f.starts_with("verify_skipped")),
        "{:?}",
        flagged(contract)
    );
    assert_eq!(s.status().unwrap()["locked"], true);
}

#[test]
fn a_frame_with_objectives_and_no_required_knowledge_still_records_the_untested_knowledge() {
    let objectives = json!([{"text": "p95 latency below 200ms", "type": "objective"}]);
    let (mut s, messages) = in_ground(objectives.clone(), objectives);
    let out = ground(&mut s, &messages, None);
    assert_eq!(list_in(&out["messages"]["ops"], "REQUIRED_KNOWLEDGE"), json!([]));
    let messages = out["messages"].clone();
    let a = json!({"agent": "ops", "holds": [], "checks": [{"criterion": "load test", "covers": ["p95 latency below 200ms"]}]});
    s.handle("ops", &answer(&messages["ops"], a), None, None).unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "holds": [], "checks": []})), None, None).unwrap();
    let contract = &out["locked_intent_contract"];
    let flagged = flagged(contract);
    assert!(flagged.iter().any(|f| f.starts_with("coverage_untested") && f.contains("--required-knowledge")), "{flagged:?}");
    assert!(!flagged.iter().any(|f| f.contains("--objective-clauses")), "{flagged:?}");
}

#[test]
fn the_lists_given_to_handle_are_used_as_they_are_and_the_frame_fills_the_one_that_is_not() {
    let (ops, dev) = typical_atoms();
    let (mut s, messages) = in_ground(ops, dev);
    // an empty list is not given; the other one wins over what the frame would have said
    let out = ground(&mut s, &messages, Some((json!([]), json!(["error rate under 1 percent"]))));
    let message = &out["messages"]["ops"];
    assert_eq!(list_in(message, "OBJECTIVE_CLAUSES"), json!(["error rate under 1 percent"]));
    assert_eq!(list_in(message, "REQUIRED_KNOWLEDGE"), json!(["the current p95 per service"]));
}

#[test]
fn verify_in_the_phase_by_phase_mode_takes_the_lists_from_the_frame_too() {
    let (mut s, _) = start("ops,dev", "latency");
    s.roster(&json!([{"agent": "ops"}, {"agent": "dev"}])).unwrap();
    let (ops, dev) = typical_atoms();
    for _ in 0..2 {
        s.frame(&json!([{"agent": "ops", "atoms": ops}, {"agent": "dev", "atoms": dev}])).unwrap();
    }
    s.glossary(&json!([{"agent": "ops", "units": {"latency": "ms"}}, {"agent": "dev", "units": {"latency": "ms"}}]), None).unwrap();
    let out = s
        .verify(
            &json!([
                {"agent": "ops", "holds": ["the current p95 per service"], "checks": [{"criterion": "t", "covers": ["p95 latency below 200ms"]}]},
                {"agent": "dev", "holds": [], "checks": []}
            ]),
            None,
            None,
        )
        .unwrap();
    assert_eq!(out["knowledge_map"], json!([{"item": "the current p95 per service", "held_by": ["ops"], "gap": false}]));
    assert_eq!(out["unverifiable_clauses"], json!(["error rate under 1 percent"]));
    assert!(!flagged(&out["locked_intent_contract"]).iter().any(|f| f.starts_with("coverage_untested")));
}

// A frame with no `objective` and no `required-knowledge` atom leaves VERIFY nothing to claim or to check.

fn frame_without_what_to_verify() -> Value {
    json!([{"text": "no downtime during the change", "type": "constraint"}, {"text": "a rollback script", "type": "deliverable"}])
}

#[test]
fn verify_is_skipped_when_the_frame_has_nothing_to_claim_or_to_check() {
    let (mut s, messages) = in_ground(frame_without_what_to_verify(), frame_without_what_to_verify());
    let out = ground(&mut s, &messages, None);

    // the reply that completes GROUND locks the contract: no VERIFY request is built
    assert_eq!(out["status"], "LOCKED");
    assert_eq!(out["phase"], "locked");
    assert_eq!(out["messages"], json!({}));
    assert_eq!(out["verify_skipped"], true);
    let contract = &out["locked_intent_contract"];
    assert_eq!(contract["status"], "INTENT-LOCKED");
    assert_eq!(contract["verifiable_objective"]["checks"], json!([]));
    assert_eq!(contract["verifiable_objective"]["owners"], json!({}));
    let flagged = flagged(contract);
    assert_eq!(flagged.len(), 1, "{flagged:?}");
    assert!(flagged[0].starts_with("verify_skipped: "), "{flagged:?}");
    assert!(!flagged.iter().any(|f| f.starts_with("coverage_untested")));
    assert_eq!(s.phase_key().unwrap(), "locked");

    // a locked session answers like any other, and the execution message of the contract can still be asked for
    assert_eq!(s.handle("ops", "anything", None, None).unwrap()["status"], "LOCKED");
    assert!(s.execution_message("ops", "report").is_ok());
    assert_eq!(Session::load(&s.dump()).unwrap(), s);
}

#[test]
fn a_list_given_to_handle_keeps_verify_even_when_the_frame_has_nothing_for_it() {
    let (mut s, messages) = in_ground(frame_without_what_to_verify(), frame_without_what_to_verify());
    let out = ground(&mut s, &messages, Some((json!(["the current p95"]), json!([]))));
    assert_eq!(out["phase"], "verify");
    assert_eq!(list_in(&out["messages"]["ops"], "REQUIRED_KNOWLEDGE"), json!(["the current p95"]));
    assert_eq!(list_in(&out["messages"]["ops"], "OBJECTIVE_CLAUSES"), json!([]));
}

#[test]
fn phase_by_phase_the_host_runs_verify_itself_and_glossary_does_not_lock() {
    let (mut s, _) = start("ops,dev", "latency");
    s.roster(&json!([{"agent": "ops"}, {"agent": "dev"}])).unwrap();
    for _ in 0..2 {
        s.frame(&json!([{"agent": "ops", "atoms": frame_without_what_to_verify()}])).unwrap();
    }
    let out =
        s.glossary(&json!([{"agent": "ops", "units": {"latency": "ms"}}, {"agent": "dev", "units": {"latency": "ms"}}]), None).unwrap();
    assert_eq!(out["next_command"], "verify");
    assert!(out.get("verify_skipped").is_none() && s.status().unwrap()["locked"] == false);
    // `verify` with nothing to derive and nothing given still runs, and says what it could not test
    let out = s.verify(&json!([{"agent": "ops", "holds": [], "checks": []}]), None, None).unwrap();
    assert_eq!(flagged(&out["locked_intent_contract"]).iter().filter(|f| f.starts_with("coverage_untested")).count(), 2);
}
