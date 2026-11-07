#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::knowledge::{
    scan::Limits,
    store::{Store, WatchEpoch, checkpoint},
};
use std::{collections::BTreeMap, fs};
const AT: &str = "2026-11-06T12:00:00Z";
fn root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("docs/nested")).unwrap();
    fs::create_dir_all(root.path().join(".qboot/knowledge")).unwrap();
    fs::write(
        root.path().join(checkpoint::PATH),
        checkpoint::initial().unwrap(),
    )
    .unwrap();
    fs::write(root.path().join("docs/nested/a.txt"), "First source.\n").unwrap();
    root
}
#[test]
fn a_tracked_reopen_refuses_a_missing_or_corrupt_checkpoint() {
    for missing in [true, false] {
        let root = root();
        let mut store = Store::open_write(root.path()).unwrap();
        store
            .refresh_tracked_documents(
                &BTreeMap::new(),
                &WatchEpoch::default(),
                &Limits::default(),
                AT,
                || Ok(()),
            )
            .unwrap();
        drop(store);
        if missing {
            fs::remove_file(root.path().join(checkpoint::PATH)).unwrap();
        } else {
            fs::write(root.path().join(checkpoint::PATH), "{broken}").unwrap();
        }
        let mut store = Store::open_write(root.path()).unwrap();
        assert!(
            store
                .refresh_tracked_documents(
                    &BTreeMap::new(),
                    &WatchEpoch::default(),
                    &Limits::default(),
                    AT,
                    || Ok(())
                )
                .is_err()
        );
        assert_eq!(
            store.current().len(),
            1,
            "retained evidence remains available"
        );
    }
}
#[test]
fn a_tracked_reopen_cannot_adopt_a_truncated_presence_tail() {
    let root = root();
    let mut store = Store::open_write(root.path()).unwrap();
    let epoch = WatchEpoch::default();
    let first = store
        .refresh_tracked_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT, || Ok(()))
        .unwrap();
    fs::write(root.path().join("docs/nested/a.txt"), "Second source.\n").unwrap();
    epoch.changed().unwrap();
    let second = store
        .refresh_tracked_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT, || Ok(()))
        .unwrap();
    assert_ne!(first.head, second.head);
    drop(store);
    let latest = fs::read_dir(root.path().join(".qboot/knowledge/presence"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .max()
        .unwrap();
    fs::remove_file(latest).unwrap();
    let mut store = Store::open_write(root.path()).unwrap();
    assert!(
        store
            .refresh_tracked_documents(
                &BTreeMap::new(),
                &WatchEpoch::default(),
                &Limits::default(),
                AT,
                || Ok(())
            )
            .is_err()
    );
}
