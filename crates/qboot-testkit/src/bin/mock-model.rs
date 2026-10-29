//! `cargo run -p qboot-testkit --bin mock-model -- --fixtures <scenario dir>`:
//! a fake OpenAI-compatible model server replaying a scenario (spec/13 §3).
//! Development tool only; not part of the product.

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use qboot_testkit::mock::{MockServer, Scenario};

#[derive(Parser)]
#[command(
    name = "mock-model",
    about = "Fake model server replaying a qboot test scenario"
)]
struct Args {
    /// Scenario directory containing scenario.toml and response files.
    #[arg(long)]
    fixtures: PathBuf,
    /// Address to listen on.
    #[arg(long, default_value = "127.0.0.1:8089")]
    bind: String,
    /// Model name reported by /v1/models.
    #[arg(long, default_value = "qwen")]
    model: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let scenario = Scenario::load(&args.fixtures)?;
    let calls = scenario.calls.len();
    let server = MockServer::start_on(&args.bind, scenario, &args.model).await?;
    eprintln!(
        "mock-model: {} scripted calls at {}",
        calls,
        server.base_url()
    );
    tokio::signal::ctrl_c().await?;
    let failures = server.failures();
    for f in &failures {
        eprintln!("mock-model: FAIL {f}");
    }
    eprintln!(
        "mock-model: {} requests, {} calls left, {} failures",
        server.requests().len(),
        server.remaining(),
        failures.len()
    );
    Ok(())
}
