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
