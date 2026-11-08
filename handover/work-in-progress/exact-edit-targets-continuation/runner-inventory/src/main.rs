use anyhow::{Context, Result, ensure};
use qboot_core::{Layer, engine::{Command, Engine, Event, Outcome}, hash::sha256_hex, project::Project};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use serde_json::json;
use std::{fs, path::{Path, PathBuf}, sync::Arc};

const CONTRACT: &str = include_str!("../packet/contract.md");
const ACCEPTANCE: &str = include_str!("../packet/acceptance.rs");
const CONVENTIONS: &str = include_str!("../packet/conventions.md");

fn put(root: &Path, path: &str, text: &str) -> Result<()> {
    let full=root.join(path);
    fs::create_dir_all(full.parent().context("parent")?)?;
    fs::write(full,text)?;
    Ok(())
}
fn seed(root: &Path) -> Result<()> {
    ensure!(!root.exists(), "fixture root already exists");
    let mut b=qboot_testkit::builder::ProjectBuilder::new(root,"exact_edit_fixture")
        .intake("purpose","Exercise pure exact-text reconstruction through the real local Qwen review pipeline")
        .requirement("R-CON-001",Layer::Contracts,"Reconstruct exact edits from original coordinates using the contract's uniqueness, nonoverlap, UTF-8 preservation and byte/population limits. This pure helper has no path, version, approval or filesystem authority.",&[])
        .file("Cargo.toml","[package]\nname='exact_edit_fixture'\nversion='0.0.0'\nedition='2024'\n[workspace]\n")
        .file("src/lib.rs","pub fn reconstruct(_: &str, _: &[(&str, &str)], _: usize) -> Result<String, String> { Err(\"not implemented\".into()) }\n")
        .file("tests/acceptance.rs",ACCEPTANCE)
        .file("CONVENTIONS.md",CONVENTIONS)
        .file("scripts/check.sh","#!/bin/sh\nset -eu\nexport CARGO_TARGET_DIR=/private/tmp/qboot-qwen-dev-20261108-exact/check-target\ncargo test --offline\ncargo clippy --offline --all-targets -- -D warnings\n")
        .file("scripts/ci.sh","#!/bin/sh\nset -eu\nexec bash scripts/check.sh\n")
        .file("docs/contracts/catalogue.md",CONTRACT)
        .file("docs/architecture.md","<!-- qboot:doc layer=architecture version=1 -->\n# Architecture\n\n## Containers\nOne dependency-free Rust library exposes pure exact text reconstruction. Existing CI runs independent tests and project checks. No input grants file, approval or command authority. [R-CON-001]\n")
        .file("backlog/backlog.toml","[[epic]]\nid='E-001'\ntitle='Exact edit reconstruction fixture'\n[[story]]\nid='STORY-001'\nepic='E-001'\ntitle='Reconstruct exact edits'\npriority=1\nwalking_skeleton=true\n")
        .file("backlog/stories/STORY-001.md","<!-- qboot:story id=STORY-001 epic=E-001 status=ready -->\n# STORY-001 Reconstruct exact edits\n\n## Acceptance criteria\n- AC1 Expose the exact pure function with original-coordinate edits, byte-exact preservation, ambiguity/overlap refusal and finite limits. [R-CON-001]\n## Screens\n## Test list\n## Out of scope\nFile IO, source-version comparison and mutation authority are outside this pure primitive. [R-CON-001]\n## Open questions\n## Tasks\n");
    for layer in Layer::ALL {b=b.approved(layer,1,"2026-11-08T07:00:00Z");}
    b.build()?;
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join("tests/acceptance.rs"), fs::Permissions::from_mode(0o444))?;
    }
    let path=root.join("qboot.toml");
    let text=fs::read_to_string(&path)?;
    fs::write(path,format!("{text}\n[planning]\nrun_code_loop=false\nmax_task_lines=150\n\n[model]\nserver='ollama'\nbase_url='http://127.0.0.1:11434/v1'\nname='qwen3.8:27b'\ntimeout_s=300\nfirst_token_timeout_s=90\nmax_retries=1\n[model.extra_body]\nreasoning_effort='none'\n"))?;
    // Build before any witnessed review so Cargo.lock is already a stable input.
    let out=std::process::Command::new("cargo").args(["test","--offline","--no-run"]).current_dir(root).output()?;
    put(&root.with_extension("evidence"),"baseline-compile.log",&format!("{}\n{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr)))?;
    ensure!(out.status.success(),"independent oracle does not compile");
    let out=std::process::Command::new("cargo").args(["test","--offline","--test","acceptance"]).current_dir(root).output()?;
    put(&root.with_extension("evidence"),"baseline-independent-red.log",&format!("exit={:?}\n{}\n{}",out.status.code(),String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr)))?;
    ensure!(!out.status.success(),"baseline unexpectedly passes independent oracle");
    let hash=sha256_hex(ACCEPTANCE.as_bytes());
    put(&root.with_extension("evidence"),"fixture-seed.json",&serde_json::to_string_pretty(&json!({"kind":"development_fixture_seed","humanApprovalClaim":false,"realModelReviewClaim":false,"purpose":"bounded local-Qwen exact edit reconstruction experiment","independentTests":"tests/acceptance.rs","independentTestsSha256":hash,"initialImplementation":"deliberately incorrect error-only reconstruction","signature":"pub fn reconstruct(source: &str, edits: &[(&str, &str)], max_bytes: usize) -> Result<String, String>;","maxImplementationLines":150,"preexistingCiEntrypoint":"scripts/ci.sh"}))?)?;
    println!("SEEDED {}",root.display());
    Ok(())
}
fn oracle(root:&Path)->Result<()> {
    ensure!(sha256_hex(&fs::read(root.join("tests/acceptance.rs"))?)==sha256_hex(ACCEPTANCE.as_bytes()),"independent tests changed");
    Ok(())
}
#[tokio::main]
async fn main()->Result<()> {
    let mut args=std::env::args().skip(1);
    let root=PathBuf::from(args.next().context("project root")?);
    ensure!(root == Path::new("/private/tmp/qboot-qwen-dev-20261108-exact/project-inventory"),"scratch-only harness");
    let mode=args.next().context("seed, propose, approve, run TASK-ID or show")?;
    let run_task_id = if mode == "run" { args.next().context("explicit approved task ID")? } else { String::new() };
    if mode=="seed" {return seed(&root);}
    oracle(&root)?;
    if mode=="inspect" {
        let project=Project::load(&root)?;
        let prompt=qboot_core::prompts::Prompt::load(&root,"task-carder")?;
        let params=qboot_core::context::Params {values:vec![("layer","sprint0".into()),("story_id","sprint0".into()),("project_name",project.name.clone()),("max_task_lines","150".into())]};
        let assembled=qboot_core::context::assemble(&project,&prompt,&params,None,13660)?;
        ensure!(assembled.user.contains("pub fn reconstruct(source: &str"),"exact signature is absent from the actual packet");
        ensure!(assembled.user.contains("overlapping occurrences"),"exact contract rules are absent from the actual packet");
        put(&root.with_extension("evidence"),"module-context-preflight.json",&serde_json::to_string_pretty(&json!({"containsExactSignature":true,"containsExactRules":true,"promptSha256":sha256_hex(assembled.user.as_bytes()),"estimatedTokens":assembled.tokens}))?)?;
        println!("CONTEXT_PREFLIGHT_OK");
        return Ok(());
    }
    let engine=Engine::open(&root,false)?;
    let mut config=ModelConfig {server:ServerProfile::Ollama,base_url:"http://127.0.0.1:11434/v1".into(),name:"qwen3.8:27b".into(),timeout_s:300,first_token_timeout_s:90,max_retries:1,..Default::default()};
    config.extra_body.insert("reasoning_effort".into(),json!("none"));
    let client=Client::new(config,Capabilities::for_profile(ServerProfile::Ollama),Arc::new(SchemaStore::builtin()?))?.with_log_dir(root.join(".qboot/log/calls"));
    engine.set_model(Some(Arc::new(client)));
    let mut events=engine.subscribe();
    let pump=tokio::spawn(async move {
        while let Ok(event)=events.recv().await {match event {Event::Model{activity:qboot_core::conduct::ModelActivity::Token{..}}=>{},other=>println!("EVENT {}",serde_json::to_string(&other).unwrap_or_default())}}
    });
    let outcome=match mode.as_str() {
        "command"=>{let path=args.next().context("command JSON file")?; let command:Command=serde_json::from_slice(&fs::read(path)?)?; engine.run(command).await?},
        "propose"=>engine.run(Command::PlanSprint0).await?,
        "approve"=>{
            let proposal=qboot_core::sprint0::proposal::current(&root)?.context("proposal missing")?;
            let mut ids=Vec::new();
            for output in &proposal.body.files {
                println!("PROPOSED_FILE {}\n{}",output.path,output.content);
                if output.path.starts_with("sprints/sprint-0/tasks/"){ids.push(output.path.clone());}
            }
            ensure!(ids.len()==1,"requires exactly one bounded fixture task");
            let cards: qboot_core::planning::artifacts::TaskCards=serde_json::from_value(proposal.body.value.clone())?;
            let task=cards.tasks.first().context("task card")?;
            ensure!(task.est_lines<=150 && task.depends_on.is_empty(),"oversized/dependent card");
            ensure!(task.files==["src/lib.rs","new:tests/generated.rs"],"unexpected task write allowlist: {:?}",task.files);
            ensure!(task.tests.iter().map(|t| t.name.clone()).collect::<std::collections::BTreeSet<_>>()==["generated_reconstructs_exact_edits".to_string(),"generated_rejects_invalid_edits".to_string()].into_iter().collect(),"unexpected tests");
            ensure!(task.context_files.iter().any(|p|p=="docs/contracts/catalogue.md"),"missing exact contract");
            let approval=json!({"kind":"orchestrator_development_fixture_plan_approval","actor":"Codex delegated development harness orchestrator","humanApprovalClaim":false,"authority":"User authorised bounded isolated local-Qwen development tasks; parent delegated review of this fixture plan","runId":proposal.body.run_id,"proposalHash":proposal.hash,"previewSha256":sha256_hex(&serde_json::to_vec(&proposal.body.files)?),"independentTestsSha256":sha256_hex(ACCEPTANCE.as_bytes()),"checks":["one task","estimate <=150lines including generated tests; implementation <=150","exact write allowlist","independent test file excluded","exact generated test names","contract present","no dependencies"]});
            put(&root.with_extension("evidence"),"fixture-plan-approval.json",&serde_json::to_string_pretty(&approval)?)?;
            engine.run(Command::ApproveSprint0{run_id:proposal.body.run_id,hash:proposal.hash}).await?
        },
        "run"=>engine.run(Command::RunCodeTask{task_id:run_task_id.clone()}).await?,
        "show"=>{println!("{}",serde_json::to_string_pretty(&engine.snapshot())?);pump.abort();return Ok(())},
        _=>anyhow::bail!("unknown mode")
    };
    println!("OUTCOME {}",serde_json::to_string(&outcome)?);
    oracle(&root)?;
    if mode=="run" {
        let p=Project::load(&root)?;
        let state=qboot_core::code_loop::load(&p,&run_task_id);
        println!("ACCEPTED {}",qboot_core::code_loop::accepted(&p,&state));
        put(&root.with_extension("evidence"),"run-state.json",&serde_json::to_string_pretty(&state)?)?;
        if matches!(outcome,Outcome::Done){ensure!(qboot_core::code_loop::accepted(&p,&state),"Done was not accepted");ensure!(fs::read_to_string(root.join("src/lib.rs"))?.lines().count()<=150,"implementation exceeds line bound");}
    }
    pump.abort();
    Ok(())
}

