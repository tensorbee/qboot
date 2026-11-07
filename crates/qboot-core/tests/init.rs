//! Init and G12 on real temp projects (spec/12 M4 acceptance).

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use qboot_core::gates;
use qboot_core::init::{InitOptions, init};
use qboot_core::intake::{IntakeAnswers, IntakeDefaults, resolve};
use qboot_core::project::Project;
use qboot_core::runner::workspace::WORK_DIR;
use tokio_util::sync::CancellationToken;

fn have(tool: &str) -> bool {
    Command::new(tool)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn answers() -> IntakeAnswers {
    IntakeAnswers {
        purpose: Some("Track which pilot users finished onboarding.".into()),
        users: vec!["Coordinator: invites pilot users".into()],
        project_type: Some("cli".into()),
        ..IntakeAnswers::default()
    }
}

/// Files under `root`, excluding `.git` and qboot's scratch area.
fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).expect("ls").flatten() {
            let p = e.path();
            let rel = p.strip_prefix(root).expect("rel").display().to_string();
            if rel == ".git" || rel.starts_with(".qboot/review") {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((rel, fs::read(&p).expect("read")));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn init_writes_a_loadable_project_and_refuses_twice() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("pilot-app");
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("pilot-app")).expect("valid");
    let report = init(&root, &intake, &InitOptions::default()).expect("init");
    for f in [
        "qboot.toml",
        "CONVENTIONS.md",
        "lessons.md",
        "scripts/check.sh",
        ".gitignore",
        "docs/intake.md",
        "docs/diagrams/conventions.md",
        "docs/assumptions.toml",
        ".qboot/state.toml",
        ".qboot/prompts/interviewer.md",
        ".qboot/schemas/question_batch.schema.json",
        "Cargo.toml",
        "crates/pilot-app-core/src/lib.rs",
        "crates/pilot-app/src/main.rs",
    ] {
        assert!(
            root.join(f).is_file(),
            "{f} missing; wrote {:?}",
            report.written
        );
    }
    // Through the M3 store layer: the project loads with no problems.
    let project = Project::load(&root).expect("load");
    assert!(project.problems.is_empty(), "{:?}", project.problems);
    assert_eq!(project.name, "pilot-app");
    let ids: Vec<&str> = project
        .assumptions
        .items
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(ids.first(), Some(&"A-INTAKE-I6"));
    assert_eq!(ids.len(), 11);
    let check = fs::read_to_string(root.join("scripts/check.sh")).expect("check.sh");
    assert!(check.contains("step build 'cargo build --all-targets'"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(root.join("scripts/check.sh"))
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "check.sh is executable");
    }
    let config = fs::read_to_string(root.join("qboot.toml")).expect("qboot.toml");
    assert!(
        config.contains("[checks]") && config.contains("batch_size = 6"),
        "{config}"
    );
    // A second init is refused.
    let again = init(&root, &intake, &InitOptions::default()).expect_err("already a project");
    assert_eq!(again.code(), "store.already_initialised");
}

#[test]
fn init_keeps_existing_files_and_appends_to_gitignore() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("existing");
    fs::create_dir_all(&root).expect("mkdir");
    fs::write(root.join("CONVENTIONS.md"), "mine\n").expect("write");
    fs::write(root.join(".gitignore"), "target/\n.qboot/lock\n").expect("write");
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("existing")).expect("valid");
    let report = init(&root, &intake, &InitOptions::default()).expect("init");
    assert!(report.kept.contains(&"CONVENTIONS.md".to_string()));
    assert_eq!(
        fs::read_to_string(root.join("CONVENTIONS.md")).expect("read"),
        "mine\n"
    );
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).expect("read"),
        "target/\n.qboot/lock\n.qboot/log/\n.qboot/review/work/\n"
    );
}

