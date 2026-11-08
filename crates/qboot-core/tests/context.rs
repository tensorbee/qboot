//! Expanded system instructions are mandatory context, not free prompt tokens.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use qboot_core::{
    context::{Params, assemble},
    error::CoreError,
    project::Project,
    prompts::Prompt,
};

#[cfg(unix)]
#[test]
fn planning_file_inventory_includes_actual_code_and_read_only_oracles() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("qboot.toml"),
        "[intake]\nname='inventory'\n",
    )
    .unwrap();
    fs::write(dir.path().join("Cargo.toml"), "[package]\nname='sample'\n").unwrap();
    fs::create_dir(dir.path().join("tests")).unwrap();
    fs::write(
        dir.path().join("tests/acceptance.rs"),
        "// Independent oracle.\n",
    )
    .unwrap();
    fs::set_permissions(
        dir.path().join("tests/acceptance.rs"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    let mut prompt = Prompt::parse(
        "custom.md",
        "+++\nrole='task-carder'\n+++\nPlan.\n=== TASK ===\nUse the existing paths.\n",
    )
    .unwrap();
    prompt.slots.push(qboot_core::prompts::Slot {
        name: "Existing files".into(),
        source: "files:existing".into(),
        priority: 1,
        truncate: None,
    });
    let assembled = assemble(&project, &prompt, &Params::default(), None, 5000).unwrap();
    assert!(
        assembled.user.contains("Cargo.toml [writable]"),
        "{}",
        assembled.user
    );
    assert!(
        assembled.user.contains("tests/acceptance.rs [read-only]"),
        "{}",
        assembled.user
    );
    assert!(assembled.metadata_inputs.contains_key("@code-files"));
    assert!(!project.files.contains(&"Cargo.toml".into()));
}

#[test]
fn decision_packet_slots_refuse_outside_the_packet_preparation_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("qboot.toml"),
        "[intake]\nname='packet-slot'\n",
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    for role in ["interviewer", "reviewer", "repairer"] {
        for priority in [1, 2] {
            let prompt = Prompt::parse("custom.md", &format!("+++\nrole='{role}'\n[[slot]]\nname='Required decision'\nsource='interview:decision'\npriority={priority}\n+++\nRead.\n=== TASK ===\nReview.\n")).unwrap();
            let out = assemble(&project, &prompt, &Params::default(), None, 5000);
            assert!(
                matches!(out, Err(CoreError::Refused(ref m)) if m.contains("interview:decision")),
                "unprepared packet input must never become (none): {out:?}"
            );
        }
    }
}

#[test]
fn expanded_system_instructions_count_toward_the_call_budget() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname = 'pilot'\n").unwrap();
    let project = Project::load(dir.path()).unwrap();
    let prompt = Prompt::parse("reviewer.md", "+++\nrole='reviewer'\n+++\nLens: {{lens}}.\n{{lens_instructions}}\n=== TASK ===\nReview.\n").unwrap();
    let params = Params {
        values: vec![
            ("lens", "prose".into()),
            ("lens_instructions", "Preserve meaning. ".repeat(1000)),
        ],
    };
    let result = assemble(&project, &prompt, &params, None, 100);
    assert!(matches!(result, Err(CoreError::OverBudget { .. })));
    let assembled = assemble(&project, &prompt, &params, None, 20_000).unwrap();
    assert!(
        assembled
            .system
            .starts_with("Lens: prose.\nPreserve meaning.")
    );
    let expected = qboot_model::tokens::estimate(&assembled.system).tokens
        + qboot_model::tokens::estimate(&assembled.user).tokens;
    assert_eq!(assembled.tokens, expected);
}

