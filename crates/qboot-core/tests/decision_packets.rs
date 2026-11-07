//! Development controls for automatic decision selection, not Qwen qualification.
#![allow(clippy::unwrap_used)]
use qboot_core::{
    Layer,
    engine::{Command, Engine, Outcome},
    init::{InitOptions, init},
    intake::{self, IntakeAnswers, IntakeDefaults},
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{fs, sync::Arc};

fn question(category: &str, key: u32) -> Value {
    json!({"key":format!("tmp:{key}"),"category":category,"question":format!("Which {category} decision should guide this example?"),"why":"This sets the next part of the design.","recommendation_reason":"This is a proposed starting point; the owner can choose differently.","proposed_default":"The smaller scope","options":["The smaller scope","The wider scope"],"blocks":[],"priority":1})
}
fn scope_assessment(category: &str) -> Value {
    json!({"lens":"prose","findings":[],"question_checks":[{
        "question_path":"/questions/0","primary_axis":question(category, 1)["question"],
        "options":[
            {"index":0,"primary_answer":["smaller scope"],"extra_commitments":[]},
            {"index":1,"primary_answer":["wider scope"],"extra_commitments":[]}
        ],"ruling":"pass","explanation":"Distinct scope choices."}]})
}
fn response(role: &str, questions: Vec<Value>) -> ScriptedCall {
    ScriptedCall::new(
        role,
        &json!({"questions":questions,"contradictions":[],"coverage_view":[]}).to_string(),
    )
}
async fn setup(enabled: bool, calls: Vec<ScriptedCall>) -> (tempfile::TempDir, Engine, MockServer) {
    let dir = tempfile::tempdir().unwrap();
    let resolved = intake::resolve(
        &IntakeAnswers {
            purpose: Some(
                "A coordinator invites users and reads their onboarding progress.".into(),
            ),
            users: vec!["Coordinator: invites users and reads progress".into()],
            project_type: Some("web-app".into()),
            ..Default::default()
        },
        &IntakeDefaults::for_folder("packet-pilot"),
    )
    .unwrap();
    init(dir.path(), &resolved, &InitOptions::default()).unwrap();
    let path = dir.path().join("qboot.toml");
    let mut config: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
    config["interview"]
        .as_table_mut()
        .unwrap()
        .insert("vision_decision_packets".into(), enabled.into());
    fs::write(
        path,
        format!(
            "{}\n[review.lenses]\noperator_questions=[]\nanalysis=[]\n",
            toml::to_string(&config).unwrap()
        ),
    )
    .unwrap();
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..Default::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    engine
        .run(Command::StartLayer {
            layer: Layer::Vision,
        })
        .await
        .unwrap();
    (dir, engine, server)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn packet_prose_review_cannot_accept_without_option_assessment() {
    let (dir, engine, server) = setup(
        true,
        vec![
            response("interviewer", vec![question("actors", 1)]),
            ScriptedCall::new(
                "reviewer",
                &json!({"lens":"prose","findings":[]}).to_string(),
            ),
        ],
    )
    .await;
    let path = dir.path().join("qboot.toml");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("operator_questions=[]", "operator_questions=['prose']"),
    )
    .unwrap();
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    assert!(
        !matches!(out, Outcome::Round { .. }),
        "review without its required assessment was accepted: {out:?}"
    );
    assert!(server.requests().len() >= 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_well_formed_negative_projection_blocks_once_and_retains_its_witness() {
    for negative in [false, true] {
        let mut q = question("actors", 1);
        q["question"] = json!("Who records completion?");
        q["options"] = json!([
            "Coordinator records completion; users can view",
            "Coordinator records completion; users cannot view"
        ]);
        q["proposed_default"] = q["options"][0].clone();
        let assessment = json!({"lens":"prose","findings":[],"question_checks":[{
            "question_path":"/questions/0","primary_axis":"Who records completion?",
            "options":[
                {"index":0,"primary_answer":if negative {vec!["Coordinator"]} else {vec!["users can view"]},"extra_commitments":[]},
                {"index":1,"primary_answer":if negative {vec!["Coordinator"]} else {vec!["users cannot view"]},"extra_commitments":[]}
            ],"ruling":"pass","explanation":"This control checks the recorded projection, not semantic truth."}]});
        let mut calls = vec![
            response("interviewer", vec![q]),
            ScriptedCall::new("reviewer", &assessment.to_string()),
        ];
        if negative {
            calls.push(response("repairer", vec![question("goals", 1)]));
        }
        let (dir, engine, server) = setup(true, calls).await;
        let path = dir.path().join("qboot.toml");
        let mut config: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
        config["review"]
            .as_table_mut()
            .unwrap()
            .insert("max_attempts".into(), 2.into());
        config["review"]["lenses"]["operator_questions"] = toml::Value::Array(vec!["prose".into()]);
        fs::write(&path, toml::to_string(&config).unwrap()).unwrap();
        let out = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert_eq!(matches!(out, Outcome::Round { .. }), !negative, "{out:?}");
        assert_eq!(
            server
                .requests()
                .iter()
                .filter(|r| r.role == "reviewer")
                .count(),
            1,
            "a valid negative projection must not coach/retry the reviewer"
        );
        assert_eq!(server.requests().len(), if negative { 3 } else { 2 });
        let p = qboot_core::project::Project::load(engine.root()).unwrap();
        let r = &p.state.review["docs/interview/vision/round-01.md"];
        let ledger = qboot_core::review::load_ledger(engine.root(), &r.run_id).unwrap();
        assert_eq!(ledger.attempts.len(), if negative { 2 } else { 1 });
        let witness = &ledger.attempts[0].question_assessments;
        assert_eq!(witness.len(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&witness[0].response_json).unwrap(),
            assessment
        );
        assert_eq!(witness[0].artifact_hash, ledger.attempts[0].artifact_hash);
        assert_eq!(witness[0].derived_checks.is_empty(), !negative);
        assert_eq!(
            ledger.attempts[0].findings.iter().any(|f| f.blocks()),
            negative
        );
        // The deliberately wrong positive projection demonstrates the limitation:
        // anchored labels are traceable, not a mechanical proof of understanding.
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn freshness_escalation_preserves_completed_question_assessment() {
    let (dir, engine, _server) = setup(true, vec![]).await;
    let config = dir.path().join("qboot.toml");
    fs::write(
        &config,
        fs::read_to_string(&config)
            .unwrap()
            .replace("operator_questions=[]", "operator_questions=['prose']"),
    )
    .unwrap();
    let mutate = config.clone();
    let server = MockServer::start(Scenario::new(vec![
        response("interviewer", vec![question("actors", 1)]),
        ScriptedCall::new("reviewer", &scope_assessment("actors").to_string()).before_reply(
            move || {
                let text = fs::read_to_string(&mutate).unwrap();
                fs::write(
                    &mutate,
                    format!("{text}\n# source changed during completed review\n"),
                )
                .unwrap();
            },
        ),
    ]))
    .await
    .unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..Default::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    let Outcome::Escalated { run_id, .. } = out else {
        panic!("{out:?}")
    };
    let ledger = qboot_core::review::load_ledger(engine.root(), &run_id).unwrap();
    assert_eq!(
        ledger.stop,
        Some(qboot_core::review::StopReason::FrozenInput)
    );
    assert_eq!(ledger.attempts.len(), 1);
    assert!(!ledger.attempts[0].passed);
    let records = &ledger.attempts[0].question_assessments;
    assert_eq!(records.len(), 1);
    assert_eq!(
        serde_json::from_str::<Value>(&records[0].response_json).unwrap(),
        scope_assessment("actors")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_opted_in_round_receives_a_frozen_automatically_selected_decision() {
    let (_dir, engine, server) = setup(
        true,
        vec![response("interviewer", vec![question("actors", 1)])],
    )
    .await;
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    assert!(
        matches!(out,Outcome::Round {ref questions,..} if questions.len()==1),
        "{out:?}"
    );
    let requests = server.requests();
    let user = &requests[0].messages()[1].1;
    assert!(
        user.contains("qboot-vision-decision-packet-v1") && user.contains("\"target\": \"actors\""),
        "{user}"
    );
    let project = qboot_core::project::Project::load(engine.root()).unwrap();
    let rec = &project.state.review["docs/interview/vision/round-01.md"];
    let ledger = qboot_core::review::load_ledger(engine.root(), &rec.run_id).unwrap();
    let paths: Vec<_> = ledger
        .metadata_inputs
        .keys()
        .filter(|p| p.ends_with(".decision-packet.json"))
        .collect();
    assert_eq!(paths.len(), 1);
    let bytes = fs::read(engine.root().join(paths[0])).unwrap();
    assert!(ledger.metadata_inputs[paths[0]].starts_with(&qboot_core::hash::sha256_hex(&bytes)));
    assert!(
        ledger.source_authority.is_some(),
        "packet identity cannot replace source authority"
    );
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_custom_decision_slot_with_packet_mode_off_refuses_before_calling() {
    let (dir, engine, server) = setup(false, vec![]).await;
    let path = dir.path().join(".qboot/prompts/interviewer.md");
    let text = fs::read_to_string(&path).unwrap();
    let (front, rest) = text.split_once("\n+++\n").unwrap();
    fs::write(&path, format!("{front}\n[[slot]]\nname='Decision packet'\nsource='interview:decision'\npriority=2\n+++\n{rest}")).unwrap();
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await;
    assert!(
        matches!(out, Err(qboot_core::error::CoreError::Refused(ref m)) if m.contains("interview:decision")),
        "{out:?}"
    );
    assert!(server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn targeted_rounds_repair_multiple_decisions_and_wrong_categories() {
    for bad in [
        vec![question("actors", 1), question("goals", 2)],
        vec![question("goals", 1)],
    ] {
        let (_dir, engine, server) = setup(
            true,
            vec![
                response("interviewer", bad),
                response("repairer", vec![question("actors", 1)]),
            ],
        )
        .await;
        let out = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(
            matches!(out,Outcome::Round {ref questions,..} if questions.len()==1),
            "{out:?}"
        );
        assert_eq!(
            server.requests().len(),
            2,
            "a deterministic target guard must cause repair"
        );
        let repair = server.requests().pop().unwrap();
        assert!(
            repair.messages()[1]
                .1
                .contains("qboot-vision-decision-packet-v1")
        );
        assert_eq!(server.remaining(), 0);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn legacy_rounds_keep_their_existing_batch_behavior() {
    let (_dir, engine, server) = setup(
        false,
        vec![response(
            "interviewer",
            vec![question("actors", 1), question("goals", 2)],
        )],
    )
    .await;
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    assert!(
        matches!(out,Outcome::Round {ref questions,..} if questions.len()==2),
        "{out:?}"
    );
    assert!(
        !server.requests()[0].messages()[1]
            .1
            .contains("qboot-vision-decision-packet-v1")
    );
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn later_packets_retain_the_saved_owner_answer_for_author_repair_and_both_reviews() {
    let owner = "Volunteers record their own café checklist progress.";
    let analysis = json!({"new_requirements":[{"key":"tmp:1","text":"Record the agreed actor boundary.","sources":["Q-VIS-001"]}],"superseded":[],"assumptions":[],"category_updates":[{"category":"actors","status":"confirmed","evidence":["tmp:1"]}],"contradictions":[]});
    let (_dir, engine, server) = setup(
        true,
        vec![
            response("interviewer", vec![question("actors", 1)]),
            ScriptedCall::new("answer-analyst", &analysis.to_string()),
            response("interviewer", vec![question("non-goals", 1)]),
            response("repairer", vec![question("goals", 1)]),
            ScriptedCall::new(
                "reviewer",
                &json!({"lens":"faithfulness","findings":[]}).to_string(),
            ),
            ScriptedCall::new("reviewer", &scope_assessment("goals").to_string()),
        ],
    )
    .await;
    engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    engine
        .run(Command::SetAnswer {
            scope: "vision".into(),
            qid: "Q-VIS-001".into(),
            answer: owner.into(),
        })
        .await
        .unwrap();
    engine
        .run(Command::IngestAnswers {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    let config = engine.root().join("qboot.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        config,
        text.replace(
            "operator_questions=[]",
            "operator_questions=['faithfulness','prose']",
        ),
    )
    .unwrap();
    engine.run(Command::Reload).await.unwrap();
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    assert!(matches!(out, Outcome::Round { round: 2, .. }), "{out:?}");
    let calls = server.requests();
    assert_eq!(calls.len(), 6);
    for call in &calls[2..] {
        assert!(
            call.messages()[1].1.contains(owner),
            "{}: {}",
            call.role,
            call.messages()[1].1
        );
    }
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn packet_intake_uses_current_configured_facts_and_labels_the_initial_view() {
    let (_dir, engine, server) = setup(
        true,
        vec![response("interviewer", vec![question("actors", 1)])],
    )
    .await;
    let path = engine.root().join("qboot.toml");
    let mut config: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
    config["intake"]["purpose"] = "Track library volunteers and book returns.".into();
    config["intake"]["users"] = toml::Value::Array(vec!["Librarians and volunteers".into()]);
    fs::write(path, toml::to_string(&config).unwrap()).unwrap();
    engine.run(Command::Reload).await.unwrap();
    engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    let calls = server.requests();
    let user = &calls[0].messages()[1].1;
    assert!(
        user.contains("\"current_intake\"")
            && user.contains("Track library volunteers and book returns.")
            && user.contains("Librarians and volunteers"),
        "{user}"
    );
    assert!(
        user.contains("intake_document_view") && user.contains("matches_registered_generation"),
        "the generated historical projection must be labelled"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_repair_and_review_prompts_cannot_omit_the_bound_packet() {
    let (_dir, engine, server) = setup(
        true,
        vec![
            response("interviewer", vec![question("goals", 1)]),
            response("repairer", vec![question("actors", 1)]),
            ScriptedCall::new(
                "reviewer",
                &json!({"lens":"faithfulness","findings":[]}).to_string(),
            ),
            ScriptedCall::new("reviewer", &scope_assessment("actors").to_string()),
        ],
    )
    .await;
    let config = engine.root().join("qboot.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(
        config,
        text.replace(
            "operator_questions=[]",
            "operator_questions=['faithfulness','prose']",
        ),
    )
    .unwrap();
    for (role, schema, system) in [
        ("repairer", "@artifact", "Repair."),
        (
            "reviewer",
            "review_findings",
            "Your lens: {{lens}}. {{lens_instructions}}",
        ),
    ] {
        fs::write(engine.root().join(format!(".qboot/prompts/{role}.md")),format!("+++\nrole='{role}'\nschema='{schema}'\n+++\n{system}\n=== TASK ===\nHandle {{{{artifact_kind}}}}.\n")).unwrap();
    }
    engine.run(Command::Reload).await.unwrap();
    engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    let project = qboot_core::project::Project::load(engine.root()).unwrap();
    let rec = &project.state.review["docs/interview/vision/round-01.md"];
    let ledger = qboot_core::review::load_ledger(engine.root(), &rec.run_id).unwrap();
    let packet_path = ledger
        .metadata_inputs
        .keys()
        .find(|p| p.ends_with(".decision-packet.json"))
        .unwrap();
    let packet = fs::read_to_string(engine.root().join(packet_path)).unwrap();
    let calls = server.requests();
    assert_eq!(calls.len(), 4);
    for call in calls {
        assert!(
            call.messages()[1].1.contains(&packet),
            "{} did not receive its exact packet: {}",
            call.role,
            call.messages()[1].1
        );
        if call.role == "reviewer" {
            let system = &call.messages()[0].1;
            assert!(
                system.contains("satisfies every settled input"),
                "a question reviewer needs the operational counterexample task: {system}"
            );
        }
    }
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_empty_packet_result_does_not_confirm_unknown_coverage() {
    let (_dir, engine, server) = setup(true, vec![response("interviewer", vec![])]).await;
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    assert!(
        matches!(out,Outcome::Round {ref questions,..} if questions.is_empty()),
        "{out:?}"
    );
    engine
        .run(Command::IngestAnswers {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    let project = qboot_core::project::Project::load(engine.root()).unwrap();
    assert!(project.questions.items.is_empty());
    assert!(
        qboot_core::interview::coverage_for(&project, "vision")
            .unwrap()
            .categories
            .iter()
            .all(|c| c.status == "unknown")
    );
    assert!(!qboot_core::gates::g3(&project, "vision").passed);
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn packet_mode_keeps_the_existing_round_cap_and_stops_before_another_call() {
    let analysis = json!({"new_requirements":[{"key":"tmp:1","text":"Record the agreed actor boundary.","sources":["Q-VIS-001"]}],"superseded":[],"assumptions":[],"category_updates":[{"category":"actors","status":"confirmed","evidence":["tmp:1"]}],"contradictions":[]});
    let (_dir, engine, server) = setup(
        true,
        vec![
            response("interviewer", vec![question("actors", 1)]),
            ScriptedCall::new("answer-analyst", &analysis.to_string()),
        ],
    )
    .await;
    let config = engine.root().join("qboot.toml");
    let mut table: toml::Table = fs::read_to_string(&config).unwrap().parse().unwrap();
    table["interview"]
        .as_table_mut()
        .unwrap()
        .insert("max_rounds".into(), 1.into());
    fs::write(config, toml::to_string(&table).unwrap()).unwrap();
    engine.run(Command::Reload).await.unwrap();
    engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    engine
        .run(Command::SetAnswer {
            scope: "vision".into(),
            qid: "Q-VIS-001".into(),
            answer: "The coordinator records progress.".into(),
        })
        .await
        .unwrap();
    engine
        .run(Command::IngestAnswers {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await;
    assert!(
        matches!(out,Err(qboot_core::error::CoreError::Refused(ref m)) if m.contains("round cap")),
        "{out:?}"
    );
    assert_eq!(server.requests().len(), 2);
    let p = qboot_core::project::Project::load(engine.root()).unwrap();
    let view = qboot_core::interview::view(&p, "vision");
    assert_eq!(view.max_rounds, 1);
    assert_eq!(view.round, 1);
    assert!(!qboot_core::gates::g3(&p, "vision").passed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn packet_limits_match_effective_engine_limits() {
    let (_dir, engine, server) = setup(
        true,
        vec![response("interviewer", vec![question("actors", 1)])],
    )
    .await;
    let config = engine.root().join("qboot.toml");
    let mut table: toml::Table = fs::read_to_string(&config).unwrap().parse().unwrap();
    table["interview"]["batch_size"] = 0.into();
    table["interview"]
        .as_table_mut()
        .unwrap()
        .insert("max_rounds".into(), "invalid".into());
    fs::write(config, toml::to_string(&table).unwrap()).unwrap();
    engine.run(Command::Reload).await.unwrap();
    let result = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await;
    if result.is_err() {
        assert!(server.requests().is_empty());
        return;
    }
    let p = qboot_core::project::Project::load(engine.root()).unwrap();
    let view = qboot_core::interview::view(&p, "vision");
    let rec = &p.state.review["docs/interview/vision/round-01.md"];
    let ledger = qboot_core::review::load_ledger(engine.root(), &rec.run_id).unwrap();
    let path = ledger
        .metadata_inputs
        .keys()
        .find(|p| p.ends_with(".decision-packet.json"))
        .unwrap();
    let packet: Value =
        serde_json::from_slice(&fs::read(engine.root().join(path)).unwrap()).unwrap();
    assert_eq!(packet["inputs"]["limits"]["max_rounds"], view.max_rounds);
    assert_eq!(packet["inputs"]["limits"]["batch_size"], view.batch_size);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_resumed_packet_reuses_the_original_target_and_refuses_changed_sources() {
    use qboot_core::conduct::EscalationAction;
    for change in [false, true] {
        let (_dir, engine, server) = setup(
            true,
            vec![
                response("interviewer", vec![question("goals", 1)]),
                response("repairer", vec![question("goals", 1)]),
                response("repairer", vec![question("actors", 1)]),
            ],
        )
        .await;
        let out = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let Outcome::Escalated { run_id, .. } = out else {
            panic!("{out:?}")
        };
        let ledger = qboot_core::review::load_ledger(engine.root(), &run_id).unwrap();
        let path = ledger
            .metadata_inputs
            .keys()
            .find(|p| p.ends_with(".decision-packet.json"))
            .unwrap();
        let original = fs::read(engine.root().join(path)).unwrap();
        if change {
            let cfg = engine.root().join("qboot.toml");
            let mut table: toml::Table = fs::read_to_string(&cfg).unwrap().parse().unwrap();
            table["intake"]["purpose"] = "A later changed project purpose.".into();
            fs::write(cfg, toml::to_string(&table).unwrap()).unwrap();
            engine.run(Command::Reload).await.unwrap();
        }
        let result = engine
            .run(Command::ResolveEscalation {
                run_id,
                action: EscalationAction::RetryWithNote {
                    note: "Ask one unresolved actor decision.".into(),
                },
            })
            .await;
        if change {
            assert!(result.is_err(), "{result:?}");
            assert_eq!(server.requests().len(), 2);
        } else {
            assert!(
                matches!(result, Ok(Outcome::Round { round: 1, .. })),
                "{result:?}"
            );
            let last = server.requests().pop().unwrap();
            assert!(
                last.messages()[1]
                    .1
                    .contains(std::str::from_utf8(&original).unwrap())
            );
            assert_eq!(server.remaining(), 0);
        }
        assert_eq!(fs::read(engine.root().join(path)).unwrap(), original);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blocked_categories_must_name_real_scopes_and_categories() {
    for invalid in [
        "architecture:actors",
        "missing:actors",
        "architecture:",
        "architecture",
    ] {
        let mut bad = question("actors", 1);
        bad["blocks"] = json!([invalid]);
        let mut good = question("actors", 1);
        good["blocks"] = json!(["vision:goals", "architecture:containers"]);
        let (_dir, engine, server) = setup(
            true,
            vec![
                response("interviewer", vec![bad]),
                response("repairer", vec![good]),
            ],
        )
        .await;
        let out = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(matches!(out, Outcome::Round { .. }), "{out:?}");
        assert_eq!(
            server.requests().len(),
            2,
            "unresolved reference {invalid} bypassed the guard"
        );
        let calls = server.requests();
        assert!(
            calls[1].messages()[1]
                .1
                .contains("question_batch.invalid_block")
        );
        assert_eq!(server.remaining(), 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn packet_targets_use_the_existing_trimmed_case_insensitive_category_rule() {
    let (_dir, engine, server) = setup(
        true,
        vec![response("interviewer", vec![question(" Actors ", 1)])],
    )
    .await;
    let out = engine
        .run(Command::RunRound {
            scope: "vision".into(),
        })
        .await
        .unwrap();
    assert!(matches!(out, Outcome::Round { .. }), "{out:?}");
    assert_eq!(server.requests().len(), 1);
}
