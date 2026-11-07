//! Provenance guards must reject forged evidence as well as accept real quotes.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use qboot_core::knowledge::{Citation, InputOrigin, TextSource, check_draft_citations};

fn source(text: &str) -> TextSource {
    TextSource::capture(
        InputOrigin::Document {
            path: "docs/research/customer-notes.md".into(),
        },
        text,
        "2026-11-05T16:00:00Z",
    )
    .unwrap()
}

fn citation(s: &TextSource, unit: u32, quote: &str) -> Citation {
    Citation {
        source_id: s.source_id.clone(),
        version: s.version.clone(),
        unit,
        quote: quote.into(),
    }
}

#[test]
fn source_versions_round_trip_and_preserve_exact_original_text() {
    let text = "# Customers\r\nCafé staff need offline access.\r\n";
    let s = source(text);
    let restored: TextSource = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(restored.original, text);
    assert!(restored.verify().is_ok());
    assert_eq!(restored.units[1].text, "Café staff need offline access.");
    assert!(check_draft_citations(&[citation(&s, 2, "offline access")], &[restored]).is_empty());
}

#[test]
fn replacement_retains_identity_but_cannot_support_an_old_quote_in_a_new_draft() {
    let old = source("Users must reset all five steps.\n");
    let new = source("Users can reset one step.\n");
    assert_eq!(old.source_id, new.source_id);
    assert_ne!(old.version, new.version);
    let c = citation(&old, 1, "all five steps");
    assert!(
        old.resolve(&c).is_ok(),
        "historical evidence stays reproducible"
    );
    let problems = check_draft_citations(&[c], &[new]);
    assert_eq!(problems[0].code, "knowledge.citation.stale");
}

#[test]
fn identical_content_is_idempotent_despite_later_receipt_time() {
    let first = source("The app supports coordinators.");
    let later = TextSource::capture(
        first.origin.clone(),
        &first.original,
        "2026-11-06T09:00:00Z",
    )
    .unwrap();
    assert_eq!(first.version, later.version);
}

#[test]
fn fabricated_blank_and_wrong_unit_quotes_fail() {
    let s = source("Five steps.\nOnly coordinators can reset them.\n");
    for (unit, quote) in [
        (1, "Six steps"),
        (1, "coordinators"),
        (0, "Five"),
        (9, "Five"),
        (1, " "),
    ] {
        assert!(s.resolve(&citation(&s, unit, quote)).is_err());
    }
    assert_eq!(
        check_draft_citations(&[], &[s])[0].code,
        "knowledge.citation.missing"
    );
}

#[test]
fn tampered_source_and_extraction_are_not_accepted_as_evidence() {
    let s = source("Success returns 204 with no body.");
    let c = citation(&s, 1, "204");
    let mut changed_raw = s.clone();
    changed_raw.original = "Success returns 200 with a body.".into();
    assert!(changed_raw.resolve(&c).is_err());
    let mut changed_unit = s.clone();
    changed_unit.units[0].text = "Success returns 201.".into();
    assert!(changed_unit.resolve(&c).is_err());
    let mut changed_origin = s;
    changed_origin.origin = InputOrigin::Information {
        input_id: "INPUT-002".into(),
    };
    assert!(changed_origin.resolve(&c).is_err());
}

#[test]
fn answers_and_volunteered_information_have_the_same_citation_guards() {
    for origin in [
        InputOrigin::Answer {
            question_id: "Q-VIS-001".into(),
        },
        InputOrigin::Information {
            input_id: "INPUT-001".into(),
        },
    ] {
        let s = TextSource::capture(origin, "Use five steps.", "2026-11-05T16:00:00Z").unwrap();
        assert!(check_draft_citations(&[citation(&s, 1, "five steps")], &[s]).is_empty());
    }
}

#[test]
fn invalid_origins_empty_extraction_and_invalid_time_fail_closed() {
    for path in [
        "../secret",
        "docs/../secret",
        "/tmp/notes.md",
        "docs\\notes.md",
        "docs//notes.md",
    ] {
        assert!(
            TextSource::capture(
                InputOrigin::Document { path: path.into() },
                "data",
                "2026-11-05T16:00:00Z"
            )
            .is_err()
        );
    }
    assert!(
        TextSource::capture(
            InputOrigin::Answer {
                question_id: "STORY-001".into()
            },
            "yes",
            "2026-11-05T16:00:00Z"
        )
        .is_err()
    );
    assert!(
        TextSource::capture(
            InputOrigin::Information {
                input_id: "".into()
            },
            "yes",
            "2026-11-05T16:00:00Z"
        )
        .is_err()
    );
    assert!(TextSource::capture(source("data").origin, " \n\t", "2026-11-05T16:00:00Z").is_err());
    assert!(TextSource::capture(source("data").origin, "data", "yesterday").is_err());
}

#[test]
fn multiple_current_versions_are_ambiguous_and_not_silently_selected() {
    let s = source("Use five steps.");
    let changed = source("Use six steps.");
    let problems = check_draft_citations(&[citation(&s, 1, "five steps")], &[s, changed]);
    assert_eq!(problems[0].code, "knowledge.source.ambiguous");
}

#[test]
fn resource_limits_reject_amplified_inputs_without_truncating_them() {
    use qboot_core::knowledge::{
        MAX_CITATIONS_PER_CLAIM, MAX_QUOTE_BYTES, MAX_TEXT_BYTES, MAX_TEXT_UNITS,
    };
    let origin = source("data").origin;
    for text in [
        "a".repeat(MAX_TEXT_BYTES + 1),
        format!("{}x", "\n".repeat(MAX_TEXT_UNITS)),
        "a\0b".into(),
    ] {
        assert!(TextSource::capture(origin.clone(), &text, "2026-11-05T16:00:00Z").is_err());
    }
    assert!(
        TextSource::capture(
            InputOrigin::Document {
                path: format!("docs/{}.md", "a".repeat(2048))
            },
            "data",
            "2026-11-05T16:00:00Z"
        )
        .is_err()
    );
    let s = source("data");
    assert_eq!(
        check_draft_citations(
            &vec![citation(&s, 1, "data"); MAX_CITATIONS_PER_CLAIM + 1],
            std::slice::from_ref(&s)
        )[0]
        .code,
        "knowledge.citation.budget"
    );
    assert!(
        s.resolve(&citation(&s, 1, &"x".repeat(MAX_QUOTE_BYTES + 1)))
            .is_err()
    );
}