/// spec/12 M4: the Rust skeleton passes G12, and a failing build never touches
/// the project tree. Needs cargo and git; skipped without them.
#[test]
fn rust_skeleton_passes_g12_and_a_broken_build_stays_in_the_workspace() {
    if !have("cargo") || !have("git") {
        eprintln!("cargo or git missing; skipping");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("pilot-app");
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("pilot-app")).expect("valid");
    let report = init(
        &root,
        &intake,
        &InitOptions {
            git_init: true,
            capabilities: None,
        },
    )
    .expect("init");
    assert!(report.git.initialised);
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .expect("git")
    };
    if !report.git.committed {
        // No git identity on this machine: commit with a throwaway one.
        let out = git(&[
            "-c",
            "user.name=qboot",
            "-c",
            "user.email=qboot@example.invalid",
            "commit",
            "-qm",
            "qboot init",
        ]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let mut lines = Vec::new();
    let (g12, result) = gates::g12(
        &root,
        Duration::from_secs(600),
        &CancellationToken::new(),
        &mut |_, l| {
            lines.push(l.to_string());
        },
    );
    let result = result.expect("ran");
    assert!(g12.passed, "{g12:?}\n{}\n{}", result.stdout, result.stderr);
    for step in ["== build ==", "== test ==", "== lint ==", "== fmt =="] {
        assert!(lines.iter().any(|l| l == step), "{step} not streamed");
    }

    // Break the build in a commit; G12 fails in its workspace only.
    fs::write(
        root.join("crates/pilot-app-core/src/lib.rs"),
        "pub fn broken( {\n",
    )
    .expect("break");
    git(&["add", "-A"]);
    let out = git(&[
        "-c",
        "user.name=qboot",
        "-c",
        "user.email=qboot@example.invalid",
        "commit",
        "-qm",
        "break",
    ]);
    assert!(out.status.success());
    let before = snapshot(&root);
    let (failed, _) = gates::g12(
        &root,
        Duration::from_secs(600),
        &CancellationToken::new(),
        &mut |_, _| {},
    );
    assert!(!failed.passed);
    assert!(
        failed.items[0].message.starts_with("`build` failed"),
        "{failed:?}"
    );
    assert_eq!(snapshot(&root), before, "the project tree is untouched");
    assert!(
        !root.join("target").exists(),
        "no build output in the project"
    );
    assert!(
        fs::read_dir(root.join(WORK_DIR))
            .map(|mut d| d.next().is_none())
            .unwrap_or(true),
        "workspace removed"
    );
}

#[test]
fn existing_document_collisions_are_preserved_before_any_initialization_write() {
    let dir = tempfile::tempdir().expect("project");
    fs::create_dir(dir.path().join("docs")).expect("docs");
    let path = dir.path().join("docs/requirements.md");
    fs::write(&path, "Original uploaded requirements.\n").expect("original");
    let before = snapshot(dir.path());
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("collision")).expect("intake");
    let result = init(dir.path(), &intake, &InitOptions::default());
    assert_eq!(
        fs::read_to_string(&path).expect("retained"),
        "Original uploaded requirements.\n",
        "initialization cannot overwrite an existing source"
    );
    assert!(
        result.is_err(),
        "reserved-document collisions must be reported"
    );
    assert_eq!(
        snapshot(dir.path()),
        before,
        "preflight failure writes nothing"
    );
}

#[cfg(unix)]
#[test]
fn initialization_rejects_linked_document_parents_without_outside_writes() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().expect("project");
    let outside = tempfile::tempdir().expect("outside");
    fs::write(outside.path().join("requirements.md"), "outside sentinel\n").expect("sentinel");
    let before = snapshot(outside.path());
    symlink(outside.path(), dir.path().join("docs")).expect("link");
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("linked")).expect("intake");
    let result = init(dir.path(), &intake, &InitOptions::default());
    assert_eq!(
        snapshot(outside.path()),
        before,
        "no document path can redirect initialization"
    );
    assert!(result.is_err());
    assert!(!dir.path().join("qboot.toml").exists());
    assert!(!dir.path().join("CONVENTIONS.md").exists());
}

#[test]
fn init_receipt_proves_created_bytes_without_adopting_kept_or_appended_files() {
    use qboot_core::hash::sha256_hex;
    let dir = tempfile::tempdir().expect("project");
    fs::write(dir.path().join("CONVENTIONS.md"), "My conventions.\n").expect("kept");
    let ignore = b"target/\n";
    fs::write(dir.path().join(".gitignore"), ignore).expect("ignore");
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("receipt")).expect("intake");
    let report = init(dir.path(), &intake, &InitOptions::default()).expect("init");
    let receipt: serde_json::Value = serde_json::from_slice(
        &fs::read(dir.path().join(".qboot/knowledge/init.json")).expect("durable init receipt"),
    )
    .expect("json");
    let body = &receipt["body"];
    assert_eq!(
        body["created"]["qboot.toml"],
        sha256_hex(&fs::read(dir.path().join("qboot.toml")).expect("config"))
    );
    assert!(body["created"]["CONVENTIONS.md"].is_null());
    assert!(
        body["created"][".gitignore"].is_null(),
        "appending user content does not confer whole-file ownership"
    );
    assert_eq!(body["appended"][".gitignore"]["before"], sha256_hex(ignore));
    assert_eq!(
        body["appended"][".gitignore"]["after"],
        sha256_hex(&fs::read(dir.path().join(".gitignore")).expect("merged"))
    );
    assert!(report.kept.contains(&"CONVENTIONS.md".into()));
    assert!(
        report
            .written
            .contains(&".qboot/knowledge/init.json".into())
    );
}

