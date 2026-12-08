//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! The initiator's model steps, driven through a whole session: the lists VERIFY needs, derived from the frame the session holds, and
//! the assignment of a specialist, written under the contract it locked.

use ioc_accord::guidance::{read_assignment, read_verify_inputs, render_assignment, render_verify_inputs};
use ioc_accord::session::{InitArgs, Session};
use serde_json::{json, Value};

/// The reply of an agent to the message it was sent: the delivery line echoed, then the body.
fn answer(message: &Value, body: Value) -> String {
    let line = message.as_str().unwrap().lines().next().unwrap();
    format!("{line}\n\n{body}")
}

#[test]
fn the_lists_and_the_assignment_of_the_initiator_drive_a_session_to_its_execution_message() {
    let mut s = Session::new();
    let out = s
        .init(&InitArgs {
            specialists: "ops,dev".into(),
            key_terms: "latency".into(),
            task: "cut the p95 latency".into(),
            state_id: Some("0badcafe".into()),
            ..InitArgs::default()
        })
        .unwrap();
    let mut messages = out["messages"].clone();
    s.handle("ops", &answer(&messages["ops"], json!({"agent": "ops", "roles": ["sre"]})), None, None).unwrap();
    messages =
        s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "roles": ["dev"]})), None, None).unwrap()["messages"].clone();
    for _ in 0..2 {
        let a = json!({"agent": "ops", "atoms": [{"text": "p95 latency too high", "type": "objective"}]});
        let b = json!({"agent": "dev", "atoms": [{"text": "P95 latency too high!"}, {"text": "deploys are slow"}]});
        s.handle("ops", &answer(&messages["ops"], a), None, None).unwrap();
        messages = s.handle("dev", &answer(&messages["dev"], b), None, None).unwrap()["messages"].clone();
    }
    assert_eq!(s.phase_key().unwrap(), "ground");

    // the model step before VERIFY: the prompt carries the frame, and what the model answers is read against it
    let frame = s.state()["frame"].clone();
    let prompt = render_verify_inputs(&frame).unwrap();
    assert!(prompt.contains("p95 latency too high") && prompt.contains("deploys are slow"));
    let model = "Here you go:\n```json\n{\"required_knowledge\": [\"the p95 of the checkout service\"], \
                 \"objective_clauses\": [\"p95 latency too high\", \"deploys are slow\"]}\n```";
    let inputs = read_verify_inputs(model, &frame).unwrap();

    // both go to `handle` as they are, before the VERIFY messages are built
    s.handle(
        "ops",
        &answer(&messages["ops"], json!({"agent": "ops", "units": {"latency": "milliseconds"}})),
        Some(inputs.required_knowledge_json()),
        Some(inputs.objective_clauses_json()),
    )
    .unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "units": {"latency": "ms"}})), None, None).unwrap();
    assert_eq!(out["phase"], "verify");
    let message = out["messages"]["ops"].as_str().unwrap();
    assert!(message.contains("\"the p95 of the checkout service\"") && message.contains("\"deploys are slow\""));
    messages = out["messages"].clone();

    let a = json!({"agent": "ops", "holds": ["the p95 of the checkout service"],
                   "checks": [{"criterion": "p95 under 200ms in a load test", "covers": ["p95 latency too high"]}]});
    s.handle("ops", &answer(&messages["ops"], a), None, None).unwrap();
    let out = s.handle("dev", &answer(&messages["dev"], json!({"agent": "dev", "holds": [], "checks": []})), None, None).unwrap();
    assert_eq!(out["status"], "LOCKED");
    let contract = &out["locked_intent_contract"];
    assert_eq!(out["gaps"], json!([]));
    // the check is tied to the clause, which is the text of an atom of the problem frame
    let atom = contract["verifiable_objective"]["checks"][0]["atom"].as_str().unwrap();
    assert_eq!(atom, "p95 latency too high");
    assert!(contract["problem_frame"].as_array().unwrap().iter().any(|a| a["text"] == atom));

    // the model step before EXECUTION: the prompt names what the contract holds for the agent, and only for it
    let prompt = render_assignment("ops", "cut the p95 latency", contract).unwrap();
    assert!(prompt.contains("p95 under 200ms in a load test") && prompt.contains("the p95 of the checkout service"));
    assert!(!render_assignment("dev", "cut the p95 latency", contract).unwrap().contains("p95 under 200ms in a load test"));
    let assignment = read_assignment("ASSIGNMENT: run the load test on checkout and report the p95 in ms\n").unwrap();
    let exec = s.execution_message("ops", &assignment).unwrap();
    assert!(exec["message"].as_str().unwrap().ends_with("ASSIGNMENT: run the load test on checkout and report the p95 in ms"));
}
