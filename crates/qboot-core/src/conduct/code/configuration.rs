//! Small, witnessed manifest declarations for code calls. This does not resolve
//! Cargo workspaces, execute tools or infer an installed compiler/active edition.
use crate::{error::CoreError, execution::StageInputs, planning::TaskDoc};
use std::{collections::BTreeSet, path::Path};

const FILE_LIMIT: usize = 64 * 1024;
const READ_LIMIT: usize = 256 * 1024;
const RESULT_LIMIT: usize = 8 * 1024;

pub(super) const MICROTASK_INPUT_TOKENS: u32 = 6000;

pub(super) fn budget(model_budget: u32, scoped: bool) -> u32 {
    if scoped {
        model_budget.min(MICROTASK_INPUT_TOKENS)
    } else {
        model_budget
    }
}

pub(super) fn require_complete(prompt: &mut crate::prompts::Prompt) {
    for slot in &mut prompt.slots {
        slot.priority = 1;
        slot.truncate = None;
    }
}

fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(format!("Rust configuration context: {}", message.into()))
}

pub(super) fn assemble_author(
    project: &crate::project::Project,
    prompt: &crate::prompts::Prompt,
    params: &crate::context::Params,
    facts: Option<&str>,
    budget: u32,
) -> Result<crate::context::Assembled, CoreError> {
    let mut prompt = prompt.clone();
    let review = facts.map(|facts| {
        // Source data belongs in a literal slot, never in template syntax.
        // Let the normal assembler budget all required/optional slots together.
        if prompt.slots.iter().any(|s| s.source == "review:inputs") {
            require_inputs(&mut prompt);
        } else {
            prompt.slots.push(crate::prompts::Slot {
                name: "Pinned execution inputs".into(),
                source: "review:inputs".into(),
                priority: 1,
                truncate: None,
            });
        }
        crate::context::ReviewSlots {
            inputs: facts.to_string(),
            ..Default::default()
        }
    });
    crate::context::assemble(project, &prompt, params, review.as_ref(), budget)
}

/// Project prompt customizations cannot omit or truncate pinned code inputs.
pub(super) fn require_inputs(prompt: &mut crate::prompts::Prompt) {
    prompt.require_review_inputs();
}

fn manifests(task: &TaskDoc) -> Result<BTreeSet<String>, CoreError> {
    if task.files.len() > 128 {
        return Err(refused("task file population exceeds its budget"));
    }
    let mut paths = BTreeSet::new();
    for path in &task.files {
        let path = path.strip_prefix("new:").unwrap_or(path);
        if !path.ends_with(".rs") {
            continue;
        }
        let parts: Vec<_> = path.split('/').collect();
        if path.len() > 1024
            || parts.len() > 32
            || path.contains('\\')
            || path.chars().any(char::is_control)
            || parts.iter().any(|p| matches!(*p, "" | "." | ".."))
        {
            return Err(refused("task path is outside its admission limits"));
        }
        paths.insert("Cargo.toml".into());
        for end in 1..parts.len() {
            paths.insert(format!("{}/Cargo.toml", parts[..end].join("/")));
        }
        if paths.len() > 32 {
            return Err(refused(
                "ancestor manifest population exceeds its budget; split the task",
            ));
        }
    }
    Ok(paths)
}

fn declaration(value: Option<&toml::Value>, inherit: bool) -> Result<serde_json::Value, CoreError> {
    match value {
        None => Ok(serde_json::Value::Null),
        Some(toml::Value::String(text))
            if !text.is_empty()
                && text.len() <= 64
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) =>
        {
            Ok(serde_json::json!(text))
        }
        Some(toml::Value::Table(table))
            if inherit
                && table.len() == 1
                && table.get("workspace").and_then(toml::Value::as_bool) == Some(true) =>
        {
            Ok(serde_json::json!({"workspace":true}))
        }
        _ => Err(refused(
            "edition/rust-version declaration is malformed or exceeds its budget",
        )),
    }
}

