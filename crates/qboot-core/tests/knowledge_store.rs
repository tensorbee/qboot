//! Committed source history is distinct from draft/requirement approval.
#![cfg(unix)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use qboot_core::{
    hash::sha256_hex,
    knowledge::{
        InputOrigin, TextSource,
        scan::{SourceFile, SourceFormat},
        store::Store,
    },
};
use std::{fs, os::unix::fs::symlink};

fn text(value: &str) -> TextSource {
    TextSource::capture(
        InputOrigin::Information {
            input_id: "INPUT-001".into(),
        },
        value,
        "2026-11-05T16:00:00Z",
    )
    .unwrap()
}

#[test]
fn captures_survive_reopening_with_exact_bytes_versions_and_receipt_time() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    fs::write(root.path().join("docs/vision.md"), "Approved vision").unwrap();
    let source = text("Success returns 204.\r\n");
    let (first, binary) = {
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store.capture_text(&source).unwrap();
        let bytes = b"%PDF-1.7\xff\x00".to_vec();
        let binary = store
            .capture_document(
                &SourceFile {
                    path: "docs/reference.pdf".into(),
                    format: SourceFormat::Pdf,
                    sha256: sha256_hex(&bytes),
                    original: bytes,
                    managed_edit: false,
                },
                "2026-11-05T16:01:00Z",
            )
            .unwrap();
        (first, binary)
    };
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(store.current().len(), 2);
    assert_eq!(store.load_text(&first.id, &source.version).unwrap(), source);
    assert_eq!(
        store.load_original(&binary.body.original_sha256).unwrap(),
        b"%PDF-1.7\xff\x00"
    );
    assert_eq!(binary.body.received_at, "2026-11-05T16:01:00Z");
    assert!(
        binary.body.text.is_none(),
        "retaining a binary is not successful extraction"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("docs/vision.md")).unwrap(),
        "Approved vision"
    );
}

#[test]
fn rescan_is_idempotent_and_corrections_restore_history_without_replacing_it() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let original = text("Use five steps.");
    let first = store.capture_text(&original).unwrap();
    assert_eq!(store.capture_text(&original).unwrap().id, first.id);
    let second = store.capture_text(&text("Use six steps.")).unwrap();
    let third = store.capture_text(&original).unwrap();
    assert_ne!(first.id, second.id);
    assert_ne!(first.id, third.id);
    assert_eq!(third.body.sequence, 3);
    assert_eq!(store.current()[0].id, third.id);
    assert_eq!(
        store.load_text(&first.id, &original.version).unwrap(),
        original
    );
    assert!(
        store
            .load_text(&first.id, &text("Use six steps.").version)
            .is_err()
    );
}

#[test]
fn a_pending_extraction_supersedes_the_previous_extracted_revision() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let old = TextSource::capture(
        InputOrigin::Document {
            path: "docs/notes.txt".into(),
        },
        "Original notes.",
        "2026-11-05T16:00:00Z",
    )
    .unwrap();
    let first = store.capture_text(&old).unwrap();
    let unchanged = SourceFile {
        path: "docs/notes.txt".into(),
        sha256: old.original_sha256.clone(),
        original: old.original.as_bytes().to_vec(),
        format: SourceFormat::Text,
        managed_edit: false,
    };
    assert_eq!(
        store
            .capture_document(&unchanged, "2026-11-05T16:01:00Z")
            .unwrap()
            .id,
        first.id,
        "an unchanged rescan preserves the current extraction"
    );
    let bytes = b"New notes awaiting extraction.".to_vec();
    let pending = store
        .capture_document(
            &SourceFile {
                path: "docs/notes.txt".into(),
                sha256: sha256_hex(&bytes),
                original: bytes,
                format: SourceFormat::Text,
                managed_edit: false,
            },
            "2026-11-05T16:02:00Z",
        )
        .unwrap();
    assert_eq!(store.current()[0].id, pending.id);
    assert!(store.current()[0].body.text.is_none());
    assert_eq!(store.load_text(&first.id, &old.version).unwrap(), old);
}

