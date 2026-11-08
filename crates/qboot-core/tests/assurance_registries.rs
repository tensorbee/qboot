//! Registry observation is not review, guard execution or plan approval.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{assurance::ObservedAssurance, hash::sha256_hex, project::Project};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};
fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn setup(root: &Path) -> (Value, Value) {
    qboot_testkit::sprint0::write_project(root).unwrap();
    let skill = "# Rust contracts\n\nPreserve the exact approved function signatures.\n";
    let checker = "#!/usr/bin/env python3\n# Observation fixture only; this is not an accepted or executed guard.\nraise SystemExit(0)\n";
    put(root, ".qboot/skills/rust-contracts.md", skill);
    put(root, "scripts/check_contracts.py", checker);
    put(
        root,
        "guard-fixtures/positive/example.txt",
        "an approved example\n",
    );
    put(
        root,
        "guard-fixtures/negative/example.txt",
        "a violating example\n",
    );
    let skills = json!({"version":1,"skills":[{"id":"rust-contracts","path":".qboot/skills/rust-contracts.md","sha256":sha256_hex(skill.as_bytes()),"technology":"rust","traces":["R-CON-001"]}]});
    let guards = json!({"version":1,"guards":[{"id":"contract-boundary","purpose":"Check the arithmetic contract boundary.","domains":["workflow"],"traces":["R-CON-001"],"checker_files":[{"path":"scripts/check_contracts.py","sha256":sha256_hex(checker.as_bytes())}],"command":["python3","scripts/check_contracts.py","@subjects"],"self_test":["python3","scripts/check_contracts.py","--self-test"],"subjects":["src/"],"positive_inputs":["guard-fixtures/positive/"],"negative_inputs":["guard-fixtures/negative/"],"trigger_inputs":["docs/architecture.md"]}]});
    (skills, guards)
}
fn registries(root: &Path, skills: &Value, guards: &Value) {
    put(
        root,
        ".qboot/skills/registry.toml",
        &toml::to_string(skills).unwrap(),
    );
    put(
        root,
        ".qboot/guards/registry.toml",
        &toml::to_string(guards).unwrap(),
    );
}
#[test]
fn observed_registries_bind_actual_clauses_checker_files_and_derived_subjects() {
    let dir = tempfile::tempdir().unwrap();
    let (skills, guards) = setup(dir.path());
    registries(dir.path(), &skills, &guards);
    let project = Project::load(dir.path()).unwrap();
    let observed = ObservedAssurance::inspect(&project).unwrap();
    assert!(observed.missing_registries().is_empty());
    assert_eq!(observed.skills().len(), 1);
    assert!(
        observed.skills()[0]
            .text
            .contains("exact approved function signatures")
    );
    let guard = &observed.guards()[0];
    assert_eq!(
        guard
            .subjects
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["src/lib.rs"]
    );
    assert_eq!(guard.positive_inputs.len(), 1);
    assert_eq!(guard.negative_inputs.len(), 1);
    assert!(
        guard
            .checker_inputs
            .contains_key("scripts/check_contracts.py")
    );
    assert!(guard.trigger_inputs.contains_key("docs/architecture.md"));
    observed.require_current().unwrap();
    for (path, content) in [
        ("src/lib.rs", "// changed subject\n"),
        ("scripts/check_contracts.py", "// changed checker\n"),
        (".qboot/skills/rust-contracts.md", "# Changed guidance\n"),
        (
            "guard-fixtures/negative/example.txt",
            "changed negative fixture\n",
        ),
        ("docs/architecture.md", "# Changed trigger\n"),
    ] {
        let original = fs::read(dir.path().join(path)).unwrap();
        put(dir.path(), path, content);
        assert!(observed.require_current().is_err(), "{path}");
        fs::write(dir.path().join(path), original).unwrap();
        observed.require_current().unwrap();
    }
    put(dir.path(), "src/new.rs", "// inserted subject\n");
    assert!(observed.require_current().is_err());
}
#[test]
fn missing_registries_stay_unknown_and_new_registrations_are_discovered() {
    let dir = tempfile::tempdir().unwrap();
    let (skills, guards) = setup(dir.path());
    let project = Project::load(dir.path()).unwrap();
    let missing = ObservedAssurance::inspect(&project).unwrap();
    assert_eq!(missing.missing_registries().len(), 2);
    missing.require_current().unwrap();
    registries(dir.path(), &skills, &guards);
    assert!(missing.require_current().is_err());
    let current = ObservedAssurance::inspect(&project).unwrap();
    assert_eq!(current.guards().len(), 1);
    assert_eq!(current.skills().len(), 1);
}
#[test]
fn incomplete_or_unbound_guard_declarations_cannot_be_observed_as_complete() {
    let dir = tempfile::tempdir().unwrap();
    let (skills, guards) = setup(dir.path());
    for fault in [
        "version",
        "unknown_status",
        "trace",
        "checker_hash",
        "missing_checker",
        "outside_checker",
        "missing_subjects",
        "partial_empty_subjects",
        "missing_negative",
        "overlapping_proof",
        "inline_command",
        "wrong_entry",
        "missing_manifest",
        "duplicate_manifest",
        "unsupported_program",
        "missing_self_test",
        "duplicate_id",
    ] {
        let mut g = guards.clone();
        match fault {
            "version" => g["version"] = 2.into(),
            "unknown_status" => g["guards"][0]["passed"] = true.into(),
            "trace" => g["guards"][0]["traces"] = json!(["R-CON-999"]),
            "checker_hash" => g["guards"][0]["checker_files"][0]["sha256"] = "0".repeat(64).into(),
            "missing_checker" => {
                g["guards"][0]["checker_files"][0]["path"] = "scripts/missing.py".into()
            }
            "outside_checker" => {
                g["guards"][0]["checker_files"][0]["path"] = "../outside.py".into()
            }
            "missing_subjects" => g["guards"][0]["subjects"] = json!(["missing/"]),
            "partial_empty_subjects" => g["guards"][0]["subjects"] = json!(["src/", "missing/"]),
            "missing_negative" => g["guards"][0]["negative_inputs"] = json!(["missing/"]),
            "overlapping_proof" => {
                g["guards"][0]["negative_inputs"] = g["guards"][0]["positive_inputs"].clone()
            }
            "inline_command" => {
                g["guards"][0]["command"] = json!(["python3", "-c", "print('pass')", "@subjects"])
            }
            "wrong_entry" => {
                g["guards"][0]["command"] = json!(["python3", "scripts/unbound.py", "@subjects"])
            }
            "missing_manifest" => {
                g["guards"][0]["command"] = json!(["python3", "scripts/check_contracts.py"])
            }
            "duplicate_manifest" => {
                g["guards"][0]["command"] = json!([
                    "python3",
                    "scripts/check_contracts.py",
                    "@subjects",
                    "@subjects"
                ])
            }
            "unsupported_program" => {
                g["guards"][0]["command"] =
                    json!(["eval", "scripts/check_contracts.py", "@subjects"])
            }
            "missing_self_test" => {
                g["guards"][0].as_object_mut().unwrap().remove("self_test");
            }
            "duplicate_id" => {
                let row = g["guards"][0].clone();
                g["guards"].as_array_mut().unwrap().push(row);
            }
            _ => unreachable!(),
        }
        registries(dir.path(), &skills, &g);
        let project = Project::load(dir.path()).unwrap();
        assert!(ObservedAssurance::inspect(&project).is_err(), "{fault}");
    }
}
#[test]
fn checker_and_skill_links_permission_changes_and_stale_requirements_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (skills, guards) = setup(dir.path());
    registries(dir.path(), &skills, &guards);
    let project = Project::load(dir.path()).unwrap();
    let observed = ObservedAssurance::inspect(&project).unwrap();
    let checker = dir.path().join("scripts/check_contracts.py");
    let bytes = fs::read(&checker).unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    fs::write(outside.path(), &bytes).unwrap();
    fs::remove_file(&checker).unwrap();
    symlink(outside.path(), &checker).unwrap();
    assert!(observed.require_current().is_err());
    assert!(ObservedAssurance::inspect(&project).is_err());
    fs::remove_file(&checker).unwrap();
    fs::write(&checker, &bytes).unwrap();
    observed.require_current().unwrap();
    let skill = dir.path().join(".qboot/skills/rust-contracts.md");
    let skill_bytes = fs::read(&skill).unwrap();
    let outside_skill = tempfile::NamedTempFile::new().unwrap();
    fs::write(outside_skill.path(), &skill_bytes).unwrap();
    fs::remove_file(&skill).unwrap();
    symlink(outside_skill.path(), &skill).unwrap();
    assert!(observed.require_current().is_err());
    assert!(ObservedAssurance::inspect(&project).is_err());
    fs::remove_file(&skill).unwrap();
    fs::write(&skill, &skill_bytes).unwrap();
    observed.require_current().unwrap();
    assert_eq!(fs::read(outside_skill.path()).unwrap(), skill_bytes);
    let mode = fs::metadata(&checker).unwrap().permissions().mode();
    fs::set_permissions(&checker, fs::Permissions::from_mode(0o400)).unwrap();
    assert!(observed.require_current().is_err());
    fs::set_permissions(&checker, fs::Permissions::from_mode(mode)).unwrap();
    observed.require_current().unwrap();
    put(dir.path(), "docs/requirements.toml", "version=1\n");
    assert!(observed.require_current().is_err());
    assert!(ObservedAssurance::inspect(&project).is_err());
    assert_eq!(fs::read(outside.path()).unwrap(), bytes);
}