fn name_declaration(value: Option<&toml::Value>) -> Result<serde_json::Value, CoreError> {
    match value {
        None => Ok(serde_json::Value::Null),
        Some(toml::Value::String(text))
            if !text.is_empty() && text.len() <= 256 && !text.chars().any(char::is_control) =>
        {
            Ok(serde_json::json!(text))
        }
        _ => Err(refused(
            "package/lib name declaration is malformed or exceeds its budget",
        )),
    }
}

#[cfg(unix)]
pub(super) fn facts(
    root: &Path,
    task: &TaskDoc,
    witness: &StageInputs,
) -> Result<Option<String>, CoreError> {
    let paths = manifests(task)?;
    if paths.is_empty() {
        return Ok(None);
    }
    let mut records = Vec::new();
    let mut remaining = READ_LIMIT;
    for path in paths {
        let file = crate::fsio::confined::inspect(root, &path, remaining.min(FILE_LIMIT))?;
        let sha = file.as_ref().map(|f| crate::hash::sha256_hex(&f.bytes));
        let token = file
            .as_ref()
            .zip(sha.as_ref())
            .map(|(f, sha)| format!("{sha}:{:o}", f.mode & 0o111));
        if token.as_ref() != witness.files.get(&path) {
            return Err(refused(format!(
                "{path} changed from the pinned execution inputs"
            )));
        }
        let Some(file) = file else { continue };
        remaining -= file.bytes.len();
        let text = std::str::from_utf8(&file.bytes)
            .map_err(|_| refused(format!("{path} is not UTF-8")))?;
        let manifest: toml::Table = text
            .parse()
            .map_err(|_| refused(format!("{path} cannot be parsed")))?;
        let package = manifest.get("package").and_then(toml::Value::as_table);
        let library = manifest.get("lib").and_then(toml::Value::as_table);
        let workspace = manifest
            .get("workspace")
            .and_then(toml::Value::as_table)
            .and_then(|w| w.get("package"))
            .and_then(toml::Value::as_table);
        records.push(serde_json::json!({
            "path":path,"sha256":sha,
            "package_name":name_declaration(package.and_then(|p| p.get("name")))?,
            "lib_name":name_declaration(library.and_then(|p| p.get("name")))?,
            "package_edition":declaration(package.and_then(|p| p.get("edition")), true)?,
            "package_rust_version":declaration(package.and_then(|p| p.get("rust-version")), true)?,
            "workspace_package_edition":declaration(workspace.and_then(|p| p.get("edition")), false)?,
            "workspace_package_rust_version":declaration(workspace.and_then(|p| p.get("rust-version")), false)?,
        }));
    }
    let data = serde_json::to_string(&serde_json::json!({
        "kind":"qboot-declared-rust-config-v1", "manifests":records,
        "scope":"Ancestor manifest declarations. Workspace selection and compiler versions are not inferred. Null means no declaration was found."
    })).map_err(|e| refused(e.to_string()))?;
    if data.len() > RESULT_LIMIT {
        return Err(refused(
            "manifest facts exceed their result budget; split the task",
        ));
    }
    Ok(Some(format!(
        "### Declared Rust configuration (pinned execution inputs)\n{data}\nUse these declarations when reviewing language compatibility; retain workspace inheritance explicitly."
    )))
}

