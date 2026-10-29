//! `cargo run -p qboot-testkit --bin record-scenario -- --calls <dir> --out <dir>`:
//! turn `.qboot/log/calls` into a mock scenario (spec/13 §3).
//! Development tool only; not part of the product.

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use qboot_testkit::record::{RecordOptions, record};

#[derive(Parser)]
#[command(
    name = "record-scenario",
    about = "Turn model call logs into a qboot test scenario"
)]
struct Args {
    /// Directory of CallLog JSON files (`.qboot/log/calls`).
    #[arg(long)]
    calls: PathBuf,
    /// Directory to write `scenario.toml` and response files into.
    #[arg(long)]
    out: PathBuf,
    /// Only calls whose `started_at` is at or after this RFC 3339 timestamp.
    #[arg(long)]
    since: Option<String>,
    /// Only calls with this role. Repeat the flag to keep several roles.
    #[arg(long = "role")]
    roles: Vec<String>,
    /// Replace an existing `scenario.toml` in the output directory.
    #[arg(long)]
    overwrite: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let recorded = record(
        &args.calls,
        &args.out,
        &RecordOptions {
            since: args.since,
            roles: args.roles,
            overwrite: args.overwrite,
        },
    )?;
    println!(
        "recorded {} calls into {}",
        recorded.calls,
        args.out.join("scenario.toml").display()
    );
    Ok(())
}
