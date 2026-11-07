//! Development aid: draft, review and approve a project's vision layer against
//! a real model server (spec/12 M8 demo).
//! `cargo run -p qboot-core --example draft_try -- <dir> <step> [args]`, steps:
//! `answer <qid> <text>`, `reopen`, `ingest`, `close [reason]`, `draft`,
//! `redraft [note]`, `gates`, `approve`, `discard <run>`, `override <run> <reason>`, `retry <run> <note>`, `show`.
//! Model settings come from the user and project config, like the app.
#![allow(clippy::print_stdout)]

use std::sync::Arc;
use std::time::Instant;

use qboot_core::Layer;
use qboot_core::engine::{Command, Engine, Event, Outcome};
use qboot_model::{Capabilities, Client, SchemaStore, ServerProfile};

/// The layer to work on: `QBOOT_LAYER` (`vision` by default).
fn chosen_layer() -> Layer {
    match std::env::var("QBOOT_LAYER").as_deref() {
        Ok("architecture") => Layer::Architecture,
        Ok("contracts") => Layer::Contracts,
        Ok("backlog") => Layer::Backlog,
        _ => Layer::Vision,
    }
}

fn show(engine: &Engine) -> Result<(), Box<dyn std::error::Error>> {
    let snap = engine.snapshot();
    let layer = chosen_layer();
    let state = snap.layer(layer).map(|l| l.state);
    println!("{layer} is {state:?}");
    for q in snap.open_questions_for(layer) {
        println!("  open {}: {}", q.id, q.text);
    }
    let Some(dv) = snap.drafting.filter(|d| d.layer == layer) else {
        println!("no documents yet");
        return Ok(());
    };
    for info in &dv.documents {
        let text = std::fs::read_to_string(engine.root().join(&info.path))?;
        println!("\n── {} v{} ──\n{text}", info.path, info.version);
    }
    let Ok(doc) = engine.document(dv.documents.first().map_or("", |d| d.path.as_str())) else {
        return Ok(());
    };
    for m in &doc.marks {
        println!("  mark line {}: {:?} {}", m.line, m.kind, m.message);
    }
    if let Some(r) = &doc.review {
        println!(
            "review: {:?}, attempt {} of {}{}",
            r.status,
            r.attempt,
            r.max_attempts,
            r.stop
                .map_or(String::new(), |s| format!(", stopped: {}", s.text()))
        );
        for l in &r.lenses {
            println!(
                "  lens {}: {} verified ({} blocking), {} dropped",
                l.lens, l.verified, l.blocking, l.dropped
            );
        }
        for f in &r.findings {
            println!(
                "  {:?} {} [{}] {} — {} → {:?}",
                f.severity, f.lens, f.evidence_kind, f.claim, f.evidence, f.verdict
            );
        }
        for l in &r.ledger {
            println!("  ledger: {l}");
        }
    }
    Ok(())
}

