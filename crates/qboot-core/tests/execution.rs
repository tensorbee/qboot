//! Execution guards must bound policy reads before starting any model/check.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    execution::{DesignInputs, StageInputs},
    project::Project,
};
use std::{fs, os::unix::fs::symlink};

#[test]
fn policy_reading_refuses_links_fifos_and_oversized_files_without_falling_back() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let project = Project::load(dir.path()).unwrap();
    assert!(DesignInputs::capture(&project).is_ok());
    let registry = dir.path().join(".qboot/guards/registry.toml");
    fs::create_dir_all(registry.parent().unwrap()).unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    symlink(outside.path(), &registry).unwrap();
    assert!(DesignInputs::capture(&project).is_err());
    fs::remove_file(&registry).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&registry)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        DesignInputs::capture(&project).is_err(),
        "nonblocking ordinary-file checks must refuse the FIFO"
    );
    fs::remove_file(&registry).unwrap();
    let file = fs::File::create(&registry).unwrap();
    file.set_len(1024 * 1024 + 1).unwrap();
    assert!(DesignInputs::capture(&project).is_err());
    fs::remove_file(registry).unwrap();
    let prompt = dir.path().join(".qboot/prompts/implementer.md");
    fs::create_dir_all(prompt.parent().unwrap()).unwrap();
    symlink(outside.path(), &prompt).unwrap();
    assert!(
        qboot_core::prompts::Prompt::load(dir.path(), "implementer").is_err(),
        "an unsafe project override is not a missing prompt"
    );
}

#[test]
fn accepted_writes_advance_only_the_declared_outputs_on_the_exact_baseline() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let before = StageInputs::capture(&Project::load(dir.path()).unwrap()).unwrap();
    let files = vec![qboot_core::code_loop::CodeFile {
        path: "src/new.rs".into(),
        content: "// accepted output\n".into(),
    }];
    qboot_core::fsio::confined::write(
        dir.path(),
        &files[0].path,
        files[0].content.as_bytes(),
        None,
    )
    .unwrap();
    let after = before.after_write(dir.path(), &files).unwrap();
    assert!(after.matches_fresh(dir.path()));
    fs::write(dir.path().join("scripts/helper.py"), "outside edit\n").unwrap();
    assert!(
        before.after_write(dir.path(), &files).is_err(),
        "unrelated changes cannot join accepted output"
    );
    assert!(!after.matches_fresh(dir.path()));
}
