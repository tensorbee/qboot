#![allow(clippy::unwrap_used)]
use qboot_core::knowledge::{Citation, InputOrigin, TextSource, UnitAnchor, transcript::Format};

fn capture(text: &str, format: Format) -> Result<TextSource, qboot_core::error::ParseError> {
    TextSource::capture_transcript(
        InputOrigin::Document {
            path: "docs/calls/customer.srt".into(),
        },
        text,
        "2026-11-05T16:00:00Z",
        format,
    )
}

#[test]
fn srt_retains_originals_and_binds_quotes_to_timestamps_and_lines() {
    let original = "1\r\n00:00:01,000 --> 00:00:02,500\r\nCoordinator: five steps.\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nReset all steps.\r\n";
    let source = capture(original, Format::Srt).unwrap();
    assert_eq!(source.original, original);
    assert_eq!(
        source.units[2].anchor,
        UnitAnchor::Timestamp {
            start_ms: 1000,
            end_ms: 2500,
            line: 3
        }
    );
    assert_eq!(
        source.units[6].anchor,
        UnitAnchor::Timestamp {
            start_ms: 3000,
            end_ms: 4000,
            line: 7
        }
    );
    assert!(source.verify().is_ok());
    assert!(
        source
            .resolve(&Citation {
                source_id: source.source_id.clone(),
                version: source.version.clone(),
                unit: 3,
                quote: "five steps".into()
            })
            .is_ok()
    );
    let mut changed = source;
    changed.units[2].anchor = UnitAnchor::Timestamp {
        start_ms: 0,
        end_ms: 1,
        line: 3,
    };
    assert!(changed.verify().is_err());
}

#[test]
fn vtt_keeps_metadata_and_overlapping_cues_without_treating_notes_as_speech() {
    let source = capture("WEBVTT\n\nNOTE Keep this source note.\n\ncustomer-1\n00:01.000 --> 00:03.000 position:50%\n<v Customer>Offline matters.\n\ncustomer-2\n00:02.000 --> 00:04.000\nYes.\n", Format::Vtt).unwrap();
    assert!(matches!(source.units[2].anchor, UnitAnchor::Lines { .. }));
    assert_eq!(
        source.units[6].anchor,
        UnitAnchor::Timestamp {
            start_ms: 1000,
            end_ms: 3000,
            line: 7
        }
    );
    assert!(source.original.contains("Keep this source note."));
    assert!(source.verify().is_ok());
}

#[test]
fn malformed_empty_or_partially_invalid_transcripts_fail_without_silent_fallback() {
    for (text, format) in [
        ("WEBVTT\n\nNOTE No speech.", Format::Vtt),
        ("00:01.000 --> 00:02.000\nNo header.", Format::Vtt),
        (
            "1\n00:61:00,000 --> 01:02:00,000\nBad minutes.",
            Format::Srt,
        ),
        ("1\n00:00:02,000 --> 00:00:01,000\nBackwards.", Format::Srt),
        (
            "1\n00:00:01,000 --> 00:00:02,000\nValid.\n\n2\nnot timing\nInvalid.",
            Format::Srt,
        ),
        ("1\n00:00:01,000 --> 00:00:02,000", Format::Srt),
        (
            "1\n999999999999999999999999:00:00,000 --> 00:00:02,000\nOverflow.",
            Format::Srt,
        ),
    ] {
        assert!(capture(text, format).is_err(), "{text}");
    }
}