fn print_outcome(engine: &Engine, out: Outcome) -> Result<(), Box<dyn std::error::Error>> {
    match out {
        Outcome::Drafted {
            documents,
            questions,
        } => {
            println!(
                "drafted: {} · new questions: {}",
                documents.join(", "),
                questions.join(", ")
            );
            show(engine)
        }
        Outcome::ApprovalCheck {
            reports,
            files,
            hash,
            approved,
            report_path,
            ..
        } => {
            for r in &reports {
                println!(
                    "{} {} — {}",
                    r.gate,
                    if r.passed { "passes" } else { "FAILS" },
                    r.summary
                );
                for i in r.items.iter().take(4) {
                    println!("    {}", i.message);
                }
            }
            println!("freezes {} files · {hash}", files.len());
            println!(
                "{}{}",
                if approved { "APPROVED" } else { "not approved" },
                report_path.map_or(String::new(), |p| format!(" · report {p}"))
            );
            Ok(())
        }
        Outcome::Escalated { run_id, .. } => {
            println!("ESCALATED: {run_id}");
            show(engine)
        }
        other => {
            println!("{other:?}");
            Ok(())
        }
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().ok_or("usage: draft_try <dir> <step>")?);
    let step = args.next().unwrap_or_else(|| "show".into());
    let rest: Vec<String> = args.collect();
    let engine = Engine::open(&dir, false)?;
    let loaded = qboot_core::config::load(&qboot_core::config::ConfigPaths {
        user: qboot_core::config::user_config_path().unwrap_or_default(),
        project: Some(engine.root().join(qboot_core::project::CONFIG)),
    });
    let cfg = loaded.settings.model;
    println!("model {} · extra_body {:?}", cfg.name, cfg.extra_body);
    let client = Client::new(
        cfg,
        Capabilities::for_profile(ServerProfile::Ollama),
        Arc::new(SchemaStore::builtin()?),
    )?
    .with_log_dir(engine.root().join(".qboot/log/calls"));
    engine.set_model(Some(Arc::new(client)));
    let mut rx = engine.subscribe();
    tokio::spawn(async move {
        while let Ok(e) = rx.recv().await {
            use qboot_core::conduct::ModelActivity as M;
            match e {
                Event::Model {
                    activity:
                        M::Started {
                            role,
                            est_prompt_tokens,
                            budget,
                            ..
                        },
                } => println!("  · {role}: ~{est_prompt_tokens} prompt tokens of {budget}"),
                Event::Model {
                    activity:
                        M::Retry {
                            attempt, reason, ..
                        },
                } => println!("  ↻ attempt {attempt}: {reason}"),
                Event::Model {
                    activity:
                        M::Finished {
                            completion_tokens,
                            elapsed_ms,
                            ..
                        },
                } => println!(
                    "  · done in {:.1} s ({completion_tokens} out)",
                    elapsed_ms as f64 / 1000.0
                ),
                Event::Review { progress } => {
                    if let Some(lens) = &progress.lens {
                        println!("  review: {lens} (attempt {})", progress.attempt);
                    } else if progress.failing > 0 || progress.attempt > 1 {
                        println!(
                            "  review: {:?} attempt {}/{} ({} failing)",
                            progress.state,
                            progress.attempt,
                            progress.max_attempts,
                            progress.failing
                        );
                    }
                }
                Event::Notice { text, .. } => println!("  notice: {text}"),
                _ => {}
            }
        }
    });
    let t = Instant::now();
    let vision = chosen_layer;
    let scope = qboot_core::state::layer_key(chosen_layer()).to_string();
    let out = match step.as_str() {
        "answer" => {
            let qid = rest.first().ok_or("answer <qid> <text>")?.clone();
            engine
                .run(Command::SetAnswer {
                    scope: scope.clone(),
                    qid,
                    answer: rest[1..].join(" "),
                })
                .await?
        }
        "reopen" => engine.run(Command::Reopen { layer: vision() }).await?,
        "start" => engine.run(Command::StartLayer { layer: vision() }).await?,
        "round" => {
            engine
                .run(Command::RunRound {
                    scope: scope.clone(),
                })
                .await?
        }
        "questions" => {
            if let Some(i) = engine.snapshot().interview {
                for q in &i.questions {
                    println!(
                        "{} [{}] {}\n    why: {}\n    default: {}\n    options: {}\n    answer: {}",
                        q.id,
                        q.category,
                        q.text,
                        q.why,
                        q.proposed_default,
                        q.options.join(" · "),
                        q.answer
                    );
                }
            }
            Outcome::Done
        }
        "ingest" => {
            engine
                .run(Command::IngestAnswers {
                    scope: scope.clone(),
                })
                .await?
        }
        "close" => {
            engine
                .run(Command::CloseInterview {
                    layer: vision(),
                    reason: (!rest.is_empty()).then(|| rest.join(" ")),
                })
                .await?
        }
        "draft" => engine.run(Command::Draft { layer: vision() }).await?,
        "redraft" => {
            engine
                .run(Command::Redraft {
                    layer: vision(),
                    note: (!rest.is_empty()).then(|| rest.join(" ")),
                    finding: None,
                })
                .await?
        }
        "gates" => {
            engine
                .run(Command::ApprovalGates { layer: vision() })
                .await?
        }
        "approve" => engine.run(Command::Approve { layer: vision() }).await?,
        "reset-prompt" => {
            engine
                .run(Command::ResetPrompts {
                    role: rest.first().cloned(),
                })
                .await?
        }
        "discard" | "override" | "retry" => {
            let run_id = rest
                .first()
                .ok_or("discard|override|retry <run_id> [text]")?
                .clone();
            let action = if step == "discard" {
                qboot_core::conduct::EscalationAction::Discard
            } else if step == "retry" {
                qboot_core::conduct::EscalationAction::RetryWithNote {
                    note: rest[1..].join(" "),
                }
            } else {
                qboot_core::conduct::EscalationAction::AcceptOverride {
                    reason: rest[1..].join(" "),
                }
            };
            engine
                .run(Command::ResolveEscalation { run_id, action })
                .await?
        }
        // "Fix it myself" on a diagram set: drop new_questions no element tags,
        // save, and wait for the review to resume from the file change.
        "fix" => {
            let run_id = rest.first().ok_or("fix <run_id>")?.clone();
            engine
                .run(Command::ResolveEscalation {
                    run_id: run_id.clone(),
                    action: qboot_core::conduct::EscalationAction::FixMyself,
                })
                .await?;
            let before = engine
                .snapshot()
                .escalations
                .iter()
                .find(|e| e.run_id == run_id)
                .map_or(0, |e| e.attempts.len());
            engine.watch()?;
            let path = engine
                .root()
                .join(qboot_core::review::pending_path(&run_id));
            let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
            if v.get("diagrams").is_some() {
                let text = v["diagrams"].to_string();
                if let Some(qs) = v["new_questions"].as_array_mut() {
                    qs.retain(|q| {
                        let key = q["key"].as_str().unwrap_or("");
                        text.contains(&format!("\"?{key}\""))
                    });
                }
            }
            // Documents: each contract's form follows from its headings; only
            // contracts carry a form.
            if let Some(docs) = v
                .get_mut("documents")
                .and_then(serde_json::Value::as_array_mut)
            {
                for d in docs {
                    let contract = d["doc"].as_str().unwrap_or("").starts_with("contract:");
                    let heads = d["sections"].to_string();
                    if !contract {
                        if let Some(m) = d.as_object_mut() {
                            m.remove("form");
                        }
                    } else if heads.contains("\"Fields\"") {
                        d["form"] = "entity".into();
                    } else if heads.contains("\"Signatures\"") {
                        d["form"] = "module".into();
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            std::fs::write(&path, serde_json::to_string_pretty(&v)? + "\n")?;
            // The resumed loop runs on the engine's runtime; wait for it to end.
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                let snap = engine.snapshot();
                let again = snap
                    .escalations
                    .iter()
                    .any(|e| e.run_id == run_id && e.attempts.len() > before);
                let accepted = snap.reviews.iter().any(|r| {
                    r.run_id == run_id && r.status != qboot_core::review::ReviewStatus::NeedsHuman
                });
                if accepted || again {
                    println!(
                        "review {}",
                        if accepted {
                            "accepted"
                        } else {
                            "escalated again"
                        }
                    );
                    break;
                }
            }
            Outcome::Done
        }
        _ => {
            show(&engine)?;
            Outcome::Done
        }
    };
    print_outcome(&engine, out)?;
    println!("({:.0} s)", t.elapsed().as_secs_f64());
    Ok(())
}