#[test]
fn explicit_sources_keep_exact_bytes_missing_inputs_and_glob_population() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='sources'\n").unwrap();
    std::fs::create_dir(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/reference.txt"),
        "Original reference.\n",
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    let prompt = Prompt::parse("custom.md", "+++\nrole='interviewer'\n[[slot]]\nname='Reference'\nsource='glob:docs/*.txt'\npriority=1\n[[slot]]\nname='Optional'\nsource='file:docs/optional.txt'\npriority=2\n+++\nRead.\n=== TASK ===\nAsk.\n").unwrap();
    let first = assemble(&project, &prompt, &Params::default(), None, 5000).unwrap();
    assert!(first.user.contains("Original reference."));
    let token = &first.metadata_inputs["docs/reference.txt"];
    assert!(token.starts_with(&qboot_core::hash::sha256_hex(b"Original reference.\n")));
    assert_eq!(first.metadata_inputs["docs/optional.txt"], "absent");
    assert!(first.metadata_inputs.contains_key("@glob:docs/*.txt"));
    std::fs::write(
        dir.path().join("docs/reference.txt"),
        "Changed reference.\n",
    )
    .unwrap();
    assert!(assemble(&project, &prompt, &Params::default(), None, 5000).is_err());
    std::fs::write(
        dir.path().join("docs/reference.txt"),
        "Original reference.\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("docs/new.txt"), "New matching input.\n").unwrap();
    assert!(assemble(&project, &prompt, &Params::default(), None, 5000).is_err());
}

#[test]
fn explicit_files_outside_the_sidebar_are_read_and_witnessed_without_adoption() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='sources'\n").unwrap();
    std::fs::write(dir.path().join("README.md"), "External reference.\n").unwrap();
    let project = Project::load(dir.path()).unwrap();
    let prompt = Prompt::parse("custom.md", "+++\nrole='interviewer'\n[[slot]]\nname='Reference'\nsource='file:README.md'\npriority=1\n+++\nRead.\n=== TASK ===\nAsk.\n").unwrap();
    let asm = assemble(&project, &prompt, &Params::default(), None, 5000).unwrap();
    assert!(asm.user.contains("External reference."));
    assert!(
        asm.metadata_inputs["README.md"]
            .starts_with(&qboot_core::hash::sha256_hex(b"External reference.\n"))
    );
    assert!(!project.files.contains(&"README.md".into()));
}

#[test]
fn missing_task_and_system_parameters_are_refused_before_source_reads() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='guard'\n").unwrap();
    let project = Project::load(dir.path()).unwrap();
    for template in [
        "Use {{project_type}}.\n=== TASK ===\nAsk.",
        "Ask.\n=== TASK ===\nUse {{project_type}}.",
    ] {
        let prompt = Prompt::parse("custom.md", &format!("+++\nrole='interviewer'\n[[slot]]\nname='Missing'\nsource='file:missing.txt'\npriority=1\n+++\n{template}")).unwrap();
        let result = assemble(&project, &prompt, &Params::default(), None, 5000);
        assert!(
            matches!(result, Err(CoreError::Refused(ref message)) if message.contains("project_type") && message.contains("parameter")),
            "{result:?}"
        );
    }
}

#[test]
fn braces_in_source_text_and_parameter_values_are_never_template_parameters() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='literal'\n").unwrap();
    std::fs::write(
        dir.path().join("reference.txt"),
        "Owner example: {{project_type}} and {{unknown}}.\n",
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    let prompt = Prompt::parse("custom.md", "+++\nrole='interviewer'\n[[slot]]\nname='Reference'\nsource='file:reference.txt'\npriority=1\n+++\nUse {{layer}}.\n=== TASK ===\nRound {{round}}.").unwrap();
    let params = Params {
        values: vec![("layer", "{{project_type}}".into()), ("round", "".into())],
    };
    let assembled = assemble(&project, &prompt, &params, None, 5000).unwrap();
    assert_eq!(assembled.system, "Use {{project_type}}.");
    assert!(
        assembled
            .user
            .contains("Owner example: {{project_type}} and {{unknown}}.")
    );
    assert!(assembled.user.ends_with("Round .\n"));
}

#[test]
fn an_unfinished_template_parameter_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='guard'\n").unwrap();
    let project = Project::load(dir.path()).unwrap();
    let prompt = Prompt::parse(
        "custom.md",
        "+++\nrole='interviewer'\n+++\nAsk.\n=== TASK ===\nUse {{project_type.",
    )
    .unwrap();
    let result = assemble(&project, &prompt, &Params::default(), None, 5000);
    assert!(
        matches!(result, Err(CoreError::Refused(ref message)) if message.contains("unfinished") && message.contains("parameter")),
        "{result:?}"
    );
}
