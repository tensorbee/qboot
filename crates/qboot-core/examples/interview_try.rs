//! Development aid: run the vision interview of a pilot project against a real
//! model server, answering as a scripted product owner (spec/12 M5 demo).
//! `cargo run -p qboot-core --example interview_try -- <dir> [max rounds] [model]`
//! The folder is initialised when it is not a project yet. Model settings come
//! from the user and project config (Ollama at 127.0.0.1:11434 by default).
#![allow(clippy::print_stdout)]

use std::sync::Arc;
use std::time::Instant;

use qboot_core::engine::{Command, Engine, Event, Outcome};
use qboot_core::init::{InitOptions, init};
use qboot_core::intake::{IntakeAnswers, IntakeDefaults, resolve};
use qboot_core::interview::AnswerKind;
use qboot_core::{Layer, LayerState};
use qboot_model::{Capabilities, Client, SchemaStore, ServerProfile};

/// What the product owner says, by category; anything else takes the default.
fn answer_for(category: &str) -> Option<&'static str> {
    Some(match category {
        "actors" => {
            "A pilot coordinator invites users and watches progress; pilot users work through the checklist. Nobody else needs access during the pilot."
        }
        "goals" => {
            "For each invited user the coordinator sees which checklist steps are done, and who has been stuck on a step for more than 3 days."
        }
        "success measures" => "80% of invited users finish the checklist within 14 days.",
        "external systems" => {
            "Invitations and reminders go out by email through the company SMTP relay. No other integrations."
        }
        "constraints" => {
            "A small web app on the company intranet, current Chrome and Edge, about 50 users. Single sign-on is not needed for the pilot."
        }
        "top risks" => {
            "Coordinators forget to look. A daily digest email listing stuck users addresses that."
        }
        _ => return None,
    })
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(
        args.next()
            .ok_or("usage: interview_try <dir> [rounds] [model]")?,
    );
    let max_rounds: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(4);
    let model = args.next().unwrap_or_else(|| "qwen3.8:27b".into());

    if !qboot_core::project::is_project(&dir) {
        let answers = IntakeAnswers {
            purpose: Some("Track which pilot users finished the onboarding checklist.".into()),
            users: vec!["Coordinator: invites pilot users and reads progress".into()],
            project_type: Some("web-app".into()),
            ..IntakeAnswers::default()
        };
        let mut defaults = IntakeDefaults::for_folder("pilot-app");
        defaults.model = model.clone();
        let intake = resolve(&answers, &defaults).map_err(|e| format!("{e:?}"))?;
        init(&dir, &intake, &InitOptions::default())?;
        println!("initialised {}", dir.display());
    }

    let engine = Engine::open(&dir, false)?;
    // The window's effective settings: user config.toml, then the project's
    // qboot.toml (e.g. [model.extra_body] to limit thinking).
    let loaded = qboot_core::config::load(&qboot_core::config::ConfigPaths {
        user: qboot_core::config::user_config_path().unwrap_or_default(),
        project: Some(engine.root().join(qboot_core::project::CONFIG)),
    });
    let mut cfg = loaded.settings.model;
    cfg.name = model;
    println!(
        "model {} at {} · extra_body {:?}",
        cfg.name, cfg.base_url, cfg.extra_body
    );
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
            match e {
                Event::Model { activity } => {
                    use qboot_core::conduct::ModelActivity as M;
                    match activity {
                        M::Started {
                            role,
                            est_prompt_tokens,
                            budget,
                            ..
                        } => {
                            println!("  · {role}: ~{est_prompt_tokens} prompt tokens of {budget}")
                        }
                        M::Retry {
                            attempt, reason, ..
                        } => println!("  ↻ attempt {attempt}: {reason}"),
                        M::Finished {
                            prompt_tokens,
                            completion_tokens,
                            elapsed_ms,
                            ..
                        } => println!(
                            "  · done in {:.1} s ({prompt_tokens} in, {completion_tokens} out)",
                            elapsed_ms as f64 / 1000.0
                        ),
                        M::Token { .. } => {}
                    }
                }
                Event::Review { progress } => {
                    if progress.attempt > 1 || progress.failing > 0 {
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

    let started = Instant::now();
    if engine.snapshot().layer(Layer::Vision).map(|l| l.state) == Some(LayerState::NotStarted) {
        engine
            .run(Command::StartLayer {
                layer: Layer::Vision,
            })
            .await?;
    }
    let scope = "vision".to_string();
    for _ in 0..max_rounds {
        let view = engine.snapshot().interview.ok_or("no interview")?;
        if view.stop_rule_met {
            break;
        }
        if view.round == 0 || view.ingested {
            let t = Instant::now();
            println!("\n== round {} ==", view.round + 1);
            match engine
                .run(Command::RunRound {
                    scope: scope.clone(),
                })
                .await?
            {
                Outcome::Escalated { run_id, .. } => {
                    println!("ESCALATED: {run_id}");
                    break;
                }
                other => println!("  {:?} in {:.1} s", other, t.elapsed().as_secs_f64()),
            }
        }
        let view = engine.snapshot().interview.ok_or("no interview")?;
        for q in &view.questions {
            println!("\n{} [{} · P{}] {}", q.id, q.category, q.priority, q.text);
            println!("   why: {}", q.why);
            println!("   default: {}", q.proposed_default);
            if !q.options.is_empty() {
                println!("   options: {}", q.options.join(" · "));
            }
            if q.answer_kind != AnswerKind::Unanswered {
                continue;
            }
            let text = match answer_for(&q.category) {
                Some(a)
                    if !view
                        .coverage
                        .iter()
                        .any(|c| c.name == q.category && c.status == "confirmed") =>
                {
                    a.to_string()
                }
                _ if !q.proposed_default.is_empty() => "default".into(),
                _ => "skip".into(),
            };
            println!("   → {text}");
            engine
                .run(Command::SetAnswer {
                    scope: scope.clone(),
                    qid: q.id.clone(),
                    answer: text,
                })
                .await?;
        }
        let t = Instant::now();
        println!("\n-- analysing --");
        match engine
            .run(Command::IngestAnswers {
                scope: scope.clone(),
            })
            .await?
        {
            Outcome::Analysed { summary } => {
                println!("  analysed in {:.1} s", t.elapsed().as_secs_f64());
                for r in &summary.requirements {
                    println!("  + {} {}", r.id, r.text);
                }
                for a in &summary.assumptions {
                    println!("  ≈ {} {}", a.id, a.text);
                }
                for c in &summary.coverage {
                    println!("  {}: {} → {}", c.category, c.from, c.to);
                }
                for c in &summary.contradictions {
                    println!("  ◆ {} {}", c.id, c.text);
                }
            }
            Outcome::Escalated { run_id, .. } => {
                println!("ESCALATED: {run_id}");
                break;
            }
            other => println!("  {other:?}"),
        }
    }
    let view = engine.snapshot().interview.ok_or("no interview")?;
    println!(
        "\nG3 {} after {} rounds in {:.0} s",
        if view.stop_rule_met {
            "passes"
        } else {
            "does not pass"
        },
        view.round,
        started.elapsed().as_secs_f64()
    );
    for p in view.stop_rule_problems {
        println!("  - {p}");
    }
    for r in engine.snapshot().reviews {
        println!("review {} {:?} ({})", r.artifact, r.status, r.run_id);
    }
    Ok(())
}
