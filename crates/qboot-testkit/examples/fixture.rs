//! Write a fixture project for trying M3 by hand (development aid):
//! `cargo run -p qboot-testkit --example fixture -- <dir>`
//!
//! The demo project with vision and architecture both approved, so editing
//! `docs/vision.md` moves vision to review and makes architecture stale.

#![allow(clippy::print_stdout)]

use std::path::PathBuf;

use anyhow::{Context, Result};
use qboot_core::Layer;
use qboot_core::state::StateFile;
use qboot_testkit::demo;

const ARCHITECTURE: &str = "<!-- qboot:doc layer=architecture version=1 -->
# Architecture — doc-approvals

## Containers
- One web service behind the browser client [R-ARC-001, R-VIS-002].
- Postgres for metadata and the audit log [R-ARC-002, R-VIS-001].
";

fn main() -> Result<()> {
    let dir: PathBuf = std::env::args()
        .nth(1)
        .context("usage: fixture <dir>")?
        .into();
    let root = demo::write_demo(&dir)?;
    std::fs::write(root.join("docs/architecture.md"), ARCHITECTURE)?;
    let state_path = root.join(".qboot/state.toml");
    let mut state = StateFile::parse("state.toml", &std::fs::read_to_string(&state_path)?)?;
    let artifacts = qboot_core::hash::layer_artifacts(&root, Layer::Architecture);
    let (hash, per) = qboot_core::hash::approval_hash(&root, &artifacts)?;
    let r = state.get_mut(Layer::Architecture);
    r.state = qboot_core::LayerState::Approved;
    r.approved_at = Some("2026-10-26T15:02:00Z".into());
    r.approved_hash = Some(hash);
    r.artifacts = artifacts;
    r.artifact_hashes = per;
    state.refresh_phase();
    std::fs::write(&state_path, state.write())?;
    println!("wrote {}", root.display());
    Ok(())
}
