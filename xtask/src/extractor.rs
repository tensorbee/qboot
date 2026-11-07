//! Prepare a source-bound worker before compiling the desktop application.
#[path = "../../tools/extractor_bundle.rs"]
mod bundle;
use anyhow::{Context, Result, bail};
use std::{fs, path::Path, process::Command};
pub fn prepare(root: &Path, release: bool, target: Option<&str>) -> Result<()> {
    let host = Command::new("rustc").arg("-vV").output()?;
    if !host.status.success() {
        bail!("cannot determine worker target");
    }
    let host = String::from_utf8(host.stdout)?;
    let host = host
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .context("rustc host is missing")?;
    let target = target.unwrap_or(host);
    let profile = if release { "release" } else { "debug" };
    let directory = bundle::destination(root, target, profile)?;
    // Reuse only an exact source/target/profile/digest match.
    if bundle::validate(root, target, profile).is_ok() {
        return Ok(());
    }
    let before = bundle::source_fingerprint(root)?;
    let mut command = Command::new(env!("CARGO"));
    command.current_dir(root).args([
        "build",
        "--locked",
        "-p",
        "qboot-extract-worker",
        "--bin",
        "qboot-extract-worker",
        "--message-format=json-render-diagnostics",
    ]);
    if release {
        command.arg("--release");
    }
    if target != host {
        command.args(["--target", target]);
    }
    let output = command.output()?;
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        bail!("worker preparation failed ({})", output.status);
    }
    let executable = String::from_utf8(output.stdout)?
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|value| {
            (value["reason"] == "compiler-artifact"
                && value["target"]["name"] == "qboot-extract-worker")
                .then(|| value["executable"].as_str().map(String::from))
                .flatten()
        })
        .context("worker executable artifact is missing")?;
    let bytes = bundle::read_bounded(Path::new(&executable), bundle::MAX_BYTES)?;
    let source = bundle::source_fingerprint(root)?;
    if before != source {
        bail!("worker sources changed during preparation");
    }
    let manifest = bundle::Manifest {
        version: 1,
        target: target.into(),
        profile: profile.into(),
        source_sha256: source,
        executable_sha256: bundle::digest(&bytes),
        bytes: bytes.len(),
    };
    fs::create_dir_all(&directory)?;
    fs::write(directory.join("worker.pending"), &bytes)?;
    fs::rename(directory.join("worker.pending"), directory.join("worker"))?;
    fs::write(
        directory.join("manifest.pending"),
        serde_json::to_vec(&manifest)?,
    )?;
    fs::rename(
        directory.join("manifest.pending"),
        directory.join("manifest.json"),
    )?;
    bundle::validate(root, target, profile)?;
    eprintln!(
        "Prepared {profile} extractor for {target}: {} bytes, {}",
        bytes.len(),
        manifest.executable_sha256
    );
    Ok(())
}
