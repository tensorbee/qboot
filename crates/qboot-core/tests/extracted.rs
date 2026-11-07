//! Provenance boundary fixtures, not evidence of a functioning PDF/DOCX parser.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    hash::sha256_hex,
    knowledge::{
        Citation,
        extracted::{
            BinaryAnchor, DocxPartCoverage, ExtractedSource, ExtractedUnit, ExtractionCoverage,
            ExtractionOutcome, ExtractorIdentity,
        },
        scan::{SourceFile, SourceFormat},
        store::Store,
    },
};
const AT: &str = "2026-11-06T10:00:00Z";
fn identity() -> ExtractorIdentity {
    ExtractorIdentity {
        name: "synthetic-pdf-provenance-fixture".into(),
        version: "fixture-v1".into(),
        policy_sha256: sha256_hex(b"fixture policy"),
        executable_sha256: sha256_hex(b"fixture executable"),
    }
}
fn document(bytes: &[u8]) -> SourceFile {
    SourceFile {
        path: "docs/source.pdf".into(),
        format: SourceFormat::Pdf,
        original: bytes.to_vec(),
        sha256: sha256_hex(bytes),
        managed_edit: false,
    }
}
fn units() -> Vec<ExtractedUnit> {
    vec![
        ExtractedUnit {
            number: 1,
            anchor: BinaryAnchor::PdfPage {
                page: 1,
                segment: 1,
            },
            text: "First page is retained.".into(),
        },
        ExtractedUnit {
            number: 2,
            anchor: BinaryAnchor::PdfPage {
                page: 2,
                segment: 1,
            },
            text: "Five steps must be retained.".into(),
        },
    ]
}
// These metadata are declared synthetic fixture coverage, not inferred parser
// results. Real worker tests must obtain coverage from the parsed binary.
fn fixture_source(
    receipt: &qboot_core::knowledge::store::Receipt,
    raw: &[u8],
    identity: ExtractorIdentity,
    outcome: ExtractionOutcome,
    notices: Vec<String>,
    units: Vec<ExtractedUnit>,
) -> Result<ExtractedSource, qboot_core::error::ParseError> {
    let coverage = if units.is_empty() {
        ExtractionCoverage::Unknown
    } else if receipt.body.format == SourceFormat::Pdf {
        let max = units
            .iter()
            .filter_map(|u| match u.anchor {
                BinaryAnchor::PdfPage { page, .. } => Some(page),
                _ => None,
            })
            .max()
            .unwrap_or(1);
        if outcome == ExtractionOutcome::Partial {
            ExtractionCoverage::Pdf {
                pages: max + 1,
                incomplete_pages: vec![max + 1],
            }
        } else {
            ExtractionCoverage::Pdf {
                pages: max,
                incomplete_pages: vec![],
            }
        }
    } else {
        let mut parts = std::collections::BTreeMap::from([("word/document.xml".to_string(), 0u32)]);
        for unit in &units {
            if let BinaryAnchor::DocxParagraph { part, paragraph } = &unit.anchor {
                parts
                    .entry(part.clone())
                    .and_modify(|n| *n = (*n).max(*paragraph))
                    .or_insert(*paragraph);
            }
        }
        ExtractionCoverage::Docx {
            main_part: "word/document.xml".into(),
            parts: parts
                .into_iter()
                .map(|(part, paragraphs)| DocxPartCoverage {
                    part,
                    paragraphs,
                    complete: true,
                })
                .collect(),
        }
    };
    ExtractedSource::from_result(receipt, raw, identity, outcome, notices, units, coverage)
}
#[test]
fn extracted_units_remain_bound_to_retained_binary_bytes_across_reopening() {
    let root = tempfile::tempdir().unwrap();
    let raw = b"%PDF provenance fixture bytes, intentionally not a real parser fixture";
    let mut store = Store::open_write(root.path()).unwrap();
    let receipt = store.capture_document(&document(raw), AT).unwrap();
    let source = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::Ready,
        vec![],
        units(),
    )
    .unwrap();
    let attached = store.capture_extracted(&source, &identity()).unwrap();
    assert_ne!(attached.id, receipt.id);
    assert_eq!(
        store.load_original(&receipt.body.original_sha256).unwrap(),
        raw
    );
    assert_eq!(
        store.capture_extracted(&source, &identity()).unwrap(),
        attached
    );
    drop(store);
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(
        store.load_extracted(&attached.id, &source.version).unwrap(),
        source
    );
    let cite = Citation {
        source_id: source.source_id.clone(),
        version: source.version.clone(),
        unit: 2,
        quote: "Five steps".into(),
    };
    assert_eq!(
        source.resolve(&receipt, raw, &cite).unwrap().anchor,
        BinaryAnchor::PdfPage {
            page: 2,
            segment: 1
        }
    );
}
#[test]
fn stale_raw_versions_and_wrong_extractor_identity_cannot_be_published() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let raw = b"%PDF old fixture";
    let receipt = store.capture_document(&document(raw), AT).unwrap();
    let source = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::Ready,
        vec![],
        units(),
    )
    .unwrap();
    let mut wrong = identity();
    wrong.executable_sha256 = sha256_hex(b"different executable");
    assert!(store.capture_extracted(&source, &wrong).is_err());
    store
        .capture_document(&document(b"%PDF changed fixture"), AT)
        .unwrap();
    assert!(store.capture_extracted(&source, &identity()).is_err());
    assert_eq!(store.current().len(), 1);
}
#[test]
fn mismatched_raw_bytes_tampered_units_and_wrong_format_anchors_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let raw = b"%PDF fixture";
    let receipt = store.capture_document(&document(raw), AT).unwrap();
    assert!(
        fixture_source(
            &receipt,
            b"derived UTF8 text",
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            units()
        )
        .is_err()
    );
    let mut source = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::Ready,
        vec![],
        units(),
    )
    .unwrap();
    source.units[0].text = "Changed text".into();
    assert!(source.verify(&receipt, raw).is_err());
    let mut wrong = units();
    wrong[0].anchor = BinaryAnchor::DocxParagraph {
        part: "word/document.xml".into(),
        paragraph: 1,
    };
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            wrong
        )
        .is_err()
    );
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            vec![]
        )
        .is_err()
    );
}