#[test]
fn receipts_keep_authored_hashes_after_edits_and_reject_tampering_or_missing_evidence() {
    use qboot_core::{hash::sha256_hex, init::receipt};
    let dir = tempfile::tempdir().expect("project");
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("evidence")).expect("intake");
    assert!(receipt::load(dir.path()).expect("missing").is_none());
    init(dir.path(), &intake, &InitOptions::default()).expect("init");
    let stored = receipt::load(dir.path()).expect("load").expect("receipt");
    let original =
        stored.created_hashes().expect("validated receipt")["docs/requirements.md"].clone();
    fs::write(dir.path().join("docs/requirements.md"), "new source").expect("edit");
    assert_eq!(
        receipt::load(dir.path())
            .expect("load")
            .expect("receipt")
            .created_hashes()
            .expect("validated receipt")["docs/requirements.md"],
        original
    );
    assert_ne!(original, sha256_hex(b"new source"));
    assert!(stored.body.executable.contains("scripts/check.sh"));
    let path = dir.path().join(receipt::PATH);
    let raw = fs::read(&path).expect("receipt bytes");
    let mut tampered: serde_json::Value = serde_json::from_slice(&raw).expect("json");
    tampered["body"]["created"]["docs/requirements.md"] = sha256_hex(b"new source").into();
    fs::write(&path, serde_json::to_vec_pretty(&tampered).expect("json")).expect("tamper");
    assert!(
        receipt::load(dir.path()).is_err(),
        "changed bytes cannot become an authored write"
    );
    for bad in ["../escape", "docs/requirements.toml#VIS", "/absolute"] {
        let mut tampered = stored.clone();
        tampered.body.created.insert(bad.into(), sha256_hex(b"x"));
        tampered.id = sha256_hex(&serde_json::to_vec(&tampered.body).expect("hash"));
        assert!(
            tampered.validate().is_err(),
            "even a rehashed record cannot grant invalid physical paths: {bad}"
        );
    }
    fs::write(&path, &raw).expect("restore");
    fs::File::create(&path)
        .expect("sparse")
        .set_len(receipt::LIMIT as u64 + 1)
        .expect("oversize");
    assert!(receipt::load(dir.path()).is_err());
    fs::remove_file(&path).expect("remove");
    assert!(
        receipt::load(dir.path()).expect("absent").is_none(),
        "never infer missing receipts from matching generated headers"
    );
}

#[cfg(unix)]
#[test]
fn linked_gitignore_and_oversized_capabilities_fail_before_project_writes() {
    use std::os::unix::fs::symlink;
    let intake = resolve(&answers(), &IntakeDefaults::for_folder("guards")).expect("intake");
    let outside = tempfile::tempdir().expect("outside");
    let target = outside.path().join("ignore");
    fs::write(&target, "outside").expect("sentinel");
    for hard in [false, true] {
        let dir = tempfile::tempdir().expect("project");
        if hard {
            fs::hard_link(&target, dir.path().join(".gitignore")).expect("hardlink");
        } else {
            symlink(&target, dir.path().join(".gitignore")).expect("link");
        }
        assert!(init(dir.path(), &intake, &InitOptions::default()).is_err());
        assert!(!dir.path().join("qboot.toml").exists());
        assert!(!dir.path().join("CONVENTIONS.md").exists());
        assert_eq!(fs::read_to_string(&target).expect("outside"), "outside");
    }
    let dir = tempfile::tempdir().expect("project");
    let caps = outside.path().join("caps");
    fs::File::create(&caps)
        .expect("caps")
        .set_len(1024 * 1024 + 1)
        .expect("large");
    assert!(
        init(
            dir.path(),
            &intake,
            &InitOptions {
                git_init: false,
                capabilities: Some(caps)
            }
        )
        .is_err()
    );
    assert!(
        snapshot(dir.path()).is_empty(),
        "capabilities are admitted before mutations"
    );
}
