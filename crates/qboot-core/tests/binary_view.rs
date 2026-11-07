//! Known binary documents never enter the UTF-8 source-code viewer.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{engine::Engine, project::Project};
use std::{fs, os::unix::fs::symlink};

#[test]
fn binary_view_returns_no_raw_body_even_when_the_bytes_happen_to_be_utf8() {
    let root = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(root.path()).unwrap();
    for (name, raw) in [
        ("reference.pdf", b"%PDF-1.7\nprivate PDF stream".as_slice()),
        ("reference.DOCX", b"PK\x03\x04\xff\0"),
        ("recording.wav", b"RIFF\xff\0"),
        ("scan.PNG", b"\x89PNG\r\n\xff"),
    ] {
        let path = format!("docs/{name}");
        fs::write(root.path().join(&path), raw).unwrap();
        let project = Project::load(root.path()).unwrap();
        let view = project.view(&path).unwrap();
        assert_eq!(
            view.binary_bytes.as_deref(),
            Some(raw.len().to_string().as_str())
        );
        assert!(
            view.text.is_empty(),
            "raw binary content escaped for {path}"
        );
        assert!(view.blocks.is_none());
        assert!(!view.generated);
        assert!(view.problem.is_none());
        let engine = Engine::open(root.path(), true).unwrap();
        assert!(engine.view(&path).unwrap().text.is_empty());
        assert_eq!(fs::read(root.path().join(&path)).unwrap(), raw);
        assert!(
            !root
                .path()
                .join(qboot_core::knowledge::store::checkpoint::PATH)
                .exists(),
            "viewing a legacy document must not activate tracking"
        );
    }
    fs::write(root.path().join("docs/plain.txt"), "Keep this text.").unwrap();
    assert_eq!(
        Project::load(root.path())
            .unwrap()
            .view("docs/plain.txt")
            .unwrap()
            .text,
        "Keep this text."
    );
}

#[test]
fn binary_metadata_refuses_missing_files_links_special_files_and_unsafe_paths() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(root.path()).unwrap();
    fs::write(outside.path().join("secret.pdf"), "outside").unwrap();
    let project = Project::load(root.path()).unwrap();
    symlink(
        outside.path().join("secret.pdf"),
        root.path().join("docs/link.pdf"),
    )
    .unwrap();
    symlink(outside.path(), root.path().join("docs/linked")).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(root.path().join("docs/pipe.pdf"))
            .status()
            .unwrap()
            .success()
    );
    for path in [
        "docs/link.pdf",
        "docs/linked/secret.pdf",
        "docs/pipe.pdf",
        "docs/missing.pdf",
        "docs/../secret.pdf",
        "/tmp/secret.pdf",
    ] {
        assert!(project.view(path).is_err(), "accepted {path}");
    }
}
