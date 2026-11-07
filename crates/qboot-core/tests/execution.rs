//! Execution guards must bound policy reads before starting any model/check.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    execution::{DesignInputs, StageInputs},
    project::Project,
};
use std::{fs, os::unix::fs::symlink};

fn feature_review(scope: &str) -> qboot_core::review::Ledger {
    serde_json::from_value(serde_json::json!({
        "runId":"feature-test", "artifact":".qboot/features/STORY-001/proposal.json",
        "kind":"feature_design", "authorRole":"feature-designer", "scope":scope,
        "startedAt":"2026-11-07T00:00:00Z", "maxAttempts":2,
        "attempts":[], "status":"needs_human"
    }))
    .unwrap()
}

#[test]
fn feature_design_review_cannot_accept_missing_or_stale_workspace_witnesses() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let mut ledger = feature_review("feature-design:STORY-001");
    assert!(
        qboot_core::execution::require_current(&ledger, dir.path()).is_err(),
        "a draft review needs an exact workspace witness even though it cannot execute a feature"
    );
    ledger.frozen_inputs = Some(StageInputs::capture(&Project::load(dir.path()).unwrap()).unwrap());
    qboot_core::execution::require_current(&ledger, dir.path()).unwrap();
    fs::write(
        dir.path().join("src/lib.rs"),
        "// changed repository facts\n",
    )
    .unwrap();
    assert!(qboot_core::execution::require_current(&ledger, dir.path()).is_err());
    assert!(
        !qboot_core::execution::execution_scope(&ledger.scope),
        "protecting a draft must not select Sprint 0 execution authority"
    );
}

#[test]
fn malformed_feature_review_scopes_refuse_even_with_current_inputs() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    for scope in [
        "feature-design:",
        "feature-design:../STORY-001",
        "feature-design:STORY-0001",
    ] {
        let mut ledger = feature_review(scope);
        ledger.frozen_inputs =
            Some(StageInputs::capture(&Project::load(dir.path()).unwrap()).unwrap());
        assert!(
            qboot_core::execution::require_current(&ledger, dir.path()).is_err(),
            "{scope}"
        );
    }
}

#[test]
fn a_feature_review_kind_cannot_be_relabelled_into_an_unprotected_scope() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    for scope in ["vision", "story:STORY-001"] {
        let mut ledger = feature_review(scope);
        ledger.frozen_inputs =
            Some(StageInputs::capture(&Project::load(dir.path()).unwrap()).unwrap());
        assert!(
            qboot_core::execution::require_current(&ledger, dir.path()).is_err(),
            "{scope}"
        );
    }
    let mut ledger = feature_review("feature-design:STORY-001");
    ledger.kind = "question_batch".into();
    ledger.frozen_inputs = Some(StageInputs::capture(&Project::load(dir.path()).unwrap()).unwrap());
    assert!(
        qboot_core::execution::require_current(&ledger, dir.path()).is_err(),
        "a feature namespace must not accept another artifact kind"
    );
}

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
