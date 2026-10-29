//! Development aid: playback of a project's vision layer against a real model
//! server (spec/12 M7 demo).
//! `cargo run -p qboot-core --example playback_try -- <dir> draw`
//! `cargo run -p qboot-core --example playback_try -- <dir> mark <diagram> <element> <note>`
//! `cargo run -p qboot-core --example playback_try -- <dir> redraw`
//! `cargo run -p qboot-core --example playback_try -- <dir> show`
//! `draw` closes the interview first when G3 passes. Model settings come from
//! the user and project config, like the app.
#![allow(clippy::print_stdout)]

use std::sync::Arc;
use std::time::Instant;

use qboot_core::engine::{Command, Engine, Event, Outcome};
use qboot_core::{Layer, LayerState};
use qboot_model::{Capabilities, Client, SchemaStore, ServerProfile};

/// The layer to work on: `QBOOT_LAYER` (`vision` by default).
fn chosen_layer() -> Layer {
    match std::env::var("QBOOT_LAYER").as_deref() {
        Ok("architecture") => Layer::Architecture,
        Ok("contracts") => Layer::Contracts,
        _ => chosen_layer(),
    }
}

fn show(engine: &Engine) -> Result<(), Box<dyn std::error::Error>> {
    let snap = engine.snapshot();
    let Some(pb) = snap.playback else {
        println!("vision is not in playback");
        return Ok(());
    };
    for d in &pb.diagrams {
        let v = engine.diagram(chosen_layer(), &d.name)?;
        println!("\n── {} v{} ──\n{}", d.name, v.version, v.text);
        if !v.changes.is_empty() {
            println!("changes since v{}:", v.previous_version.unwrap_or(0));
            for c in &v.changes {
                println!("  {:?} {} — {}", c.change, c.element, c.summary);
            }
        }
        for n in &v.notes {
            println!(
                "  note on {}: {} (resolved in v{})",
                n.element, n.text, n.resolved_in_version
            );
        }
    }
    for n in &pb.not_drawn {
        println!("not drawn: {} — {}", n.id, n.reason);
    }
    for g in &pb.gates {
        println!(
            "{} {}: {}",
            g.gate,
            if g.passed { "passes" } else { "fails" },
            g.summary
        );
        for i in g.items.iter().take(5) {
            println!("  - {}", i.message);
        }
    }
    Ok(())
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(
        args.next()
            .ok_or("usage: playback_try <dir> draw|mark|redraw|show")?,
    );
    let step = args.next().unwrap_or_else(|| "show".into());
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
                            completion_tokens,
                            elapsed_ms,
                            ..
                        } => {
                            println!(
                                "  · done in {:.1} s ({completion_tokens} out)",
                                elapsed_ms as f64 / 1000.0
                            )
                        }
                        M::Token { .. } => {}
                    }
                }
                Event::Review { progress } if progress.failing > 0 || progress.attempt > 1 => {
                    println!(
                        "  review: {:?} attempt {}/{} ({} failing)",
                        progress.state, progress.attempt, progress.max_attempts, progress.failing
                    )
                }
                Event::Notice { text, .. } => println!("  notice: {text}"),
                _ => {}
            }
        }
    });
    let t = Instant::now();
    match step.as_str() {
        "draw" => {
            if engine.snapshot().layer(chosen_layer()).map(|l| l.state)
                == Some(LayerState::Interviewing)
            {
                engine
                    .run(Command::CloseInterview {
                        layer: chosen_layer(),
                        reason: None,
                    })
                    .await?;
            }
            let out = engine
                .run(Command::Playback {
                    layer: chosen_layer(),
                })
                .await?;
            print_outcome(&engine, out)?;
        }
        "redraw" => {
            let out = engine
                .run(Command::Redraw {
                    layer: chosen_layer(),
                })
                .await?;
            print_outcome(&engine, out)?;
        }
        "mark" => {
            let diagram = args.next().ok_or("mark <diagram> <element> <note>")?;
            let element = args.next().ok_or("mark <diagram> <element> <note>")?;
            let note: Vec<String> = args.collect();
            engine
                .run(Command::MarkDiagram {
                    layer: chosen_layer(),
                    diagram,
                    element,
                    note: note.join(" "),
                })
                .await?;
            println!("noted");
        }
        _ => show(&engine)?,
    }
    println!("({:.0} s)", t.elapsed().as_secs_f64());
    Ok(())
}

fn print_outcome(engine: &Engine, out: Outcome) -> Result<(), Box<dyn std::error::Error>> {
    match out {
        Outcome::Drawn {
            diagrams,
            questions,
        } => {
            println!(
                "drawn: {} · new questions: {}",
                diagrams.join(", "),
                questions.join(", ")
            );
            show(engine)
        }
        Outcome::Escalated { run_id, .. } => {
            println!("ESCALATED: {run_id}");
            Ok(())
        }
        other => {
            println!("{other:?}");
            Ok(())
        }
    }
}
