//! Source discovery must not trust uploaded ownership markers or follow links.
#![cfg(unix)]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{collections::BTreeMap, fs, os::unix::fs::symlink, path::Path};

use qboot_core::{
    hash::sha256_hex,
    knowledge::scan::{Limits, SourceFormat, scan},
};

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn nested_formats_and_original_binary_bytes_are_tracked_without_claiming_extraction() {
    let root = tempfile::tempdir().unwrap();
    for (path, bytes) in [
        ("docs/customer/notes.md", b"# Notes\nFive steps.".as_slice()),
        (
            "docs/customer/call.vtt",
            b"WEBVTT\n\n00:00.000 --> 00:02.000\nFive steps.",
        ),
        ("docs/reference.pdf", b"%PDF-1.7\xff\x00"),
        ("docs/reference.docx", b"PK\x03\x04\xff\x00"),
        ("docs/call.wav", b"RIFF\x00"),
    ] {
        write(root.path(), path, bytes);
    }
    let found = scan(root.path(), &Limits::default(), &BTreeMap::new());
    assert!(found.complete, "{:?}", found.problems);
    assert_eq!(found.files.len(), 5);
    let pdf = found
        .files
        .iter()
        .find(|f| f.path.ends_with(".pdf"))
        .unwrap();
    assert_eq!(pdf.format, SourceFormat::Pdf);
    assert_eq!(pdf.original, b"%PDF-1.7\xff\x00");
    assert_eq!(pdf.sha256, sha256_hex(&pdf.original));
    assert_eq!(
        found
            .files
            .iter()
            .find(|f| f.path.ends_with(".wav"))
            .unwrap()
            .format,
        SourceFormat::ExtractionNeeded
    );
}

#[test]
fn file_and_directory_symlinks_are_reported_without_reading_their_targets() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.md", b"outside secret");
    write(root.path(), "docs/real.md", b"inside source");
    symlink(
        outside.path().join("secret.md"),
        root.path().join("docs/link.md"),
    )
    .unwrap();
    symlink(outside.path(), root.path().join("docs/folder")).unwrap();
    let found = scan(root.path(), &Limits::default(), &BTreeMap::new());
    assert!(!found.complete);
    assert_eq!(found.files.len(), 1);
    assert_eq!(found.files[0].original, b"inside source");
    assert_eq!(
        found
            .problems
            .iter()
            .filter(|p| p.code == "knowledge.scan.symlink")
            .count(),
        2
    );
    let replaced = tempfile::tempdir().unwrap();
    symlink(outside.path(), replaced.path().join("docs")).unwrap();
    assert!(!scan(replaced.path(), &Limits::default(), &BTreeMap::new()).complete);
}

#[test]
fn invalid_root_types_are_rejected_before_scanning() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "docs/secret.txt", b"outside");
    symlink(outside.path(), root.path().join("alias")).unwrap();
    write(root.path(), "ordinary.txt", b"not a directory");
    for path in [root.path().join("alias"), root.path().join("ordinary.txt")] {
        let found = scan(&path, &Limits::default(), &BTreeMap::new());
        assert!(!found.complete);
        assert!(found.files.is_empty());
    }
}

#[test]
fn ownership_is_hash_bound_and_never_granted_by_a_document_marker() {
    let root = tempfile::tempdir().unwrap();
    let canonical = b"<!-- qboot:doc layer=vision version=1 -->\n# Vision";
    write(root.path(), "docs/vision.md", canonical);
    write(root.path(), "docs/upload.md", canonical);
    let owned = BTreeMap::from([("docs/vision.md".into(), sha256_hex(canonical))]);
    let first = scan(root.path(), &Limits::default(), &owned);
    assert!(first.complete);
    assert_eq!(first.files.len(), 1);
    assert_eq!(first.files[0].path, "docs/upload.md");
    write(root.path(), "docs/vision.md", b"Externally changed vision");
    let changed = scan(root.path(), &Limits::default(), &owned);
    assert!(changed.complete);
    assert!(
        changed
            .files
            .iter()
            .find(|f| f.path == "docs/vision.md")
            .unwrap()
            .managed_edit
    );
    assert_eq!(
        first.files[0].original, canonical,
        "earlier observed bytes are retained"
    );
}

#[test]
fn scan_budgets_report_incomplete_instead_of_a_successful_partial_inventory() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "docs/a.txt", b"12345");
    write(root.path(), "docs/b.txt", b"12345");
    write(root.path(), "docs/nested/deep/c.txt", b"12345");
    for limits in [
        Limits {
            max_file_bytes: 4,
            ..Limits::default()
        },
        Limits {
            max_total_bytes: 8,
            ..Limits::default()
        },
        Limits {
            max_entries: 1,
            ..Limits::default()
        },
        Limits {
            max_depth: 1,
            ..Limits::default()
        },
    ] {
        let found = scan(root.path(), &limits, &BTreeMap::new());
        assert!(!found.complete);
        assert!(
            found
                .problems
                .iter()
                .any(|p| p.code == "knowledge.scan.budget")
        );
    }
}

#[test]
fn special_files_are_explicit_problems() {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "docs/normal.txt", b"text");
    let _socket = std::os::unix::net::UnixListener::bind(root.path().join("docs/s")).unwrap();
    let found = scan(root.path(), &Limits::default(), &BTreeMap::new());
    assert!(!found.complete);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.code == "knowledge.scan.special")
    );
    assert_eq!(found.files.len(), 1);
}

// APFS rejects this filename before qboot can observe it. Linux permits it, so
// exercise the scanner's rejection there rather than assuming every Unix
// filesystem accepts arbitrary byte names.
#[cfg(target_os = "linux")]
#[test]
fn non_utf8_names_are_explicit_problems() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("docs")).unwrap();
    fs::write(
        root.path()
            .join("docs")
            .join(OsString::from_vec(b"bad\xff.txt".to_vec())),
        b"text",
    )
    .unwrap();
    let found = scan(root.path(), &Limits::default(), &BTreeMap::new());
    assert!(!found.complete);
    assert!(
        found
            .problems
            .iter()
            .any(|p| p.code == "knowledge.scan.name")
    );
    assert!(found.files.is_empty());
}
