//! Retained captures and currently present documents have distinct authority.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::knowledge::{
    scan::Limits,
    store::{Store, WatchEpoch},
};
use std::{collections::BTreeMap, fs};
const AT: &str = "2026-11-05T21:00:00Z";
#[test]
fn document_removal_changes_presence_without_erasing_the_retained_receipt() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("docs/nested")).unwrap();
    fs::write(root.path().join("docs/nested/notes.txt"), "Five steps.").unwrap();
    let epoch = WatchEpoch::default();
    let mut store = Store::open_write(root.path()).unwrap();
    let first = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    let doc = first.documents.get("docs/nested/notes.txt").unwrap();
    let original = doc.clone();
    fs::remove_file(root.path().join("docs/nested/notes.txt")).unwrap();
    epoch.changed().unwrap();
    let removed = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert!(removed.documents.is_empty());
    assert_ne!(first.head, removed.head);
    assert_eq!(store.current().len(), 1, "retention is not liveness");
    assert_eq!(
        store.load_original(&original.sha256).unwrap(),
        b"Five steps."
    );
    drop(store);
    let store = Store::open_read(root.path()).unwrap();
    assert_eq!(store.inventory(removed.head.as_deref()).unwrap(), removed);
    assert!(
        store.inventory(first.head.as_deref()).is_err(),
        "an expected older head cannot accept a different presence history"
    );
}

#[test]
fn nested_updates_copies_and_renames_keep_distinct_sources_and_repeated_scans_are_idempotent() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("docs/nested")).unwrap();
    let path = root.path().join("docs/nested/a.txt");
    fs::write(&path, "First version.").unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let epoch = WatchEpoch::default();
    let a = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    let raw_head = store.head().map(str::to_owned);
    assert_eq!(
        store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap(),
        a
    );
    assert_eq!(store.head(), raw_head.as_deref());
    fs::write(&path, "Second version.").unwrap();
    epoch.changed().unwrap();
    let b = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert_ne!(
        a.documents["docs/nested/a.txt"].receipt,
        b.documents["docs/nested/a.txt"].receipt
    );
    fs::copy(&path, root.path().join("docs/nested/copy.txt")).unwrap();
    epoch.changed().unwrap();
    let c = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert_eq!(c.documents.len(), 2);
    assert_ne!(
        c.documents["docs/nested/a.txt"].source_id,
        c.documents["docs/nested/copy.txt"].source_id
    );
    fs::rename(&path, root.path().join("docs/nested/renamed.txt")).unwrap();
    epoch.changed().unwrap();
    let d = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    assert!(!d.documents.contains_key("docs/nested/a.txt"));
    assert_eq!(d.documents.len(), 2);
    assert_ne!(
        d.documents["docs/nested/renamed.txt"].source_id,
        c.documents["docs/nested/a.txt"].source_id,
        "a rename does not rewrite old source origins or merge a duplicate-hash copy"
    );
    assert_eq!(
        store
            .load_original(&a.documents["docs/nested/a.txt"].sha256)
            .unwrap(),
        b"First version."
    );
}

#[test]
fn incomplete_scans_preserve_the_last_committed_inventory() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    fs::write(root.path().join("docs/a.txt"), "Retain this source.").unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    let epoch = WatchEpoch::default();
    let first = store
        .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
        .unwrap();
    fs::write(root.path().join("docs/b.txt"), "Another source.").unwrap();
    epoch.changed().unwrap();
    assert!(
        store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits {
                    max_entries: 1,
                    ..Limits::default()
                },
                AT
            )
            .is_err()
    );
    assert_eq!(store.inventory(first.head.as_deref()).unwrap(), first);
}

#[test]
fn ownership_matches_are_present_but_not_reingested_and_outside_edits_are_distinguished() {
    use qboot_core::hash::sha256_hex;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("docs/wiki")).unwrap();
    let path = root.path().join("docs/wiki/index.md");
    fs::write(&path, "Generated index.").unwrap();
    let owned = BTreeMap::from([("docs/wiki/index.md".into(), sha256_hex(b"Generated index."))]);
    let epoch = WatchEpoch::default();
    let mut store = Store::open_write(root.path()).unwrap();
    let first = store
        .refresh_documents(&owned, &epoch, &Limits::default(), AT)
        .unwrap();
    assert!(first.documents.is_empty());
    assert_eq!(first.managed, owned);
    assert!(store.current().is_empty());
    fs::write(&path, "Outside edit to generated index.").unwrap();
    epoch.changed().unwrap();
    let edited = store
        .refresh_documents(&owned, &epoch, &Limits::default(), AT)
        .unwrap();
    assert!(edited.documents["docs/wiki/index.md"].managed_edit);
    assert!(edited.managed.is_empty());
    fs::write(&path, "Generated index.").unwrap();
    epoch.changed().unwrap();
    let restored = store
        .refresh_documents(&owned, &epoch, &Limits::default(), AT)
        .unwrap();
    assert_eq!(restored.managed, owned);
    assert!(restored.documents.is_empty());
    assert_eq!(
        store.current().len(),
        1,
        "outside edit remains retained even when no longer live intake"
    );
}

#[test]
fn extraction_states_are_honest_and_original_bytes_remain_available() {
    use qboot_core::knowledge::store::PresenceStatus;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    for (path, bytes) in [
        ("notes.txt", b"Useful notes.".as_slice()),
        ("empty.txt", b" "),
        ("bad.txt", b"\xff"),
        ("reference.pdf", b"%PDF\x00"),
        ("reference.docx", b"PK\x03\x04"),
        ("audio.wav", b"RIFF\x00"),
        ("unknown.bin", b"binary"),
        (
            "call.vtt",
            b"WEBVTT\n\n00:00.000 --> 00:01.000\nFive steps.\n",
        ),
    ] {
        fs::write(root.path().join("docs").join(path), bytes).unwrap();
    }
    let mut store = Store::open_write(root.path()).unwrap();
    let result = store
        .refresh_documents(
            &BTreeMap::new(),
            &WatchEpoch::default(),
            &Limits::default(),
            AT,
        )
        .unwrap();
    for path in ["notes.txt", "call.vtt"] {
        assert_eq!(
            result.documents[&format!("docs/{path}")].status,
            PresenceStatus::Ready
        );
    }
    for path in ["empty.txt", "bad.txt"] {
        assert_eq!(
            result.documents[&format!("docs/{path}")].status,
            PresenceStatus::InvalidText
        );
    }
    for path in ["reference.pdf", "reference.docx", "audio.wav"] {
        assert_eq!(
            result.documents[&format!("docs/{path}")].status,
            PresenceStatus::ExtractionNeeded
        );
    }
    assert_eq!(
        result.documents["docs/unknown.bin"].status,
        PresenceStatus::Unsupported
    );
    assert_eq!(
        store
            .load_original(&result.documents["docs/bad.txt"].sha256)
            .unwrap(),
        b"\xff"
    );
}
