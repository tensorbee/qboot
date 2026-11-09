//! Controlled Engine-path checks, not real-Qwen or whole-feature qualification.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::{Command, Engine, Outcome},
    feature_design::{ApprovedStory, FeatureProposal},
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

fn draft(root: &Path) -> Value {
    let mut v: Value = serde_json::from_str(include_str!(
        "../../qboot-testkit/fixtures/schemas/feature_design/library.json"
    ))
    .unwrap();
    v["citations"][0]["sha256"] =
        qboot_core::hash::sha256_hex(&fs::read(root.join("backlog/stories/STORY-001.md")).unwrap())
            .into();
    v
}
fn call(role: &str, v: &Value) -> ScriptedCall {
    ScriptedCall::new(role, &v.to_string())
}
fn critics() -> Vec<ScriptedCall> {
    [
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]
    .iter()
    .map(|lens| {
        let v = json!({"lens":lens,"findings":[]});
        call("reviewer", &v)
    })
    .collect()
}
fn client(server: &MockServer, root: &Path, context: u32) -> Client {
    limited_client(server, root, context, ModelConfig::default().max_retries)
}
fn limited_client(server: &MockServer, root: &Path, context: u32, retries: u8) -> Client {
    Client::new(
        ModelConfig {
            base_url: server.base_url(),
            context_tokens: context,
            max_retries: retries,
            ..Default::default()
        },
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin().unwrap()),
    )
    .unwrap()
    .with_log_dir(root.join(".qboot/log/calls"))
}

fn review_logs(root: &Path) -> Vec<Value> {
    fs::read_dir(root.join(".qboot/log/calls"))
        .unwrap()
        .map(|entry| serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap())
        .filter(|v: &Value| v["role"] == "reviewer")
        .collect()
}