#[test]
fn rescanning_preserves_binary_extraction_and_raw_replacement_requires_extraction_again() {
    use qboot_core::knowledge::{
        scan::Limits,
        store::{PresenceStatus, WatchEpoch},
    };
    use std::{collections::BTreeMap, fs};
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    let raw = b"%PDF source-presence fixture";
    fs::write(root.path().join("docs/source.pdf"), raw).unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let epoch = WatchEpoch::default();
    let first = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert_eq!(
        first.documents["docs/source.pdf"].status,
        PresenceStatus::ExtractionNeeded
    );
    let receipt = store.current()[0].clone();
    let source = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::Partial,
        vec!["Fixture coverage is incomplete.".into()],
        units(),
    )
    .unwrap();
    let attached = store.capture_extracted(&source, &identity()).unwrap();
    let next = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert_eq!(
        next.documents["docs/source.pdf"].status,
        PresenceStatus::Partial
    );
    assert_eq!(next.documents["docs/source.pdf"].receipt, attached.id);
    assert_eq!(
        store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap(),
        next
    );
    fs::write(root.path().join("docs/source.pdf"), b"%PDF revised fixture").unwrap();
    epoch.changed().unwrap();
    let changed = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert_eq!(
        changed.documents["docs/source.pdf"].status,
        PresenceStatus::ExtractionNeeded
    );
    assert_eq!(
        store.load_extracted(&attached.id, &source.version).unwrap(),
        source,
        "historical evidence remains readable"
    );
}

#[test]
fn docx_part_paragraph_anchors_and_empty_outcomes_are_explicit() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let raw = b"PK DOCX provenance fixture, not a parser fixture";
    let docx = SourceFile {
        path: "docs/source.docx".into(),
        format: SourceFormat::Docx,
        ..document(raw)
    };
    let receipt = store.capture_document(&docx, AT).unwrap();
    let part = |name: &str| {
        vec![ExtractedUnit {
            number: 1,
            anchor: BinaryAnchor::DocxParagraph {
                part: name.into(),
                paragraph: 3,
            },
            text: "Exact paragraph words.".into(),
        }]
    };
    for bad in [
        "../outside.xml",
        "word/../outside.xml",
        "/word/document.xml",
        "word/./document.xml",
        "word/file\\name.xml",
    ] {
        assert!(
            fixture_source(
                &receipt,
                raw,
                identity(),
                ExtractionOutcome::Ready,
                vec![],
                part(bad)
            )
            .is_err()
        );
    }
    let source = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::Ready,
        vec![],
        part("word/footnotes.xml"),
    )
    .unwrap();
    let attached = store.capture_extracted(&source, &identity()).unwrap();
    assert_eq!(
        store.load_extracted(&attached.id, &source.version).unwrap(),
        source
    );
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::ExtractionNeeded,
            vec![],
            vec![]
        )
        .is_err()
    );
    let unavailable = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::ExtractionNeeded,
        vec!["Fixture has no usable extracted text.".into()],
        vec![],
    )
    .unwrap();
    assert!(unavailable.units.is_empty());
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::ExtractionNeeded,
            vec!["Unavailable".into()],
            part("word/document.xml")
        )
        .is_err()
    );
}

