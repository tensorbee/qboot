//! Run Doctor against a real server from the terminal (development aid).
//!
//! `cargo run -p qboot-core --example doctor -- [base_url] [model] [context] [caps_dir]`
//!
//! Defaults: `http://127.0.0.1:11434/v1`, `qwen3.8:27b`, 32768, the temp directory.
//! Writes only the capabilities file into `caps_dir`.

#![allow(clippy::print_stdout)]

use std::sync::Arc;

use qboot_core::doctor;
use qboot_model::probe::CheckStatus;
use qboot_model::{ModelConfig, RetryPolicy, SchemaStore};
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let defaults = ModelConfig::default();
    let cfg = ModelConfig {
        base_url: args.next().unwrap_or(defaults.base_url.clone()),
        name: args.next().unwrap_or_else(|| "qwen3.8:27b".into()),
        context_tokens: args.next().map_or(Ok(32_768), |c| c.parse())?,
        ..defaults
    };
    let dir = args
        .next()
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let path = doctor::caps_path(&dir, &cfg);
    let schemas = Arc::new(SchemaStore::builtin()?);
    let started = std::time::Instant::now();
    let report = doctor::run(
        &cfg,
        &path,
        schemas,
        RetryPolicy::default(),
        &|c| {
            let status = format!("{:?}", c.status).to_lowercase();
            println!(
                "{:>6.1}s  {status:<8} {:<18} {}",
                started.elapsed().as_secs_f32(),
                c.title,
                c.detail
            );
            if let Some(fix) = c.fix.as_deref()
                && c.status != CheckStatus::Running
            {
                println!("          fix: {fix}");
            }
        },
        CancellationToken::new(),
    )
    .await;
    println!(
        "\npassed: {}  server: {} {}  models: {}",
        report.passed,
        report.server,
        report.server_version.unwrap_or_default(),
        report.models.join(", ")
    );
    if let Some(p) = report.capabilities_path {
        println!("capabilities: {p}\n{}", std::fs::read_to_string(&p)?);
    }
    Ok(())
}