fn invalid_evidence(value: &Value) -> Value {
    json!({"lens":"faithfulness","findings":[{
        "severity":"blocking","claim":"The draft attributes unapproved policy to a source.",
        "evidence":{"kind":"contradiction","excerpt":value["summary"],"against":"This analysis is not an actual quotation from any source."},
        "fix":"Use a literal excerpt to support this finding."
    }]})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn logical_candidate_quotes_with_json_escapes_are_admitted_and_replayed_exactly() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let before = canonical(dir.path());
    let mut value = draft(dir.path());
    let quote = "with Rust overflow checks disabled (`RUSTFLAGS=\"-C overflow-checks=off\"`)";
    value["test_intentions"][0]["given"] = format!("Two integers {quote}.").into();
    assert!(
        value["test_intentions"][0]["given"]
            .as_str()
            .unwrap()
            .contains(quote)
    );
    assert!(
        !value.to_string().contains(quote),
        "the serialized and logical quotation really differ"
    );
    let finding = json!({"lens":"faithfulness","findings":[{"severity":"minor","claim":"Name the exact invocation for this mode.","evidence":{"kind":"excerpt","doc":"feature LLD proposal","excerpt":quote},"fix":"Keep the condition and name its invocation."}]});
    let mut calls = vec![call("feature-designer", &value), call("reviewer", &finding)];
    calls.extend(critics().into_iter().skip(1));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(limited_client(
        &server,
        dir.path(),
        32768,
        1,
    ))));
    let Outcome::FeatureDesignProposed {
        path,
        run_id,
        hash,
        reviewed,
        ..
    } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("feature draft")
    };
    let proposal: FeatureProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert!(reviewed, "{:?}", proposal.ledger.notes);
    assert_eq!(
        server.requests().len(),
        6,
        "valid literal evidence must not consume output retries"
    );
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
    let record = &proposal.ledger.attempts[0].findings[0];
    assert_eq!(record.severity, qboot_core::review::Severity::Minor);
    assert!(matches!(
        record.verdict,
        qboot_core::evidence::Verdict::Verified
    ));
    assert_eq!(
        proposal.ledger.attempts[0].feature_critics[0].response_json,
        finding.to_string()
    );
    assert_eq!(canonical(dir.path()), before);
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    packet
        .retained_draft(&run_id, &hash)
        .unwrap()
        .require_current()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn logical_source_quotes_support_contradictions_and_retained_replay() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let source = "Use the \"cargo test\" invocation and preserve café.";
    fs::write(dir.path().join("CONVENTIONS.md"), source).unwrap();
    let before = canonical(dir.path());
    let mut value = draft(dir.path());
    let statement = "The proposed invocation is still undecided.";
    value["summary"] = statement.into();
    let finding = json!({"lens":"faithfulness","findings":[{"severity":"minor","claim":"Use the recorded invocation as guidance.","evidence":{"kind":"contradiction","excerpt":statement,"against":source},"fix":"Preserve the observed invocation and its terminology."}]});
    let mut calls = vec![call("feature-designer", &value), call("reviewer", &finding)];
    calls.extend(critics().into_iter().skip(1));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(limited_client(
        &server,
        dir.path(),
        32768,
        1,
    ))));
    let Outcome::FeatureDesignProposed {
        run_id,
        hash,
        path,
        reviewed,
        ..
    } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("feature draft")
    };
    let proposal: FeatureProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert!(reviewed, "{:?}", proposal.ledger.notes);
    assert_eq!(server.requests().len(), 6);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
    assert_eq!(
        proposal.ledger.attempts[0].feature_critics[0].response_json,
        finding.to_string()
    );
    assert_eq!(canonical(dir.path()), before);
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    packet
        .retained_draft(&run_id, &hash)
        .unwrap()
        .require_current()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_feature_critic_evidence_retries_the_same_unit_before_acceptance() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let before = canonical(dir.path());
    let value = draft(dir.path());
    let mut calls = vec![
        call("feature-designer", &value),
        call("reviewer", &invalid_evidence(&value)),
    ];
    calls.extend(critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(limited_client(
        &server,
        dir.path(),
        32_768,
        1,
    ))));
    let Outcome::FeatureDesignProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("private draft")
    };
    assert!(reviewed);
    let proposal: FeatureProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(proposal.candidate, Some(value));
    assert_eq!(
        proposal.ledger.attempts.len(),
        1,
        "evidence repair must not invoke the author repairer"
    );
    let logs = review_logs(dir.path());
    let faithful = logs
        .iter()
        .find(|v| v["parsed"]["lens"] == "faithfulness")
        .unwrap();
    assert_eq!(
        faithful["attempts"].as_array().unwrap().len(),
        2,
        "invalid evidence must retry its own critic unit"
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 7);
    assert_eq!(
        requests[1].body["messages"][0],
        requests[2].body["messages"][0]
    );
    assert!(
        requests[2]
            .body
            .to_string()
            .contains("/findings/0/evidence")
    );
    assert!(requests.iter().all(|r| r.role != "repairer"));
    assert_eq!(before, canonical(dir.path()));
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exhausted_feature_critic_evidence_stops_unreviewed_without_author_repair() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let before = canonical(dir.path());
    let value = draft(dir.path());
    let invalid = invalid_evidence(&value);
    let server = MockServer::start(Scenario::new(vec![
        call("feature-designer", &value),
        call("reviewer", &invalid),
        call("reviewer", &invalid),
    ]))
    .await
    .unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(limited_client(
        &server,
        dir.path(),
        32_768,
        1,
    ))));
    let Outcome::FeatureDesignProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("private draft")
    };
    assert!(!reviewed);
    let saved: FeatureProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(saved.candidate, Some(value));
    assert_eq!(
        saved.ledger.status,
        qboot_core::review::ReviewStatus::NeedsHuman
    );
    assert_eq!(
        saved.ledger.stop,
        Some(qboot_core::review::StopReason::ModelFailure)
    );
    assert_eq!(saved.ledger.attempts.len(), 1);
    assert!(!saved.ledger.attempts[0].passed);
    assert!(
        saved.ledger.attempts[0].lenses.is_empty(),
        "an exhausted first critic must not claim all five lenses completed"
    );
    assert_eq!(server.requests().len(), 3);
    let logs = review_logs(dir.path());
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["attempts"].as_array().unwrap().len(), 2);
    assert!(logs[0]["parsed"].is_null());
    assert_eq!(before, canonical(dir.path()));
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}
fn canonical(root: &Path) -> BTreeMap<String, Vec<u8>> {
    [
        qboot_core::project::STATE,
        qboot_core::project::IDS,
        "qboot.toml",
        "docs/requirements.toml",
        "docs/architecture.md",
        "backlog/backlog.toml",
        "backlog/stories/STORY-001.md",
        "src/lib.rs",
    ]
    .iter()
    .map(|p| ((*p).into(), fs::read(root.join(p)).unwrap()))
    .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn valid_negative_feature_review_is_admitted_and_stops_for_its_operator_question() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let value = draft(dir.path());
    let mut reviews = critics();
    reviews[0] = call(
        "reviewer",
        &json!({"lens":"faithfulness","findings":[{
            "severity":"blocking","claim":"The integration caller needs an operator decision.",
            "evidence":{"kind":"excerpt","doc":"artifact","excerpt":value["summary"]},
            "question_for_user":{"question":"Who calls the library?","why":"The caller determines the integration boundary.","recommendation_reason":"A web service suits shared access.","proposed_default":"Web service","options":["Web service","Command-line client"]}
        }]}),
    );
    let mut calls = vec![call("feature-designer", &value)];
    calls.extend(reviews);
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(limited_client(
        &server,
        dir.path(),
        32_768,
        1,
    ))));
    let Outcome::FeatureDesignProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("private draft")
    };
    assert!(!reviewed);
    let saved: FeatureProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(saved.candidate, Some(value));
    assert_eq!(
        saved.ledger.stop,
        Some(qboot_core::review::StopReason::OperatorDecision)
    );
    let finding = &saved.ledger.attempts[0].findings[0];
    assert_eq!(finding.severity, qboot_core::review::Severity::Blocking);
    assert_eq!(finding.verdict, qboot_core::evidence::Verdict::Verified);
    let logs = review_logs(dir.path());
    let faithful = logs
        .iter()
        .find(|v| v["parsed"]["lens"] == "faithfulness")
        .unwrap();
    assert_eq!(
        faithful["attempts"].as_array().unwrap().len(),
        1,
        "valid negative findings must not be retried until pass"
    );
    assert_eq!(server.requests().len(), 6);
    assert!(server.requests().iter().all(|r| r.role != "repairer"));
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn engine_reviews_and_saves_one_private_draft_without_changing_approved_files() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let before = canonical(dir.path());
    let value = draft(dir.path());
    let mut calls = vec![call("feature-designer", &value)];
    calls.extend(critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
    let Outcome::FeatureDesignProposed {
        path,
        hash,
        reviewed,
        run_id,
        ..
    } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected a private feature draft")
    };
    assert!(reviewed);
    let bytes = fs::read(dir.path().join(&path)).unwrap();
    assert_eq!(hash, qboot_core::hash::sha256_hex(&bytes));
    let saved: FeatureProposal = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved.candidate, Some(value));
    assert_eq!(saved.ledger.attempts.len(), 1);
    assert_eq!(saved.ledger.attempts[0].lenses.len(), 5);
    let project = Project::load(dir.path()).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    let retained = packet.retained_draft(&run_id, &hash).unwrap();
    assert_eq!(retained.proposal().candidate, saved.candidate);
    assert_eq!(retained.path(), path);
    retained.require_current().unwrap();
    assert_eq!(fs::read(dir.path().join(&path)).unwrap(), bytes);
    let recorded: Value = serde_json::from_slice(&bytes).unwrap();
    let units = recorded["ledger"]["attempts"][0]["featureCritics"]
        .as_array()
        .unwrap_or_else(|| {
            panic!("every whole-design critic, including a pass, needs its retained response")
        });
    assert_eq!(units.len(), 5);
    let logs = review_logs(dir.path());
    let mut ids = std::collections::BTreeSet::new();
    for (unit, lens) in units.iter().zip([
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]) {
        assert_eq!(unit["lens"], lens);
        assert_eq!(unit["artifactHash"], saved.ledger.attempts[0].artifact_hash);
        assert!(ids.insert(unit["callId"].as_str().unwrap()));
        let response: Value = serde_json::from_str(unit["responseJson"].as_str().unwrap()).unwrap();
        let actual = logs
            .iter()
            .find(|log| log["call_id"] == unit["callId"])
            .unwrap_or_else(|| panic!("the retained critic must refer to its actual model call"));
        assert_eq!(response, actual["parsed"]);
        assert_eq!(
            unit["responseHash"],
            qboot_core::review::artifact_hash(&response)
        );
        assert_eq!(
            unit["schemaHash"],
            qboot_core::review::artifact_hash(
                SchemaStore::builtin()
                    .unwrap()
                    .bundled("review_findings")
                    .unwrap()
            )
        );
    }
    assert!(packet.retained_draft(&run_id, &"0".repeat(64)).is_err());
    for change in [
        "missing critic",
        "critic order",
        "input binding",
        "candidate binding",
        "reused call",
        "schema",
        "rehash false quote",
        "hidden blocker",
        "blockers",
        "unfinished",
        "packet",
        "metadata",
    ] {
        let mut forged: FeatureProposal = serde_json::from_slice(&bytes).unwrap();
        let last = &mut forged.ledger.attempts[0];
        match change {
            "missing critic" => {
                last.feature_critics.pop();
            }
            "critic order" => last.feature_critics.swap(0, 1),
            "input binding" => last.feature_critics[0].inputs_hash = "0".repeat(64),
            "candidate binding" => last.feature_critics[0].artifact_hash = "0".repeat(64),
            "reused call" => {
                last.feature_critics[1].call_id = last.feature_critics[0].call_id.clone()
            }
            "schema" => last.feature_critics[0].schema_hash = "0".repeat(64),
            "rehash false quote" | "hidden blocker" => {
                let excerpt = if change == "hidden blocker" {
                    saved.candidate.as_ref().unwrap()["summary"]
                        .as_str()
                        .unwrap()
                } else {
                    "A fabricated quotation from a source that never said this."
                };
                let response = json!({"lens":"faithfulness","findings":[{"severity":if change=="hidden blocker" {"blocking"} else {"minor"},"claim":"The boundary needs attention.","evidence":{"kind":"excerpt","doc":"artifact","excerpt":excerpt},"fix":"Clarify this boundary."}]});
                last.feature_critics[0].response_json = response.to_string();
                last.feature_critics[0].response_hash =
                    qboot_core::review::artifact_hash(&response);
            }
            "blockers" => forged.blockers.clear(),
            "unfinished" => forged.ledger.finished_at = None,
            "packet" => forged.packet["project_name"] = "An unrelated project".into(),
            "metadata" => {
                forged
                    .ledger
                    .metadata_inputs
                    .remove(packet.metadata_inputs().keys().next().unwrap());
            }
            _ => unreachable!(),
        }
        let altered = serde_json::to_vec_pretty(&forged).unwrap();
        fs::write(dir.path().join(&path), &altered).unwrap();
        let hash = qboot_core::hash::sha256_hex(&altered);
        assert!(
            retained.require_current().is_err(),
            "the old handle must retain its original file version: {change}"
        );
        assert!(
            packet.retained_draft(&run_id, &hash).is_err(),
            "a rehashed status label cannot supply missing review evidence: {change}"
        );
        assert_eq!(
            fs::read(dir.path().join(&path)).unwrap(),
            altered,
            "inspection must not repair its subject"
        );
        fs::write(dir.path().join(&path), &bytes).unwrap();
    }
    retained.require_current().unwrap();
    assert_eq!(
        server.requests().len(),
        6,
        "resolving and rejecting retained drafts never calls the model"
    );
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let private = dir.path().join(&path);
        fs::set_permissions(&private, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(retained.require_current().is_err());
        assert!(packet.retained_draft(&run_id, &hash).is_err());
        fs::set_permissions(&private, fs::Permissions::from_mode(0o600)).unwrap();
        let outside = tempfile::tempdir().unwrap();
        let original = outside.path().join("original-draft.json");
        fs::write(&original, &bytes).unwrap();
        fs::set_permissions(&original, fs::Permissions::from_mode(0o600)).unwrap();
        fs::remove_file(&private).unwrap();
        symlink(&original, &private).unwrap();
        assert!(
            packet.retained_draft(&run_id, &hash).is_err(),
            "a source hash cannot authorize following an outside link"
        );
        assert_eq!(fs::read(&original).unwrap(), bytes);
        fs::remove_file(&private).unwrap();
        fs::write(&private, &bytes).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o600)).unwrap();
    }
    retained.require_current().unwrap();
    assert!(!saved.blockers.is_empty());
    assert_eq!(saved.packet["protocol"], "qboot-feature-design-inputs-v1");
    assert_eq!(before, canonical(dir.path()));
    assert!(!dir.path().join("sprints").exists());
    assert!(!dir.path().join(".git").exists());
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
    assert_eq!(
        server.requests().last().unwrap().body["response_format"]["json_schema"]["name"],
        "review_findings",
        "a draft with no questions still needs whole-LLD prose review"
    );
    drop(engine);
    let reopened = Engine::open(dir.path(), true).unwrap();
    assert_eq!(
        saved.ledger.frozen_inputs.as_ref().unwrap(),
        &qboot_core::execution::StageInputs::capture(&Project::load(reopened.root()).unwrap())
            .unwrap()
    );
    assert_eq!(fs::read(dir.path().join(path)).unwrap(), bytes);
}

