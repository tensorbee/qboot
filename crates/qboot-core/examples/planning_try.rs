//! Development driver for the M10 real-model demo. Takes a typed command JSON
//! file, prints progress and the resulting snapshot; no user CLI is shipped.
#![allow(clippy::print_stdout)]
use qboot_core::engine::{Command, Engine, Event};
use qboot_model::{Capabilities, Client, SchemaStore, ServerProfile};
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().ok_or("project path")?);
    let input = args
        .next()
        .ok_or("command JSON file, or show / STORY-NNN")?;
    let engine = Engine::open(&root, false)?;
    if input == "show" {
        println!("{}", serde_json::to_string_pretty(&engine.snapshot())?);
        return Ok(());
    }
    if input.starts_with("STORY-") {
        println!("{}", serde_json::to_string_pretty(&engine.story(&input)?)?);
        return Ok(());
    }
    let loaded = qboot_core::config::load(&qboot_core::config::ConfigPaths {
        user: qboot_core::config::user_config_path().unwrap_or_default(),
        project: Some(root.join("qboot.toml")),
    });
    let client = Client::new(
        loaded.settings.model,
        Capabilities::for_profile(ServerProfile::Ollama),
        Arc::new(SchemaStore::builtin()?),
    )?
    .with_log_dir(root.join(".qboot/log/calls"));
    engine.set_model(Some(Arc::new(client)));
    let mut events = engine.subscribe();
    let pump = tokio::spawn(async move {
        while let Ok(event) = events.recv().await {
            match event {
                Event::Model {
                    activity: qboot_core::conduct::ModelActivity::Token { .. },
                } => {}
                other => println!(
                    "event {}",
                    serde_json::to_string(&other).unwrap_or_default()
                ),
            }
        }
    });
    let command: Command = serde_json::from_str(&std::fs::read_to_string(input)?)?;
    let result = engine.run(command).await;
    println!("outcome {}", serde_json::to_string(&result?)?);
    println!("snapshot {}", serde_json::to_string(&engine.snapshot())?);
    pump.abort();
    Ok(())
}
