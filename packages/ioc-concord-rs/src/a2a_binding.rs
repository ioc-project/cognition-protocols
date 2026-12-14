//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! What the A2A binding of CONCORD (`docs/protocols/concord/a2a-binding.md`) fixes, as constants: the media type of a Part that carries a
//! message, and the skill an agent advertises in its AgentCard.
//!
//! Nothing here touches a transport: the host builds and reads the A2A messages, and these are the facts it checks them against. A test
//! keeps them equal to the binding document.

use serde_json::{json, Value};

/// The media type of every CONCORD message carried over A2A.
pub const MEDIA_TYPE: &str = "application/vnd.ioc-project.concord+xml";

/// The id of the AgentCard skill of a CONCORD participant.
pub const SKILL_ID: &str = "concord-participant";

pub const SKILL_NAME: &str = "CONCORD Participant";

pub const SKILL_DESCRIPTION: &str = "Takes part in CONCORD runs as a participant. Accepts a concord-init that lists it, then scores, \
repairs and confirms from the messages of the other agents on the run's network.";

pub const SKILL_TAGS: [&str; 3] = ["concord", "negotiation", "consensus"];

/// Whether `candidate`, the `mediaType` of a Part, is `MEDIA_TYPE` (ignoring case and parameters).
#[must_use]
pub fn is_media_type(candidate: &str) -> bool {
    ioc_protocol::media::media_type_matches(candidate, MEDIA_TYPE)
}

/// The skill object of the AgentCard, as the binding gives it.
#[must_use]
pub fn skill() -> Value {
    json!({
        "id": SKILL_ID,
        "name": SKILL_NAME,
        "description": SKILL_DESCRIPTION,
        "tags": SKILL_TAGS,
        "inputModes": [MEDIA_TYPE],
        "outputModes": [MEDIA_TYPE],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_media_type_is_recognised_as_a_part_carries_it() {
        assert!(is_media_type(MEDIA_TYPE));
        assert!(is_media_type("Application/Vnd.IoC-Project.Concord+XML; charset=utf-8"));
        assert!(!is_media_type("application/vnd.ioc-project.accord"));
        assert!(!is_media_type("text/plain"));
        assert!(!is_media_type(""));
    }

    #[test]
    fn the_skill_has_the_fields_of_the_binding() {
        let skill = skill();
        assert_eq!(skill["id"], SKILL_ID);
        assert_eq!(skill["inputModes"], json!([MEDIA_TYPE]));
        assert_eq!(skill["outputModes"], json!([MEDIA_TYPE]));
        assert_eq!(skill["tags"], json!(["concord", "negotiation", "consensus"]));
        assert_eq!(skill.as_object().map(|o| o.len()), Some(6));
    }
}