#[test]
fn draft_checks_bind_exact_acs_source_versions_quotes_and_framed_questions() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let project = Project::load(dir.path()).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    let valid = draft(dir.path());
    assert!(packet.check_draft(&valid).is_empty());
    for change in [
        "story",
        "ac",
        "trace",
        "hash",
        "quote",
        "basis",
        "path",
        "duplicate test",
        "question",
    ] {
        let mut value = valid.clone();
        match change {
            "story" => value["story_id"] = "STORY-002".into(),
            "ac" => value["test_intentions"][0]["covers"] = json!(["AC2"]),
            "trace" => value["behaviour"][0]["traces"] = json!(["R-CON-999"]),
            "hash" => value["citations"][0]["sha256"] = "f".repeat(64).into(),
            "quote" => value["citations"][0]["quote"] = "Invented owner intent".into(),
            "basis" => value["citations"][0]["basis"] = "observed".into(),
            "path" => value["citations"][0]["path"] = "docs/reference/unapproved.md".into(),
            "duplicate test" => {
                let t = value["test_intentions"][0].clone();
                value["test_intentions"].as_array_mut().unwrap().push(t);
            }
            "question" => {
                value["questions"] = json!([{"question":"What should happen?","why":"This changes behaviour.","recommendation_reason":"Keep the approved scope.","proposed_default":"An unoffered answer","options":["Keep the current scope","Change the scope"]}])
            }
            _ => unreachable!(),
        }
        assert!(!packet.check_draft(&value).is_empty(), "{change}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_outside_edit_during_the_author_call_cannot_publish_a_draft() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let target = dir.path().join("src/lib.rs");
    let author = call("feature-designer", &draft(dir.path()))
        .before_reply(move || fs::write(&target, "// outside edit\n").unwrap());
    let server = MockServer::start(Scenario::new(vec![author]))
        .await
        .unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
    assert!(
        engine
            .run(Command::ProposeFeatureDesign {
                story: "STORY-001".into()
            })
            .await
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        "// outside edit\n"
    );
    assert!(!dir.path().join(".qboot/features").exists());
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_traces_repair_before_critique_and_exhausted_repairs_remain_unreviewed() {
    for repaired in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let before = canonical(dir.path());
        let good = draft(dir.path());
        let mut bad = good.clone();
        bad["behaviour"][0]["traces"] = json!(["R-CON-999"]);
        let mut calls = vec![
            call("feature-designer", &bad),
            call("repairer", if repaired { &good } else { &bad }),
        ];
        if repaired {
            calls.extend(critics());
        }
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
        let Outcome::FeatureDesignProposed { path, reviewed, .. } = engine
            .run(Command::ProposeFeatureDesign {
                story: "STORY-001".into(),
            })
            .await
            .unwrap()
        else {
            panic!("expected retained private review")
        };
        assert_eq!(reviewed, repaired);
        let record: FeatureProposal =
            serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
        assert_eq!(record.ledger.attempts.len(), 2);
        assert!(!record.ledger.attempts[0].passed);
        assert!(record.ledger.attempts[0].lenses.is_empty());
        assert_eq!(before, canonical(dir.path()));
        let requests = server.requests();
        assert!(
            requests[1]
                .body
                .to_string()
                .contains("qboot-feature-design-inputs-v1")
        );
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert_eq!(server.remaining(), 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_only_or_over_budget_proposals_make_no_model_requests() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let server = MockServer::start(Scenario::new(vec![])).await.unwrap();
    for read_only in [true, false] {
        let engine = Engine::open(dir.path(), read_only).unwrap();
        engine.set_model(Some(Arc::new(client(&server, dir.path(), 1000))));
        assert!(
            engine
                .run(Command::ProposeFeatureDesign {
                    story: "STORY-001".into()
                })
                .await
                .is_err()
        );
    }
    assert!(server.requests().is_empty());
    assert!(!dir.path().join(".qboot/features").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_prompts_cannot_omit_the_packet_and_all_roles_receive_the_story_parameter() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let prompts = dir.path().join(".qboot/prompts");
    fs::create_dir_all(&prompts).unwrap();
    fs::write(prompts.join("feature-designer.md"), "+++\nrole='feature-designer'\nschema='feature_design'\nmax_tokens=6000\n+++\nDraft carefully.\n=== TASK ===\nStory {{story_id}}.\n").unwrap();
    fs::write(prompts.join("repairer.md"), "+++\nrole='repairer'\nschema='@artifact'\n[[slot]]\nname='Failures'\nsource='review:digest'\npriority=1\n+++\nRepair carefully.\n=== TASK ===\nStory {{story_id}}.\n").unwrap();
    fs::write(prompts.join("reviewer.md"), "+++\nrole='reviewer'\nschema='review_findings'\n+++\nReview carefully through {{lens}}. {{lens_instructions}}\n=== TASK ===\nStory {{story_id}}.\n").unwrap();
    let good = draft(dir.path());
    let mut bad = good.clone();
    bad["behaviour"][0]["traces"] = json!(["R-CON-999"]);
    let mut calls = vec![call("feature-designer", &bad), call("repairer", &good)];
    calls.extend(critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
    assert!(matches!(
        engine
            .run(Command::ProposeFeatureDesign {
                story: "STORY-001".into()
            })
            .await
            .unwrap(),
        Outcome::FeatureDesignProposed { reviewed: true, .. }
    ));
    for request in server.requests() {
        let messages = request.body["messages"].as_array().unwrap();
        if request.role != "feature-designer" {
            assert!(
                messages.iter().any(|m| m["content"]
                    .as_str()
                    .is_some_and(|s| s.contains(good["summary"].as_str().unwrap()))),
                "{} lost the actual candidate",
                request.role
            );
        }
        assert!(
            messages.iter().any(|m| m["content"]
                .as_str()
                .is_some_and(|s| s.contains("qboot-feature-design-inputs-v1"))),
            "{} lost its packet",
            request.role
        );
        assert!(
            messages.iter().any(|m| m["content"]
                .as_str()
                .is_some_and(|s| s.contains("Story STORY-001."))),
            "{} lost its story parameter",
            request.role
        );
    }
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reviewed_questions_and_upstream_changes_remain_unanswered_proposals() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let before = canonical(dir.path());
    let mut value = draft(dir.path());
    value["questions"] = json!([{"question":"Who calls the library?","why":"The caller determines the integration boundary.","recommendation_reason":"A web service suits shared access if that is needed.","proposed_default":"Web service","options":["Web service","Command-line client"]}]);
    value["upstream_changes"] = json!([{"path":"docs/architecture.md","change":"Document the caller once the operator chooses it.","why":"The current story does not name a caller."}]);
    let mut calls = vec![call("feature-designer", &value)];
    let mut reviews = critics();
    reviews.push(call("reviewer",&json!({"lens":"prose","findings":[],"question_checks":[{
        "question_path":"/questions/0","primary_axis":"Who calls the library?",
        "options":[{"index":0,"primary_answer":["Web service"],"extra_commitments":[]},{"index":1,"primary_answer":["Command-line client"],"extra_commitments":[]}],
        "ruling":"pass","explanation":"The options name distinct callers."
    }]})));
    calls.extend(reviews);
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
    let Outcome::FeatureDesignProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("private draft")
    };
    assert!(reviewed);
    let proposal: FeatureProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(proposal.candidate, Some(value));
    assert!(
        proposal
            .blockers
            .iter()
            .any(|s| s.contains("operator questions"))
    );
    assert!(
        proposal
            .blockers
            .iter()
            .any(|s| s.contains("upstream changes"))
    );
    assert_eq!(proposal.ledger.attempts[0].question_assessments.len(), 1);
    assert_eq!(before, canonical(dir.path()));
    assert!(
        Project::load(dir.path())
            .unwrap()
            .questions
            .items
            .is_empty()
    );
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn late_edits_during_repair_or_final_critique_cannot_save_an_accepted_proposal() {
    for boundary in ["repair", "critique"] {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let good = draft(dir.path());
        let target = dir.path().join(".qboot/guards/registry.toml");
        let edit = move || {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, "# outside guard policy\n").unwrap();
        };
        let mut calls;
        if boundary == "repair" {
            let mut bad = good.clone();
            bad["behaviour"][0]["traces"] = json!(["R-CON-999"]);
            calls = vec![
                call("feature-designer", &bad),
                call("repairer", &good).before_reply(edit),
            ];
        } else {
            calls = vec![call("feature-designer", &good)];
            let mut reviews = critics();
            let last = reviews.pop().unwrap().before_reply(edit);
            reviews.push(last);
            calls.extend(reviews);
        }
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
        assert!(
            engine
                .run(Command::ProposeFeatureDesign {
                    story: "STORY-001".into()
                })
                .await
                .is_err(),
            "{boundary}"
        );
        assert!(!dir.path().join(".qboot/features").exists());
        assert_eq!(
            fs::read_to_string(dir.path().join(".qboot/guards/registry.toml")).unwrap(),
            "# outside guard policy\n"
        );
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert_eq!(server.remaining(), 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_draft_question_has_its_own_review_unit_and_original_pointer() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let mut value = draft(dir.path());
    value["questions"] = json!([
        {"question":"Who calls the library?","why":"This determines the caller.","recommendation_reason":"The web service supports shared access.","proposed_default":"Web service","options":["Web service","Command-line client"]},
        {"question":"Which delivery mode is needed?","why":"This determines packaging.","recommendation_reason":"A library keeps the approved callable interface.","proposed_default":"Library only","options":["Standalone app","Library only"]}
    ]);
    let mut calls = vec![call("feature-designer", &value)];
    calls.extend(critics());
    for n in 0..2 {
        let q = &value["questions"][n];
        calls.push(call("reviewer",&json!({"lens":"prose","findings":[],"question_checks":[{
            "question_path":format!("/questions/{n}"),"primary_axis":q["question"],
            "options":[{"index":0,"primary_answer":[q["options"][0]],"extra_commitments":[]},{"index":1,"primary_answer":[q["options"][1]],"extra_commitments":[]}],
            "ruling":"pass","explanation":"These are distinct answers to this question."
        }]})));
    }
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(client(&server, dir.path(), 32_768))));
    let Outcome::FeatureDesignProposed {
        path,
        hash,
        run_id,
        reviewed,
        ..
    } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("private draft")
    };
    assert!(
        reviewed,
        "complete independent question units must be accepted without combining their replies"
    );
    let bytes = fs::read(dir.path().join(&path)).unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    let assessments = saved["ledger"]["attempts"][0]["questionAssessments"]
        .as_array()
        .unwrap();
    assert_eq!(assessments.len(), 2);
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12_000).unwrap();
    let retained = packet.retained_draft(&run_id, &hash).unwrap();
    assert!(
        retained
            .proposal()
            .blockers
            .iter()
            .any(|b| b.contains("Answer the proposed operator questions"))
    );
    for change in ["missing", "input", "pointer", "rehash projection"] {
        let mut forged: FeatureProposal = serde_json::from_slice(&bytes).unwrap();
        let records = &mut forged.ledger.attempts[0].question_assessments;
        match change {
            "missing" => {
                records.pop();
            }
            "input" => records[0].inputs_hash = "0".repeat(64),
            "pointer" => records[0].question_path = Some("/questions/1".into()),
            "rehash projection" => {
                let mut response: Value = serde_json::from_str(&records[0].response_json).unwrap();
                response["question_checks"][0]["primary_axis"] =
                    "Which unrelated extra policy should be added?".into();
                records[0].response_json = response.to_string();
                records[0].response_hash = qboot_core::review::artifact_hash(&response);
            }
            _ => unreachable!(),
        }
        let altered = serde_json::to_vec_pretty(&forged).unwrap();
        fs::write(dir.path().join(&path), &altered).unwrap();
        assert!(
            packet
                .retained_draft(&run_id, &qboot_core::hash::sha256_hex(&altered))
                .is_err(),
            "{change}"
        );
        assert_eq!(fs::read(dir.path().join(&path)).unwrap(), altered);
        fs::write(dir.path().join(&path), &bytes).unwrap();
    }
    retained.require_current().unwrap();
    for n in 0..2 {
        assert_eq!(assessments[n]["questionPath"], format!("/questions/{n}"));
        let request = &server.requests()[6 + n].body;
        let user = request["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "user")
            .map(|m| m["content"].as_str().unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(user.contains(value["questions"][n]["question"].as_str().unwrap()));
        assert!(
            !user.contains(value["questions"][1 - n]["question"].as_str().unwrap()),
            "unselected draft question leaked into the unit"
        );
        assert!(
            user.contains("qboot-feature-design-inputs-v1"),
            "required approved inputs must remain complete"
        );
    }
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}
