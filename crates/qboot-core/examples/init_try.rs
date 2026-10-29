//! Development aid: init a project for one language and run G12.
//! `cargo run -p qboot-core --example init_try -- <dir> <language>`
#![allow(clippy::print_stdout)]
use std::time::Duration;

use qboot_core::init::{InitOptions, init};
use qboot_core::intake::{IntakeAnswers, IntakeDefaults, resolve};
use tokio_util::sync::CancellationToken;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().ok_or("usage: init_try <dir> <language>")?);
    let language = args.next().unwrap_or_else(|| "rust".into());
    let folder = dir
        .file_name()
        .map_or_else(|| "pilot".into(), |n| n.to_string_lossy().to_string());
    let answers = IntakeAnswers {
        purpose: Some("Try the templates.".into()),
        users: vec!["Developer: runs the checks".into()],
        project_type: Some("library".into()),
        languages: vec![language],
        ..IntakeAnswers::default()
    };
    let intake =
        resolve(&answers, &IntakeDefaults::for_folder(&folder)).map_err(|e| format!("{e:?}"))?;
    let report = init(&dir, &intake, &InitOptions::default())?;
    println!(
        "wrote {} files ({} template)",
        report.written.len(),
        intake.template
    );
    let (g12, _) = qboot_core::gates::g12(
        &dir,
        Duration::from_secs(600),
        &CancellationToken::new(),
        &mut |_, l| {
            println!("  {l}");
        },
    );
    println!("G12 passed={} {}", g12.passed, g12.summary);
    for i in g12.items {
        println!("  - {}", i.message);
    }
    Ok(())
}