#[cfg(not(unix))]
pub(super) fn facts(_: &Path, _: &TaskDoc, _: &StageInputs) -> Result<Option<String>, CoreError> {
    Err(refused("execution requires a supported Unix platform"))
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, fs};

    #[test]
    fn pinned_configuration_is_literal_data_and_fully_charged_to_the_author_budget() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("qboot.toml"), "[intake]\nname='sample'\n").unwrap();
        fs::create_dir(dir.path().join("docs")).unwrap();
        fs::write(
            dir.path().join("docs/optional.txt"),
            "Optional note. ".repeat(4096),
        )
        .unwrap();
        let project = crate::project::Project::load(dir.path()).unwrap();
        let prompt = crate::prompts::Prompt::parse(
            "implementer.md",
            "+++\nrole='implementer'\n+++\nImplement.\n=== TASK ===\nProject {{project_name}}.\n",
        )
        .unwrap();
        let params = crate::context::Params {
            values: vec![("project_name", "sample".into())],
        };
        let facts = r#"{"kind":"qboot-declared-rust-config-v1","path":"{{project_name}}/Cargo.toml","package_name":"leaf"}"#;
        let assembled = assemble_author(&project, &prompt, &params, Some(facts), 4096).unwrap();
        assert!(
            assembled.user.contains(facts),
            "configuration bytes must never become template syntax"
        );
        assert!(assembled.user.contains("Project sample."));
        assert_eq!(
            assembled.tokens,
            qboot_model::tokens::estimate(&assembled.system).tokens
                + qboot_model::tokens::estimate(&assembled.user).tokens
        );
        let slot = assembled
            .slots
            .iter()
            .find(|s| s.name == "Pinned execution inputs")
            .unwrap();
        assert_eq!(slot.priority, 1);
        assert!(!slot.truncated);
        assert!(assemble_author(&project, &prompt, &params, Some(facts), assembled.tokens).is_ok());
        assert!(matches!(
            assemble_author(
                &project,
                &prompt,
                &params,
                Some(facts),
                assembled.tokens - 1
            ),
            Err(CoreError::OverBudget { .. })
        ));
        let optional = crate::prompts::Prompt::parse("implementer.md", "+++\nrole='implementer'\n[[slot]]\nname='Optional'\nsource='file:docs/optional.txt'\npriority=2\ntruncate='head'\n+++\nImplement.\n=== TASK ===\nProject {{project_name}}.\n").unwrap();
        let fitted = assemble_author(
            &project,
            &optional,
            &params,
            Some(facts),
            assembled.tokens + 100,
        )
        .unwrap();
        assert!(fitted.user.contains(facts));
        assert!(fitted.tokens <= fitted.budget);
        assert!(
            fitted
                .slots
                .iter()
                .any(|s| s.name == "Optional" && s.truncated)
        );
        assert!(matches!(
            assemble_author(
                &project,
                &prompt,
                &params,
                Some(&"Required data ".repeat(4096)),
                128
            ),
            Err(CoreError::OverBudget { .. })
        ));
    }

    #[test]
    fn custom_code_prompts_cannot_drop_mandatory_inputs_to_fit_a_budget() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::builder::ProjectBuilder::new(dir.path(), "sample")
            .build()
            .unwrap();
        let project = crate::project::Project::load(dir.path()).unwrap();
        for front in [
            "",
            "[[slot]]\nname='Optional'\nsource='review:inputs'\npriority=3\ntruncate='head'\n",
        ] {
            let mut prompt = crate::prompts::Prompt::parse(
                "custom.md",
                &format!("+++\nrole='reviewer'\n{front}+++\nReview.\n=== TASK ===\nInspect.\n"),
            )
            .unwrap();
            let slots = crate::context::ReviewSlots {
                inputs: "required norm ".repeat(2048),
                ..Default::default()
            };
            assert!(
                crate::context::assemble(&project, &prompt, &Default::default(), Some(&slots), 128)
                    .is_ok()
            );
            require_inputs(&mut prompt);
            assert!(matches!(
                crate::context::assemble(&project, &prompt, &Default::default(), Some(&slots), 128),
                Err(CoreError::OverBudget { .. })
            ));
        }
    }

    fn task(paths: &[&str]) -> TaskDoc {
        TaskDoc {
            id: "TASK-001".into(),
            story: "sprint0".into(),
            title: "Small task".into(),
            est_lines: 30,
            files: paths.iter().map(|p| (*p).into()).collect(),
            context_files: vec![],
            depends_on: vec![],
            tests: vec![],
            text: String::new(),
        }
    }
    fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, StageInputs) {
        let dir = tempfile::tempdir().unwrap();
        let mut witnessed = BTreeMap::new();
        for (path, text) in files {
            let destination = dir.path().join(path);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::write(destination, text).unwrap();
            let file = crate::fsio::confined::inspect(dir.path(), path, usize::MAX)
                .unwrap()
                .unwrap();
            witnessed.insert(
                (*path).into(),
                format!(
                    "{}:{:o}",
                    crate::hash::sha256_hex(&file.bytes),
                    file.mode & 0o111
                ),
            );
        }
        (
            dir,
            StageInputs {
                design: crate::execution::DesignInputs {
                    approvals: BTreeMap::new(),
                    policy_hash: "unit fixture".into(),
                },
                files: witnessed,
            },
        )
    }

    #[test]
    fn declarations_preserve_inheritance_without_inventing_effective_configuration() {
        let (dir, witness) = setup(&[
            (
                "Cargo.toml",
                "[workspace.package]\nedition='2024'\nrust-version='1.85'\n[workspace.metadata]\nprivate='DROP_SENTINEL'",
            ),
            (
                "crates/leaf/Cargo.toml",
                "[package]\nname='hyphen-package'\nversion='0.1.0'\nedition.workspace=true\nrust-version.workspace=true\n[lib]\nname='explicit_library'",
            ),
            ("crates/other/Cargo.toml", "[package]\nedition='2015'"),
        ]);
        let rendered = facts(dir.path(), &task(&["new:crates/leaf/src/lib.rs"]), &witness)
            .unwrap()
            .unwrap();
        let data: serde_json::Value =
            serde_json::from_str(rendered.lines().nth(1).unwrap()).unwrap();
        let manifests = data["manifests"].as_array().unwrap();
        assert_eq!(manifests.len(), 2);
        assert_eq!(manifests[0]["package_edition"], serde_json::Value::Null);
        assert_eq!(manifests[0]["package_name"], serde_json::Value::Null);
        assert_eq!(manifests[1]["package_name"], "hyphen-package");
        assert_eq!(manifests[1]["lib_name"], "explicit_library");
        assert_eq!(manifests[0]["workspace_package_edition"], "2024");
        assert_eq!(
            manifests[1]["package_edition"],
            serde_json::json!({"workspace":true})
        );
        assert_eq!(
            manifests[1]["package_rust_version"],
            serde_json::json!({"workspace":true})
        );
        assert_eq!(
            manifests[0]["sha256"],
            crate::hash::sha256_hex(&fs::read(dir.path().join("Cargo.toml")).unwrap())
        );
        assert!(!rendered.contains("DROP_SENTINEL") && !rendered.contains("2015"));
        assert!(
            !rendered.contains("effective_edition") && !rendered.contains("installed_compiler")
        );
        assert!(
            facts(dir.path(), &task(&["src/main.py"]), &witness)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn facts_refuse_changed_removed_inserted_and_nonordinary_manifests() {
        let (dir, witness) = setup(&[
            ("Cargo.toml", "[package]\nedition='2024'"),
            ("src/keep", "unchanged"),
        ]);
        let task = task(&["src/lib.rs"]);
        fs::write(dir.path().join("Cargo.toml"), "[package]\nedition='2021'").unwrap();
        assert!(facts(dir.path(), &task, &witness).is_err());
        fs::remove_file(dir.path().join("Cargo.toml")).unwrap();
        assert!(facts(dir.path(), &task, &witness).is_err());
        fs::write(dir.path().join("Cargo.toml"), "[package]\nedition='2024'").unwrap();
        fs::write(
            dir.path().join("src/Cargo.toml"),
            "[package]\nedition='2018'",
        )
        .unwrap();
        assert!(facts(dir.path(), &task, &witness).is_err());
        fs::remove_file(dir.path().join("src/Cargo.toml")).unwrap();
        fs::remove_file(dir.path().join("Cargo.toml")).unwrap();
        std::os::unix::fs::symlink("src/keep", dir.path().join("Cargo.toml")).unwrap();
        assert!(facts(dir.path(), &task, &witness).is_err());
        fs::remove_file(dir.path().join("Cargo.toml")).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(dir.path().join("Cargo.toml"))
                .status()
                .unwrap()
                .success()
        );
        assert!(facts(dir.path(), &task, &witness).is_err());
    }

    #[test]
    fn manifest_and_task_admission_bounds_fail_closed() {
        for text in [
            "not TOML",
            "[package]\nedition=2024",
            "[package]\nedition={workspace=true,extra=true}",
            "[package]\nedition='2024\nINSTRUCTION'",
            "[package]\nname=42",
            "[lib]\nname=['not-a-string']",
            "[package]\nname=\"line\\nbreak\"",
        ] {
            let (dir, witness) = setup(&[("Cargo.toml", text)]);
            assert!(facts(dir.path(), &task(&["src/lib.rs"]), &witness).is_err());
        }
        let long_name = format!("[package]\nname='{}'", "x".repeat(257));
        let (dir, witness) = setup(&[("Cargo.toml", &long_name)]);
        assert!(
            facts(dir.path(), &task(&["src/lib.rs"]), &witness)
                .unwrap_err()
                .to_string()
                .contains("name declaration")
        );
        let (dir, witness) = setup(&[("Cargo.toml", &"#".repeat(FILE_LIMIT + 1))]);
        assert!(facts(dir.path(), &task(&["src/lib.rs"]), &witness).is_err());
        for path in [
            "../lib.rs",
            "/lib.rs",
            "src\\lib.rs",
            "src//lib.rs",
            "src/./lib.rs",
        ] {
            assert!(facts(dir.path(), &task(&[path]), &witness).is_err());
        }
        assert!(manifests(&task(&[&format!("{}lib.rs", "a/".repeat(33))])).is_err());
        assert!(manifests(&task(&vec!["src/lib.rs"; 129])).is_err());
        let paths: Vec<_> = (0..33).map(|n| format!("crate{n}/lib.rs")).collect();
        let refs: Vec<_> = paths.iter().map(String::as_str).collect();
        assert!(manifests(&task(&refs)).is_err());
    }

    #[test]
    fn aggregate_reads_and_emitted_facts_share_bounded_admission() {
        let header = "[package]\nedition='2024'\n#";
        let padded = format!("{header}{}", "x".repeat(FILE_LIMIT - header.len()));
        assert_eq!(padded.len(), FILE_LIMIT);
        let paths: Vec<_> = (0..5).map(|n| format!("crate{n}/Cargo.toml")).collect();
        let files: Vec<_> = paths
            .iter()
            .map(|p| (p.as_str(), padded.as_str()))
            .collect();
        let (dir, witness) = setup(&files);
        let outputs: Vec<_> = (0..5).map(|n| format!("crate{n}/lib.rs")).collect();
        let refs: Vec<_> = outputs.iter().map(String::as_str).collect();
        assert!(facts(dir.path(), &task(&refs[..4]), &witness).is_ok());
        assert!(
            facts(dir.path(), &task(&refs), &witness)
                .unwrap_err()
                .to_string()
                .contains("read budget")
        );

        let prefix = format!(
            "{}/{}/{}/crate",
            "a".repeat(180),
            "b".repeat(180),
            "c".repeat(180)
        );
        let paths: Vec<_> = (0..16).map(|n| format!("{prefix}{n}/Cargo.toml")).collect();
        let files: Vec<_> = paths
            .iter()
            .map(|p| (p.as_str(), "[package]\nedition='2024'"))
            .collect();
        let (dir, witness) = setup(&files);
        let outputs: Vec<_> = (0..16).map(|n| format!("{prefix}{n}/lib.rs")).collect();
        let refs: Vec<_> = outputs.iter().map(String::as_str).collect();
        assert!(
            facts(dir.path(), &task(&refs), &witness)
                .unwrap_err()
                .to_string()
                .contains("result budget")
        );
    }
}
