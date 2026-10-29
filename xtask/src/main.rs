//! `cargo xtask <task>`: development tasks (spec/01 §1, spec/13 §5).

mod brand;
mod ci;
mod schemas;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask", about = "qboot development tasks")]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// The full CI pipeline: Rust fmt/clippy/tests/snapshots, bindings check,
    /// front-end lint/format/typecheck/unit/visual tests.
    Ci,
    /// Regenerate the app's logo SVGs and icon set from assets/brand/.
    Brand,
    /// Copy schemas from spec/05-schemas into assets/schemas and validate fixtures.
    Schemas {
        /// Fail if assets/schemas differs from the spec instead of copying.
        #[arg(long)]
        check: bool,
    },
    /// Regenerate TypeScript bindings and UI fixtures from Rust types.
    Bindings {
        /// Fail if the generated files are out of date instead of writing them.
        #[arg(long)]
        check: bool,
    },
}

fn main() -> Result<()> {
    let root = workspace_root();
    match Cli::parse().task {
        Task::Ci => ci::run(&root),
        Task::Brand => brand::run(&root),
        Task::Bindings { check } => ci::bindings(&root, check),
        Task::Schemas { check } => schemas::run(&root, check),
    }
}

fn workspace_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is xtask/; its parent is the workspace root.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().map(PathBuf::from).unwrap_or(manifest)
}