#[test]
fn idempotent_rescan_rechecks_objects_and_read_only_open_creates_nothing() {
    let empty = tempfile::tempdir().unwrap();
    assert!(Store::open_read(empty.path()).is_err());
    assert_eq!(fs::read_dir(empty.path()).unwrap().count(), 0);
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let source = text("Five steps.");
    store.capture_text(&source).unwrap();
    fs::write(
        root.path()
            .join(".qboot/knowledge/objects")
            .join(&source.original_sha256),
        b"tampered",
    )
    .unwrap();
    assert!(store.capture_text(&source).is_err());
}

#[test]
fn tampered_receipt_metadata_and_missing_originals_fail_closed() {
    let root = tempfile::tempdir().unwrap();
    let receipt = Store::open_write(root.path())
        .unwrap()
        .capture_text(&text("Five steps."))
        .unwrap();
    let receipts = root.path().join(".qboot/knowledge/receipts");
    let path = fs::read_dir(&receipts)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let bytes = fs::read(&path).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    value["body"]["received_at"] = "2026-11-06T16:00:00Z".into();
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(Store::open_read(root.path()).is_err());
    fs::write(path, bytes).unwrap();
    fs::remove_file(
        root.path()
            .join(".qboot/knowledge/objects")
            .join(receipt.body.original_sha256),
    )
    .unwrap();
    assert!(Store::open_read(root.path()).is_err());
}

#[test]
fn store_links_cannot_redirect_writes_and_existing_objects_are_never_overwritten() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), root.path().join(".qboot")).unwrap();
    assert!(Store::open_write(root.path()).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    fs::remove_file(root.path().join(".qboot")).unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let source = text("Five steps.");
    let object = root
        .path()
        .join(".qboot/knowledge/objects")
        .join(&source.original_sha256);
    fs::write(&object, b"wrong bytes").unwrap();
    assert!(store.capture_text(&source).is_err());
    assert_eq!(fs::read(object).unwrap(), b"wrong bytes");
}

#[test]
fn a_second_writer_and_write_through_a_read_only_handle_are_refused() {
    let root = tempfile::tempdir().unwrap();
    let mut writer = Store::open_write(root.path()).unwrap();
    assert!(Store::open_write(root.path()).is_err());
    writer.capture_text(&text("Five steps.")).unwrap();
    let mut reader = Store::open_read(root.path()).unwrap();
    assert!(reader.capture_text(&text("Six steps.")).is_err());
    drop(writer);
    assert!(Store::open_write(root.path()).is_ok());
}

#[test]
fn changed_content_cannot_append_after_a_known_capture_prefix_is_damaged() {
    for damage in ["deleted_receipt", "altered_receipt", "altered_original"] {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store.capture_text(&text("First version.")).unwrap();
        let receipt_path = root
            .path()
            .join(".qboot/knowledge/receipts")
            .join(format!("{:020}-{}.json", first.body.sequence, first.id));
        match damage {
            "deleted_receipt" => fs::remove_file(&receipt_path).unwrap(),
            "altered_receipt" => fs::write(&receipt_path, b"altered outside the store").unwrap(),
            _ => fs::write(
                root.path()
                    .join(".qboot/knowledge/objects")
                    .join(&first.body.original_sha256),
                b"altered outside the store",
            )
            .unwrap(),
        }
        let before: Vec<_> = fs::read_dir(root.path().join(".qboot/knowledge/receipts"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        let next = text("Second version.");
        assert!(
            store.capture_text(&next).is_err(),
            "{damage} cannot become the predecessor of another accepted receipt"
        );
        let after: Vec<_> = fs::read_dir(root.path().join(".qboot/knowledge/receipts"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(before, after);
        assert!(
            !root
                .path()
                .join(".qboot/knowledge/objects")
                .join(&next.original_sha256)
                .exists()
        );
    }
}
