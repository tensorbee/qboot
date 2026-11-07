//! Bounded development diagnostic. No scripted owner answers or model packet.
#![allow(clippy::print_stdout)]
use qboot_core::{
    Layer,
    engine::{Command, Engine, Event},
    init::{InitOptions, init},
    intake::{self, IntakeAnswers, IntakeDefaults},
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

fn save(path: &Path, value: &Value) -> Result<(), Box<dyn std::error::Error>> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    write_value(&mut file, value)
}
fn write_value(file: &mut std::fs::File, value: &Value) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    file.sync_all()?;
    Ok(())
}
fn prompt_hashes(
    root: &Path,
) -> Result<std::collections::BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let mut hashes = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(root.join(".qboot/prompts"))? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Err("unexpected prompt entry".into());
        }
        hashes.insert(
            entry.file_name().to_string_lossy().into_owned(),
            qboot_core::hash::sha256_hex(&std::fs::read(entry.path())?),
        );
    }
    Ok(hashes)
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or("seed or run")?;
    let root = std::path::PathBuf::from(args.next().ok_or("project path")?);
    let parent = root.parent().ok_or("project parent")?;
    if mode == "seed" {
        if root.exists() {
            return Err("use a fresh diagnostic project".into());
        }
        let fixture = std::fs::read(args.next().ok_or("generator-inputs.json path")?)?;
        let input: Value = serde_json::from_slice(&fixture)?;
        let case = input["cases"]
            .as_array()
            .and_then(|xs| xs.iter().find(|c| c["id"] == "GEN-001"))
            .ok_or("GEN-001 is missing")?;
        let records = case["premise_records"]
            .as_array()
            .ok_or("premise records")?;
        if records.len() != 2 {
            return Err("GEN-001 needs its exact two recorded premises".into());
        }
        let mut texts = Vec::new();
        for record in records {
            let text = record["text"].as_str().ok_or("premise text")?;
            if qboot_core::hash::sha256_hex(text.as_bytes())
                != record["utf8_sha256"].as_str().ok_or("premise hash")?
            {
                return Err("premise hash differs".into());
            }
            texts.push(text.to_string());
        }
        let mut model = ModelConfig {
            server: ServerProfile::Ollama,
            name: "qwen3.8:27b".into(),
            ..Default::default()
        };
        model
            .extra_body
            .insert("reasoning_effort".into(), json!("low"));
        let mut resolved = intake::resolve(
            &IntakeAnswers {
                name: Some("packet-gen001".into()),
                purpose: Some(texts[0].clone()),
                users: vec![texts[1].clone()],
                project_type: Some("web-app".into()),
                base_url: Some(model.base_url.clone()),
                model: Some(model.name.clone()),
                ..Default::default()
            },
            &IntakeDefaults::for_folder("packet-gen001"),
        )
        .map_err(|errors| format!("{errors:?}"))?;
        // Required setup choices are provisional harness facts, not GEN-001 facts.
        for id in ["I4", "I5"] {
            if !resolved.defaulted.iter().any(|x| x == id) {
                resolved.defaulted.push(id.into());
            }
        }
        if resolved.defaulted.iter().any(|id| id == "I3") {
            return Err("the supplied Users premise must not be defaulted".into());
        }
        init(&root, &resolved, &InitOptions::default())?;
        let config = root.join("qboot.toml");
        let mut table: toml::Table = std::fs::read_to_string(&config)?.parse()?;
        table.insert("model".into(), toml::Value::try_from(&model)?);
        table["interview"]
            .as_table_mut()
            .ok_or("interview config")?
            .insert("vision_decision_packets".into(), true.into());
        table.insert(
            "review".into(),
            toml::Value::Table(toml::Table::from_iter([("max_attempts".into(), 2.into())])),
        );
        std::fs::write(&config, toml::to_string(&table)?)?;
        let engine = Engine::open(&root, false)?;
        engine
            .run(Command::StartLayer {
                layer: Layer::Vision,
            })
            .await?;
        save(
            &parent.join("setup.json"),
            &json!({"case":"GEN-001","project_root":std::fs::canonicalize(&root)?,"generator_input_sha256":qboot_core::hash::sha256_hex(&fixture),"config_sha256":qboot_core::hash::sha256_hex(&std::fs::read(&config)?),"prompt_sha256":prompt_hashes(&root)?,"premise_texts":texts,"provisional_setup":{"project_type":"web-app","languages":resolved.languages,"template":resolved.template,"defaulted":resolved.defaulted,"ids":{"I4":"provisional project type","I5":"provisional languages","I3":"exact supplied Users premise; not defaulted"}},"scope":"Fictional developer fixture, not user approval. No target category, gold question, choices or owner answer was supplied to the model.","model_sha256":qboot_core::hash::sha256_hex(&serde_json::to_vec(&model)?),"model":model,"capabilities":"Ollama profile defaults; no Doctor qualification","review_max_attempts":2,"batch_size":resolved.batch_size}),
        )?;
        println!("seeded {}", root.display());
        return Ok(());
    }
    if mode != "run" {
        return Err("seed or run".into());
    }
    let setup: Value = serde_json::from_slice(&std::fs::read(parent.join("setup.json"))?)?;
    let config_bytes = std::fs::read(root.join("qboot.toml"))?;
    if setup["case"] != "GEN-001"
        || setup["project_root"] != serde_json::to_value(std::fs::canonicalize(&root)?)?
        || setup["config_sha256"] != qboot_core::hash::sha256_hex(&config_bytes)
        || setup["prompt_sha256"] != serde_json::to_value(prompt_hashes(&root)?)?
    {
        return Err("seeded diagnostic inputs changed".into());
    }
    let table: toml::Table = std::str::from_utf8(&config_bytes)?.parse()?;
    let model: ModelConfig = table
        .get("model")
        .ok_or("model config")?
        .clone()
        .try_into()?;
    if !model.api_key_env.is_empty()
        || model.base_url != "http://127.0.0.1:11434/v1"
        || model.name != "qwen3.8:27b"
        || model.server != ServerProfile::Ollama
        || setup["model_sha256"] != qboot_core::hash::sha256_hex(&serde_json::to_vec(&model)?)
    {
        return Err(
            "diagnostic requires its exact seeded local Qwen configuration without credentials"
                .into(),
        );
    }
    let mut outcome_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(parent.join("outcome.json"))?;
    let mut snapshot_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(parent.join("snapshot.json"))?;
    let engine = Engine::open(&root, false)?;
    engine.set_model(Some(Arc::new(
        Client::new(
            model,
            Capabilities::for_profile(ServerProfile::Ollama),
            Arc::new(SchemaStore::builtin()?),
        )?
        .with_log_dir(root.join(".qboot/log/calls")),
    )));
    let mut events = engine.subscribe();
    let pump = tokio::spawn(async move {
        while let Ok(event) = events.recv().await {
            if !matches!(
                event,
                Event::Model {
                    activity: qboot_core::conduct::ModelActivity::Token { .. }
                }
            ) {
                println!(
                    "event {}",
                    serde_json::to_string(&event).unwrap_or_default()
                );
            }
        }
    });
    let worker = engine.clone();
    let mut run = tokio::spawn(async move {
        worker
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
    });
    let started = Instant::now();
    let mut timed_out = false;
    let result = tokio::select! {
        result=&mut run=>result?,
        _=tokio::time::sleep(Duration::from_secs(900))=>{
            timed_out=true;engine.run(Command::Cancel).await?;
            match tokio::time::timeout(Duration::from_secs(15),&mut run).await {Ok(result)=>result?,Err(_)=>{run.abort();Err(qboot_core::error::CoreError::Refused("diagnostic cancellation deadline".into()))}}
        }
    };
    let result = match result {
        Ok(outcome) => json!({"ok":outcome}),
        Err(error) => json!({"error":error.to_string()}),
    };
    write_value(
        &mut outcome_file,
        &json!({"command":{"type":"run_round","scope":"vision"},"elapsed_ms":started.elapsed().as_millis(),"timed_out":timed_out,"result":result}),
    )?;
    write_value(
        &mut snapshot_file,
        &serde_json::to_value(engine.snapshot())?,
    )?;
    println!("outcome {result}");
    pump.abort();
    Ok(())
}
