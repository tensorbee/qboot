use std::path::Path;
use std::process::Command;
use std::time::Instant;

use anyhow::{Result, bail};

struct Step {
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
}

const fn cargo(name: &'static str, args: &'static [&'static str]) -> Step {
    Step {
        name,
        program: "cargo",
        args,
    }
}

const fn pnpm(name: &'static str, args: &'static [&'static str]) -> Step {
    Step {
        name,
        program: "pnpm",
        args,
    }
}

/// spec/13 §5. Step 10 (prompts) joins in M5; step 11 (app bundle smoke test)
/// runs on CI machines only.
const STEPS: &[Step] = &[
    cargo("fmt", &["fmt", "--all", "--check"]),
    cargo(
        "clippy",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    ),
    cargo("test", &["test", "--workspace"]),
    cargo(
        "insta",
        &[
            "insta",
            "test",
            "--workspace",
            "--check",
            "--unreferenced=reject",
        ],
    ),
    cargo(
        "bindings",
        &["test", "-q", "-p", "qboot-app", "--test", "bindings"],
    ),
    pnpm("lint", &["-C", "app", "lint"]),
    pnpm("format", &["-C", "app", "format:check"]),
    pnpm("typecheck", &["-C", "app", "typecheck"]),
    pnpm("vitest", &["-C", "app", "test"]),
    pnpm("e2e", &["-C", "app", "e2e"]),
    cargo("schemas", &["xtask", "schemas", "--check"]),
];

pub fn run(root: &Path) -> Result<()> {
    let started = Instant::now();
    super::extractor::prepare(root, false, None)?;
    for step in STEPS {
        eprintln!("== {} ==", step.name);
        let program = if step.program == "cargo" {
            env!("CARGO")
        } else {
            step.program
        };
        let status = Command::new(program)
            .args(step.args)
            .current_dir(root)
            // Snapshot mismatches must fail, never write new snapshots.
            .env("INSTA_UPDATE", "no")
            .env("CI", "1")
            .status()?;
        if !status.success() {
            bail!("ci step `{}` failed ({status})", step.name);
        }
    }
    eprintln!("== ci passed in {:.1}s ==", started.elapsed().as_secs_f32());
    Ok(())
}

/// Write (or with `check`, verify) `app/src/ipc/{bindings,fixtures}.gen.ts`.
pub fn bindings(root: &Path, check: bool) -> Result<()> {
    super::extractor::prepare(root, false, None)?;
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args(["test", "-q", "-p", "qboot-app", "--test", "bindings"])
        .current_dir(root);
    if !check {
        cmd.env("QBOOT_BINDINGS", "write");
    }
    let status = cmd.status()?;
    if !status.success() {
        bail!(
            "bindings {}",
            if check { "are out of date" } else { "failed" }
        );
    }
    Ok(())
}