#[test]
fn skill_declarations_require_real_bounded_text_and_canonical_source_versions() {
    let dir = tempfile::tempdir().unwrap();
    let (skills, guards) = setup(dir.path());
    for fault in [
        "hash",
        "trace",
        "technology",
        "outside",
        "trusted_status",
        "duplicate",
    ] {
        let mut s = skills.clone();
        match fault {
            "hash" => s["skills"][0]["sha256"] = "0".repeat(64).into(),
            "trace" => s["skills"][0]["traces"] = json!(["R-CON-999"]),
            "technology" => s["skills"][0]["technology"] = "".into(),
            "outside" => s["skills"][0]["path"] = "docs/architecture.md".into(),
            "trusted_status" => s["skills"][0]["approved"] = true.into(),
            "duplicate" => {
                let row = s["skills"][0].clone();
                s["skills"].as_array_mut().unwrap().push(row);
            }
            _ => unreachable!(),
        }
        registries(dir.path(), &s, &guards);
        let project = Project::load(dir.path()).unwrap();
        assert!(ObservedAssurance::inspect(&project).is_err(), "{fault}");
    }
    for text in ["   \n".to_string(), "x".repeat(17 * 1024)] {
        let mut s = skills.clone();
        s["skills"][0]["sha256"] = sha256_hex(text.as_bytes()).into();
        put(dir.path(), ".qboot/skills/rust-contracts.md", &text);
        registries(dir.path(), &s, &guards);
        let project = Project::load(dir.path()).unwrap();
        assert!(
            ObservedAssurance::inspect(&project).is_err(),
            "empty or oversized guidance must not be silently accepted or truncated"
        );
    }
}