#[test]
fn rehashed_receipt_metadata_cannot_mislabel_the_extraction_outcome() {
    use qboot_core::knowledge::store::ExtractionKind;
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let raw = b"%PDF metadata fixture";
    let receipt = store.capture_document(&document(raw), AT).unwrap();
    let source = fixture_source(
        &receipt,
        raw,
        identity(),
        ExtractionOutcome::Ready,
        vec![],
        units(),
    )
    .unwrap();
    let mut attached = store.capture_extracted(&source, &identity()).unwrap();
    let prior = root.path().join(format!(
        ".qboot/knowledge/receipts/{:020}-{}.json",
        attached.body.sequence, attached.id
    ));
    drop(store);
    attached.body.text.as_mut().unwrap().kind = ExtractionKind::Binary {
        outcome: ExtractionOutcome::Partial,
    };
    attached.id = sha256_hex(&serde_json::to_vec(&attached.body).unwrap());
    let changed = root.path().join(format!(
        ".qboot/knowledge/receipts/{:020}-{}.json",
        attached.body.sequence, attached.id
    ));
    fs::write(changed, serde_json::to_vec(&attached).unwrap()).unwrap();
    fs::remove_file(prior).unwrap();
    let error = match Store::open_read(root.path()) {
        Ok(_) => panic!("accepted a falsely labelled extraction"),
        Err(error) => error,
    };
    assert!(
        error
            .to_string()
            .contains("does not belong to this receipt"),
        "{error}"
    );
}

#[test]
fn utf8_receipt_encoding_stays_compatible_and_binary_units_enforce_budgets() {
    use qboot_core::knowledge::{InputOrigin, MAX_TEXT_BYTES, TextSource};
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let text = TextSource::capture(
        InputOrigin::Information {
            input_id: "old-format".into(),
        },
        "Existing UTF-8 source.\n",
        AT,
    )
    .unwrap();
    let receipt = store.capture_text(&text).unwrap();
    let reference = receipt.body.text.as_ref().unwrap();
    assert_eq!(
        serde_json::to_string(reference).unwrap(),
        format!(
            "{{\"object_sha256\":\"{}\",\"version\":\"{}\"}}",
            reference.object_sha256, reference.version
        )
    );
    drop(store);
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(store.load_text(&receipt.id, &text.version).unwrap(), text);
    drop(store);
    let mut store = Store::open_write(root.path()).unwrap();
    let raw = b"%PDF budget fixture";
    let receipt = store.capture_document(&document(raw), AT).unwrap();
    let mut over = units();
    over[0].text = "x".repeat(MAX_TEXT_BYTES + 1);
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            over
        )
        .is_err()
    );
    let mut duplicate = vec![units()[0].clone()];
    duplicate.push(ExtractedUnit {
        number: 2,
        ..duplicate[0].clone()
    });
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            duplicate
        )
        .is_err()
    );
    let mut zero = units();
    zero[0].anchor = BinaryAnchor::PdfPage {
        page: 0,
        segment: 1,
    };
    assert!(
        fixture_source(
            &receipt,
            raw,
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            zero
        )
        .is_err()
    );
}

#[test]
fn empty_binary_originals_can_record_extraction_needed_but_never_ready() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let receipt = store.capture_document(&document(b""), AT).unwrap();
    assert!(
        fixture_source(
            &receipt,
            b"",
            identity(),
            ExtractionOutcome::Ready,
            vec![],
            units()
        )
        .is_err()
    );
    let source = fixture_source(
        &receipt,
        b"",
        identity(),
        ExtractionOutcome::ExtractionNeeded,
        vec!["The original file is empty.".into()],
        vec![],
    )
    .unwrap();
    let attached = store.capture_extracted(&source, &identity()).unwrap();
    drop(store);
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(
        store.load_extracted(&attached.id, &source.version).unwrap(),
        source
    );
    assert_eq!(
        store.load_original(&receipt.body.original_sha256).unwrap(),
        b""
    );
}
