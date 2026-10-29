//! `cargo xtask schemas [--check]` (spec/13 §5 step 9): copy the JSON schemas from
//! `spec/05-schemas/` into `assets/schemas/` (embedded by `qboot-model`) and the
//! prompt pack from `spec/08-prompts/` into `assets/prompts/` (copied into projects
//! at init), then run the test that compiles every schema.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

pub fn run(root: &Path, check: bool) -> Result<()> {
    let mut stale = sync(
        root,
        "spec/05-schemas",
        "assets/schemas",
        |n| n.ends_with(".schema.json"),
        check,
    )?;
    // The default prompt pack (spec/08 README): every role file, not the README.
    stale.extend(sync(
        root,
        "spec/08-prompts",
        "assets/prompts",
        |n| n.ends_with(".md") && n != "README.md",
        check,
    )?);
    if !stale.is_empty() {
        bail!(
            "assets are out of date with the spec: {}; run `cargo xtask schemas`",
            stale.join(", ")
        );
    }
    let status = Command::new(env!("CARGO"))
        .args(["test", "-q", "-p", "qboot-model", "--test", "schemas"])
        .current_dir(root)
        .status()?;
    if !status.success() {
        bail!("schema check failed");
    }
    Ok(())
}

/// Copy matching files from `from` to `to` (or, with `check`, list what differs).
fn sync(
    root: &Path,
    from: &str,
    to: &str,
    wanted: impl Fn(&str) -> bool,
    check: bool,
) -> Result<Vec<String>> {
    let src = root.join(from);
    let dst = root.join(to);
    fs::create_dir_all(&dst)?;
    let mut stale = Vec::new();
    let mut names = Vec::new();
    for entry in fs::read_dir(&src).with_context(|| format!("reading {from}"))? {
        let path = entry?.path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if !wanted(&name) {
            continue;
        }
        let content = fs::read(&path)?;
        let target = dst.join(&name);
        if fs::read(&target).ok().as_deref() != Some(content.as_slice()) {
            if check {
                stale.push(format!("{to}/{name}"));
            } else {
                fs::write(&target, &content)?;
            }
        }
        names.push(name);
    }
    for entry in fs::read_dir(&dst)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if wanted(&name) && !names.contains(&name) {
            if check {
                stale.push(format!("{to}/{name} (no longer in {from})"));
            } else {
                fs::remove_file(&path)?;
            }
        }
    }
    Ok(stale)
}
