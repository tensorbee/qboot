//! A real, tiny Sprint 0 project shared by engine and UI contract tests.
use qboot_core::Layer;
use std::path::{Path, PathBuf};

pub fn write_project(root: &Path) -> anyhow::Result<PathBuf> {
    let mut builder=crate::builder::ProjectBuilder::new(root,"sample")
        .requirement("R-CON-001",Layer::Contracts,"add returns the arithmetic sum of its two inputs.",&[])
        .file("Cargo.toml","[package]\nname='sample'\nversion='0.1.0'\nedition='2024'\n[workspace]\n")
        .file("src/lib.rs","pub fn add(a: i32, b: i32) -> i32 { a + b }\n")
        .file("CONVENTIONS.md","Use Rust integration tests and the exact contract signatures.\n")
        .file("scripts/check.sh","#!/bin/sh\nset -eu\ncargo test\n")
        .file("docs/architecture.md","<!-- qboot:doc layer=architecture version=1 -->\n# Architecture\n\n## Containers\nOne library exposes an arithmetic path. [R-CON-001]\n")
        .file("backlog/backlog.toml","[[epic]]\nid='E-001'\ntitle='Skeleton'\n[[story]]\nid='STORY-001'\nepic='E-001'\ntitle='Connect the library'\npriority=1\nwalking_skeleton=true\n")
        .file("backlog/stories/STORY-001.md","<!-- qboot:story id=STORY-001 epic=E-001 status=ready -->\n# STORY-001 Connect the library\n\n## Acceptance criteria\n- AC1 The library is callable. [R-CON-001]\n## Screens\n## Test list\n## Out of scope\n## Open questions\n## Tasks\n");
    for layer in Layer::ALL {
        builder = builder.approved(layer, 1, "2026-11-05T10:00:00Z");
    }
    builder.build()
}

/// Screens come from real reviewed engine commands, including executable red-first.
pub async fn ui_views(
    root: &Path,
) -> anyhow::Result<(
    qboot_core::ProjectView,
    qboot_core::ProjectView,
    qboot_core::ProjectView,
    qboot_core::ProjectView,
)> {
    use qboot_core::engine::{Command, Engine, Outcome};
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use serde_json::json;
    use std::sync::Arc;
    write_project(root)?;
    let config = root.join("qboot.toml");
    let original = std::fs::read_to_string(&config)?;
    std::fs::write(
        &config,
        format!("{original}\n[planning]\nrun_code_loop=false\n"),
    )?;
    let response =
        |role, value: serde_json::Value| crate::mock::ScriptedCall::new(role, &value.to_string());
    let server=crate::mock::MockServer::start(crate::mock::Scenario::new(vec![
        response("task-carder",json!({"tasks":[{"key":"tmp:1","title":"Connect the arithmetic path","story":"sprint0","files":["src/lib.rs","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the approved addition function","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]})),
        response("reviewer",json!({"lens":"completeness","findings":[]})),
        response("test-writer",json!({"files":[{"path":"tests/add.rs","content":"// R-CON-001: add returns the arithmetic sum.\n#[test]\nfn adds_values() { assert_eq!(sample::add(1,2),3); }\n"}]})),
        response("reviewer",json!({"lens":"spec_conformance","findings":[]})),
        response("implementer",json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32,b: i32) -> i32 { a + b }\n"}]})),
        response("reviewer",json!({"lens":"spec_conformance","findings":[]})),
        response("reviewer",json!({"lens":"edge_cases","findings":[]})),
    ])).await?;
    let engine = Engine::open(root, false)?;
    engine.set_model(Some(Arc::new(Client::new(
        ModelConfig {
            base_url: server.base_url(),
            ..ModelConfig::default()
        },
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin()?),
    )?)));
    let Outcome::PlanProposed { run_id, hash } = engine.run(Command::PlanSprint0).await? else {
        anyhow::bail!("fixture planning did not produce a reviewed proposal")
    };
    let proposed = engine.snapshot().into();
    let source = root.join("src/lib.rs");
    let original_source = std::fs::read(&source)?;
    std::fs::write(
        &source,
        "pub fn add(a: i32, b: i32) -> i32 { a + b } // external edit\n",
    )?;
    engine.run(Command::Reload).await?;
    let stale_proposal = engine.snapshot().into();
    std::fs::write(source, original_source)?;
    engine.run(Command::Reload).await?;
    engine.run(Command::ApproveSprint0 { run_id, hash }).await?;
    anyhow::ensure!(
        matches!(
            engine.run(Command::PlanSprint0).await?,
            Outcome::Checked { .. }
        ),
        "fixture planning did not pass"
    );
    std::fs::write(
        &config,
        format!("{original}\n[planning]\nrun_code_loop=true\n"),
    )?;
    let planned = engine.snapshot().into();
    anyhow::ensure!(
        matches!(
            engine
                .run(Command::RunCodeTask {
                    task_id: "TASK-001".into()
                })
                .await?,
            Outcome::Done
        ),
        "fixture implementation did not pass"
    );
    engine.run(Command::PlanSprint0).await?;
    anyhow::ensure!(engine.snapshot().sprint0_ready, "fixture is not ready");
    anyhow::ensure!(
        server.failures().is_empty() && server.remaining() == 0,
        "unexpected fixture model requests: {:?}",
        server.failures()
    );
    Ok((proposed, stale_proposal, planned, engine.snapshot().into()))
}
