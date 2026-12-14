//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! Media types: whether the `mediaType` of a transport part (an A2A Part, for one) is the media type of a protocol.

/// Whether `candidate` is the media type `expected`: the two are compared without regard to ASCII case, and any parameter of `candidate`
/// (`; charset=utf-8`) and the whitespace around the type are ignored.
///
/// `expected` is a bare type, as the protocols declare theirs; an empty `candidate` matches nothing.
#[must_use]
pub fn media_type_matches(candidate: &str, expected: &str) -> bool {
    let essence = |s: &str| s.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let candidate = essence(candidate);
    !candidate.is_empty() && candidate == essence(expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str = "application/vnd.example.message+xml";

    #[test]
    fn the_same_type_matches() {
        assert!(media_type_matches(TYPE, TYPE));
    }

    #[test]
    fn the_case_does_not_matter() {
        assert!(media_type_matches("Application/VND.Example.Message+XML", TYPE));
    }

    #[test]
    fn parameters_are_ignored() {
        assert!(media_type_matches("application/vnd.example.message+xml; charset=utf-8", TYPE));
        assert!(media_type_matches("application/vnd.example.message+xml;charset=utf-8;q=1", TYPE));
    }

    #[test]
    fn whitespace_is_trimmed() {
        assert!(media_type_matches("  application/vnd.example.message+xml \t", TYPE));
        assert!(media_type_matches(" application/vnd.example.message+xml  ; charset=utf-8", TYPE));
    }

    #[test]
    fn another_type_does_not_match() {
        assert!(!media_type_matches("text/plain", TYPE));
        assert!(!media_type_matches("application/vnd.example.other", TYPE));
        assert!(!media_type_matches("application/vnd.example.message+xml2", TYPE));
        assert!(!media_type_matches("application/vnd.example.message", TYPE));
    }

    #[test]
    fn an_empty_string_matches_nothing() {
        assert!(!media_type_matches("", TYPE));
        assert!(!media_type_matches("  ; charset=utf-8", TYPE));
        assert!(!media_type_matches("", ""));
    }
}
