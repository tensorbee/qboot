//! Controlled classification of real Qwen design/task values; no Qwen success claim.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::{Command, Engine, Outcome},
    feature_design::ApprovedStory,
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::Arc};
fn call(role: &str, value: &Value) -> ScriptedCall {
    ScriptedCall::new(role, &value.to_string())
}
fn critics(role: &str) -> Vec<ScriptedCall> {
    [
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]
    .into_iter()
    .map(|lens| call(role, &json!({"lens":lens,"findings":[]})))
    .collect()
}
fn settled(root: &Path) {
    qboot_testkit::sprint0::write_project(root).unwrap();
    for name in ["docs/requirements.toml", "docs/requirements.md"] {
        let path = root.join(name);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path,text.replace("add returns the arithmetic sum of its two inputs.","add returns the arithmetic sum when it fits in i32; otherwise it follows the approved overflow-check policy.")).unwrap();
    }
    fs::create_dir_all(root.join("docs/contracts")).unwrap();
    fs::write(root.join("docs/contracts/arithmetic.md"),"<!-- qboot:doc layer=contracts version=1 -->\n# Arithmetic contract\n\n## Interface\n```rust\npub fn add(a: i32, b: i32) -> i32;\n```\n\n## Behaviour\nReturn the exact mathematical sum when it fits in i32. When the sum is outside that range, panic if Rust overflow checks are enabled and wrap if they are disabled. The function is stateless, performs no I/O and returns no error value. No additional public function is required. [R-CON-001]\n").unwrap();
    let path = root.join(qboot_core::project::STATE);
    let mut state =
        qboot_core::state::StateFile::parse("state", &fs::read_to_string(&path).unwrap()).unwrap();
    let members = qboot_core::hash::layer_artifacts(root, qboot_core::Layer::Contracts);
    let (hash, per) = qboot_core::hash::approval_hash(root, &members).unwrap();
    let record = state.get_mut(qboot_core::Layer::Contracts);
    record.artifacts = members;
    record.artifact_hashes = per;
    record.approved_hash = Some(hash);
    fs::write(path, state.write()).unwrap();
    for name in ["skills", "guards"] {
        fs::create_dir_all(root.join(format!(".qboot/{name}"))).unwrap();
        fs::write(
            root.join(format!(".qboot/{name}/registry.toml")),
            format!("version=1\n{name}=[]\n"),
        )
        .unwrap();
    }
}

fn input_fixture() -> Value {
    let data: Value = serde_json::from_str(include_str!(
        "../../qboot-testkit/fixtures/feature_tasks/qwen-assurance-classification-inputs.json"
    ))
    .unwrap();
    for key in ["design", "tasks"] {
        assert_eq!(
            qboot_core::review::artifact_hash(&data[key]),
            data["provenance"][key]["value_sha256"]
        );
    }
    data
}
fn expected_classifications() -> Value {
    let data = input_fixture();
    let citation = data["design"]["citations"][0].clone();
    json!({"story_id":"STORY-001","surfaces":[
        {"task_key":"tmp:001","path":"src/lib.rs","domains":["quality"],"traces":["R-CON-001"],"reason":"This pure arithmetic surface must preserve the approved contract.","question_refs":[],"citations":[citation.clone()]},
        {"task_key":"tmp:001","path":"tests/arithmetic.rs","domains":["quality"],"traces":["R-CON-001"],"reason":"This test surface checks the approved arithmetic behaviour.","question_refs":[],"citations":[citation]}
    ],"questions":[]})
}
fn classification_critics() -> Vec<ScriptedCall> {
    ["faithfulness", "gaps", "scope", "testability", "prose"]
        .iter()
        .map(|lens| {
            call(
                "assurance-classification-reviewer",
                &json!({"lens":lens,"findings":[]}),
            )
        })
        .collect()
}
struct Fixture {
    dir: tempfile::TempDir,
    engine: Engine,
    server: MockServer,
    design_run: String,
    design_hash: String,
    tasks_run: String,
    tasks_hash: String,
    expected: Value,
    state: Vec<u8>,
    ids: Vec<u8>,
}
async fn fixture(
    setup: impl FnOnce(&Path),
    extra: impl FnOnce(&Path, Value) -> Vec<ScriptedCall>,
) -> Fixture {
    let data = input_fixture();
    let dir = tempfile::tempdir().unwrap();
    settled(dir.path());
    setup(dir.path());
    let expected = expected_classifications();
    let mut calls = vec![call("feature-designer", &data["design"])];
    calls.extend(critics("reviewer"));
    calls.push(call("feature-task-planner", &data["tasks"]));
    calls.extend(critics("feature-task-reviewer"));
    calls.extend(extra(dir.path(), expected.clone()));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                context_tokens: 32768,
                max_retries: 1,
                ..Default::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap()
        .with_log_dir(dir.path().join(".qboot/log/calls")),
    )));
    let Outcome::FeatureDesignProposed {
        run_id: design_run,
        hash: design_hash,
        reviewed: true,
        ..
    } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("reviewed design")
    };
    let Outcome::FeatureTasksProposed {
        run_id: tasks_run,
        hash: tasks_hash,
        reviewed: true,
        ..
    } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: design_run.clone(),
            design_hash: design_hash.clone(),
        })
        .await
        .unwrap()
    else {
        panic!("reviewed tasks")
    };
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    Fixture {
        dir,
        engine,
        server,
        design_run,
        design_hash,
        tasks_run,
        tasks_hash,
        expected,
        state,
        ids,
    }
}
impl Fixture {
    async fn classify(&self) -> Result<Value, qboot_core::error::CoreError> {
        Ok(serde_json::to_value(
            self.engine
                .run(Command::ProposeFeatureAssuranceClassifications {
                    story: "STORY-001".into(),
                    design_run_id: self.design_run.clone(),
                    design_hash: self.design_hash.clone(),
                    tasks_run_id: self.tasks_run.clone(),
                    tasks_hash: self.tasks_hash.clone(),
                })
                .await?,
        )
        .unwrap())
    }
    fn record(&self, outcome: &Value) -> Value {
        serde_json::from_slice(
            &fs::read(self.dir.path().join(outcome["path"].as_str().unwrap())).unwrap(),
        )
        .unwrap()
    }
    fn unchanged(&self) {
        assert_eq!(
            fs::read(self.dir.path().join(".qboot/state.toml")).unwrap(),
            self.state
        );
        assert_eq!(
            fs::read(self.dir.path().join(".qboot/ids.toml")).unwrap(),
            self.ids
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface() {
    let Fixture {
        dir,
        engine,
        server,
        design_run,
        design_hash,
        tasks_run,
        tasks_hash,
        expected,
        ..
    } = fixture(
        |_| {},
        |_, expected| {
            let mut calls = vec![call("assurance-classifier", &expected)];
            calls.extend(classification_critics());
            calls
        },
    )
    .await;
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet.retained_draft(&design_run, &design_hash).unwrap();
    let tasks = design.retained_tasks(&tasks_run, &tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let original = inputs.body().clone();
    let model_inputs = inputs.model_inputs().unwrap();
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    // Runtime red on an unsupported typed command, not an API compile failure.
    let command: Command=serde_json::from_value(json!({"type":"propose_feature_assurance_classifications","story":"STORY-001","designRunId":design_run,"designHash":design_hash,"tasksRunId":tasks_run,"tasksHash":tasks_hash})).expect("the Engine must support the smaller classification unit");
    let outcome = serde_json::to_value(engine.run(command).await.unwrap()).unwrap();
    assert_eq!(
        outcome["type"],
        "feature_assurance_classifications_proposed"
    );
    let path = outcome["path"].as_str().unwrap();
    let bytes = fs::read(dir.path().join(path)).unwrap();
    assert_eq!(outcome["hash"], qboot_core::hash::sha256_hex(&bytes));
    let record: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        outcome["reviewed"],
        true,
        "{}; mock failures: {:?}",
        record["ledger"]["notes"],
        server.failures()
    );
    assert_eq!(record["inputs"], original);
    assert_eq!(record["model_inputs"], model_inputs);
    assert_eq!(record["candidate"], expected);
    for fault in [
        "missing_surface",
        "duplicate_surface",
        "foreign_path",
        "foreign_task",
        "trace",
        "quote",
        "hash",
        "basis",
        "unknown_without_question",
        "question_ref",
    ] {
        let mut bad = expected.clone();
        match fault {
            "missing_surface" => {
                bad["surfaces"].as_array_mut().unwrap().pop();
            }
            "duplicate_surface" => bad["surfaces"][1] = bad["surfaces"][0].clone(),
            "foreign_path" => bad["surfaces"][0]["path"] = "outside.rs".into(),
            "foreign_task" => bad["surfaces"][0]["task_key"] = "tmp:foreign".into(),
            "trace" => bad["surfaces"][0]["traces"] = json!(["R-CON-999"]),
            "quote" => {
                bad["surfaces"][0]["citations"][0]["quote"] = "An invented source clause.".into()
            }
            "hash" => bad["surfaces"][0]["citations"][0]["sha256"] = "0".repeat(64).into(),
            "basis" => bad["surfaces"][0]["citations"][0]["basis"] = "observed".into(),
            "unknown_without_question" => bad["surfaces"][0]["domains"] = json!(["unknown"]),
            "question_ref" => bad["surfaces"][0]["question_refs"] = json!([0]),
            _ => unreachable!(),
        }
        assert!(!inputs.check_classifications(&bad).is_empty(), "{fault}");
    }
    let classification_run = outcome["runId"].as_str().unwrap();
    let classification_hash = outcome["hash"].as_str().unwrap();
    let held = inputs
        .retained_classifications(classification_run, classification_hash)
        .unwrap();
    assert_eq!(held.path(), path);
    assert_eq!(held.hash(), classification_hash);
    held.require_current().unwrap();
    let private_path = dir.path().join(path);
    let mode = fs::metadata(&private_path).unwrap().permissions().mode() & 0o7777;
    fs::set_permissions(&private_path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(held.require_current().is_err());
    assert!(
        inputs
            .retained_classifications(classification_run, classification_hash)
            .is_err()
    );
    assert_eq!(fs::read(&private_path).unwrap(), bytes);
    fs::set_permissions(&private_path, fs::Permissions::from_mode(mode)).unwrap();
    held.require_current().unwrap();
    for fault in [
        "parent",
        "inputs",
        "model_inputs",
        "missing_critic",
        "critic_schema",
        "author_role",
        "attempt_role",
        "blockers",
        "unfinished",
        "author_call_empty",
        "accepted_regrade",
    ] {
        let mut changed = record.clone();
        match fault {
            "parent" => changed["task_hash"] = "0".repeat(64).into(),
            "inputs" => changed["inputs"]["design"]["summary"] = "An outside source change.".into(),
            "model_inputs" => {
                changed["model_inputs"]["design"]["summary"] = "A substituted model input.".into()
            }
            "missing_critic" => changed["ledger"]["attempts"][0]["featureCritics"]
                .as_array_mut()
                .unwrap()
                .clear(),
            "critic_schema" => {
                changed["ledger"]["attempts"][0]["featureCritics"][0]["schemaHash"] =
                    qboot_core::review::artifact_hash(
                        SchemaStore::builtin()
                            .unwrap()
                            .bundled("review_findings")
                            .unwrap(),
                    )
                    .into()
            }
            "author_role" => changed["ledger"]["authorRole"] = "assurance-planner".into(),
            "attempt_role" => {
                changed["ledger"]["attempts"][0]["role"] = "assurance-repairer".into()
            }
            "blockers" => changed["blockers"] = json!([]),
            "unfinished" => changed["ledger"]["finishedAt"] = Value::Null,
            "author_call_empty" => changed["ledger"]["attempts"][0]["callId"] = "".into(),
            "accepted_regrade" => {
                let mut repeated = changed["ledger"]["attempts"][0].clone();
                repeated["role"] = "assurance-classification-repairer".into();
                repeated["callId"] = "forged-repair".into();
                repeated["n"] = 2.into();
                changed["ledger"]["attempts"]
                    .as_array_mut()
                    .unwrap()
                    .push(repeated);
            }
            _ => unreachable!(),
        }
        // Preserve the actual record's canonical struct-field order. A rejection
        // must not be explained only by reserializing a sorted JSON object.
        let typed: qboot_core::feature_design::AssuranceClassificationProposal =
            serde_json::from_value(changed).unwrap();
        let changed = serde_json::to_vec_pretty(&typed).unwrap();
        fs::write(dir.path().join(path), &changed).unwrap();
        assert!(held.require_current().is_err(), "held handle: {fault}");
        assert!(
            inputs
                .retained_classifications(
                    classification_run,
                    &qboot_core::hash::sha256_hex(&changed)
                )
                .is_err(),
            "rehashed record: {fault}"
        );
        assert_eq!(
            fs::read(dir.path().join(path)).unwrap(),
            changed,
            "inspection must not repair {fault}"
        );
        fs::write(dir.path().join(path), &bytes).unwrap();
        held.require_current().unwrap();
    }
    assert_eq!(record["ledger"]["kind"], "feature_assurance_classification");
    assert_eq!(
        record["ledger"]["attempts"][0]["featureCritics"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert!(!record["blockers"].as_array().unwrap().is_empty());
    assert_eq!(server.requests().len(), 18);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    for request in &server.requests()[12..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
        let text = request.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains(&model_inputs.to_string()),
            "all original normative inputs, not selected excerpts"
        );
    }
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    assert!(!dir.path().join("sprints/sprint-1").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_custom_classification_reviewer_cannot_omit_the_required_lens_instructions() {
    let f=fixture(|root| {
        fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        fs::write(root.join(".qboot/prompts/assurance-classification-reviewer.md"),"+++\nrole='assurance-classification-reviewer'\nschema='feature_assurance_findings'\nmax_tokens=2500\n+++\nReview this draft.\n=== TASK ===\nReturn findings.\n").unwrap();
    },|_,expected| {
        let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());calls
    }).await;
    let outcome = f.classify().await.unwrap();
    let record = f.record(&outcome);
    assert_eq!(outcome["reviewed"], true, "{}", record["ledger"]["notes"]);
    for (request, lens) in f.server.requests()[13..].iter().zip([
        "faithfulness",
        "gaps",
        "scope",
        "testability",
        "prose",
    ]) {
        let system = request.body["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains(&format!("Required classification lens: {lens}")),
            "missing engine-owned lens {lens}"
        );
    }
    assert_eq!(f.server.requests().len(), 18);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn classification_repairs_keep_the_complete_candidate_failures_and_history() {
    for custom in [false, true] {
        let f=fixture(|root| {
            if custom {
                fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
                fs::write(root.join(".qboot/prompts/assurance-classification-repairer.md"),"+++\nrole='assurance-classification-repairer'\nschema='feature_assurance_classification'\nmax_tokens=3000\n+++\nRepair the plan.\n=== TASK ===\nReturn corrected JSON.\n").unwrap();
            }
        },|_,expected| {
            let mut bad=expected.clone();bad["surfaces"].as_array_mut().unwrap().pop();
            let mut calls=vec![call("assurance-classifier",&bad),call("assurance-classification-repairer",&expected)];
            calls.extend(classification_critics());calls
        }).await;
        let outcome = f.classify().await.unwrap();
        let record = f.record(&outcome);
        assert_eq!(outcome["reviewed"], true, "{}", record["ledger"]["notes"]);
        assert_eq!(record["candidate"], f.expected);
        assert_eq!(record["ledger"]["attempts"].as_array().unwrap().len(), 2);
        assert_eq!(
            record["ledger"]["attempts"][1]["role"],
            "assurance-classification-repairer"
        );
        let mut bad = f.expected.clone();
        bad["surfaces"].as_array_mut().unwrap().pop();
        let text = f.server.requests()[13].body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains(&bad.to_string()));
        assert!(text.contains(&record["model_inputs"].to_string()));
        assert!(text.contains("Every planned write needs a classification"));
        assert!(text.contains("assurance-classifier (failed)"));
        assert_eq!(f.server.requests().len(), 19);
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty());
        for request in &f.server.requests()[12..] {
            assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
        }
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_classification_question_needs_a_complete_named_assessment_and_stays_unanswered() {
    let question = json!({"question":"Who will call the library?","why":"This determines how the library is connected.","options":["Another local program","A web service"],"proposed_default":"Another local program","recommendation_reason":"This fits the observed local library without adding a service."});
    let f=fixture(|_|{},|_,mut value| {
        value["surfaces"][0]["domains"]=json!(["unknown"]);value["surfaces"][0]["question_refs"]=json!([0]);value["questions"]=json!([question.clone()]);
        let mut calls=vec![call("assurance-classifier",&value)];calls.extend(classification_critics());
        let projection=json!({"question_checks":[{
            "question_path":"/questions/0","primary_axis":"Who will call the library?",
            "options":[{"index":0,"primary_answer":["Another local program"],"extra_commitments":[]},{"index":1,"primary_answer":["A web service"],"extra_commitments":[]}],
            "ruling":"pass","explanation":"The choices name distinct callers for one decision."
        }]});
        calls.push(call("assurance-question-projector",&projection));
        calls.push(call("assurance-classification-question-reviewer",&json!({"lens":"prose","findings":[]})));
        calls
    }).await;
    let outcome = f.classify().await.unwrap();
    let record = f.record(&outcome);
    assert_eq!(
        outcome["reviewed"], true,
        "{}; {}",
        record["ledger"]["stop"], record["ledger"]["notes"]
    );
    assert_eq!(record["candidate"]["questions"], json!([question]));
    let assessment = &record["ledger"]["attempts"][0]["questionAssessments"][0];
    let projection: Value =
        serde_json::from_str(assessment["responseJson"].as_str().unwrap()).unwrap();
    assert!(
        projection.get("findings").is_none(),
        "retain actual projection wire output, not a synthesized combined response"
    );
    assert_eq!(
        assessment["schemaHash"],
        qboot_core::review::artifact_hash(
            SchemaStore::builtin()
                .unwrap()
                .bundled("question_projection")
                .unwrap()
        )
    );
    assert_ne!(
        assessment["callId"],
        assessment["splitReview"]["prose"]["callId"]
    );
    assert_eq!(assessment["splitReview"]["prose"]["lens"], "prose");
    assert_eq!(
        record["ledger"]["attempts"][0]["questionAssessments"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(record["blockers"].as_array().unwrap().iter().any(|b| {
        b.as_str()
            .unwrap()
            .contains("Settle proposed operator questions")
    }));
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let held = inputs
        .retained_classifications(
            outcome["runId"].as_str().unwrap(),
            outcome["hash"].as_str().unwrap(),
        )
        .unwrap();
    held.require_current().unwrap();
    let path = f.dir.path().join(outcome["path"].as_str().unwrap());
    let original = fs::read(&path).unwrap();
    for fault in [
        "missing_prose",
        "projection_schema",
        "prose_schema",
        "wrong_pointer",
        "reused_call",
        "changed_projection",
        "legacy_downgrade",
    ] {
        let mut changed = record.clone();
        let root_critic = changed["ledger"]["attempts"][0]["featureCritics"][0]["callId"].clone();
        let q = &mut changed["ledger"]["attempts"][0]["questionAssessments"][0];
        match fault {
            "missing_prose" => q["splitReview"] = Value::Null,
            "projection_schema" => {
                q["schemaHash"] = qboot_core::review::artifact_hash(
                    SchemaStore::builtin()
                        .unwrap()
                        .bundled("question_assessment")
                        .unwrap(),
                )
                .into()
            }
            "prose_schema" => {
                q["splitReview"]["prose"]["schemaHash"] = qboot_core::review::artifact_hash(
                    SchemaStore::builtin()
                        .unwrap()
                        .bundled("review_findings")
                        .unwrap(),
                )
                .into()
            }
            "wrong_pointer" => q["questionPath"] = "/questions/1".into(),
            "reused_call" => q["splitReview"]["prose"]["callId"] = root_critic,
            "changed_projection" => {
                let mut raw = projection.clone();
                raw["question_checks"][0]["options"][0]["primary_answer"] =
                    json!(["An invented caller"]);
                q["responseJson"] = raw.to_string().into();
                q["responseHash"] = qboot_core::review::artifact_hash(&raw).into();
            }
            "legacy_downgrade" => {
                let raw = json!({"lens":"prose","findings":[],"question_checks":projection["question_checks"]});
                q["splitReview"] = Value::Null;
                q["rule"] = format!(
                    "{}/question-unit-v1",
                    qboot_core::review::question_assessment::RULE
                )
                .into();
                q["schemaHash"] = qboot_core::review::artifact_hash(
                    SchemaStore::builtin()
                        .unwrap()
                        .bundled("question_assessment")
                        .unwrap(),
                )
                .into();
                q["responseJson"] = raw.to_string().into();
                q["responseHash"] = qboot_core::review::artifact_hash(&raw).into();
            }
            _ => unreachable!(),
        }
        let typed: qboot_core::feature_design::AssuranceClassificationProposal =
            serde_json::from_value(changed).unwrap();
        let changed = serde_json::to_vec_pretty(&typed).unwrap();
        fs::write(&path, &changed).unwrap();
        assert!(held.require_current().is_err(), "selected handle: {fault}");
        assert!(
            inputs
                .retained_classifications(
                    outcome["runId"].as_str().unwrap(),
                    &qboot_core::hash::sha256_hex(&changed)
                )
                .is_err(),
            "rehashed component: {fault}"
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            changed,
            "inspection never repairs {fault}"
        );
        fs::write(&path, &original).unwrap();
        held.require_current().unwrap();
    }
    assert_eq!(f.server.requests().len(), 20);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    let request = &f.server.requests()[19].body;
    let text = request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("/questions/0"));
    assert!(text.contains(&record["model_inputs"].to_string()));
    assert!(
        !text.contains("This test surface checks the approved arithmetic behaviour."),
        "other candidate fields must not leak into a question unit"
    );
    for request in &f.server.requests()[12..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_honest_uncertain_projection_is_not_retried_into_a_pass() {
    let f=fixture(|_|{},|_,mut value| {
        value["surfaces"][0]["domains"]=json!(["unknown"]);value["surfaces"][0]["question_refs"]=json!([0]);
        value["questions"]=json!([{"question":"Who will call the library?","why":"This determines how the library is connected.","options":["Another local program","A web service"],"proposed_default":"Another local program","recommendation_reason":"This fits the observed local library without adding a service."}]);
        let mut calls=vec![call("assurance-classifier",&value)];calls.extend(classification_critics());
        let mut projection=json!({"question_checks":[{
            "question_path":"/questions/0","primary_axis":"Who will call the library?",
            "options":[{"index":0,"primary_answer":["Another local program"],"extra_commitments":[]},{"index":1,"primary_answer":["A web service"],"extra_commitments":[]}],
            "ruling":"uncertain","explanation":"The caller boundary still needs clarification."
        }]});
        calls.push(call("assurance-question-projector",&projection));
        calls.push(call("assurance-classification-question-reviewer",&json!({"lens":"prose","findings":[]})));
        // Unchanged outer repair must stop on its cycle, never rewrite the admitted ruling.
        calls.push(call("assurance-classification-repairer",&value));
        // This unused passing sequence detects acceptance by regrading unchanged work.
        calls.extend(classification_critics());
        projection["question_checks"][0]["ruling"]="pass".into();
        projection["question_checks"][0]["explanation"]="One caller decision with distinct options.".into();
        calls.push(call("assurance-question-projector",&projection));
        calls.push(call("assurance-classification-question-reviewer",&json!({"lens":"prose","findings":[]})));
        calls
    }).await;
    let outcome = f.classify().await.unwrap();
    let record = f.record(&outcome);
    assert_eq!(outcome["reviewed"], false);
    assert_eq!(
        record["ledger"]["stop"], "cycle",
        "{}",
        record["ledger"]["notes"]
    );
    let assessment = &record["ledger"]["attempts"][0]["questionAssessments"][0];
    assert!(
        assessment["derivedChecks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "question_projection.unresolved")
    );
    let actual: Value = serde_json::from_str(assessment["responseJson"].as_str().unwrap()).unwrap();
    assert_eq!(actual["question_checks"][0]["ruling"], "uncertain");
    assert!(assessment["splitReview"]["prose"].is_object());
    let attempts = record["ledger"]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[1]["role"], "assurance-classification-repairer");
    assert_eq!(attempts[1]["passed"], false);
    assert_eq!(attempts[1]["artifactHash"], attempts[0]["artifactHash"]);
    assert_ne!(attempts[1]["callId"], attempts[0]["callId"]);
    for field in ["lenses", "featureCritics", "questionAssessments"] {
        assert!(attempts[1].get(field).is_none(), "no invented {field}");
    }
    assert_eq!(f.server.requests().len(), 21);
    assert_eq!(f.server.remaining(), 7);
    assert!(f.server.failures().is_empty());
    for request in &f.server.requests()[12..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    f.unchanged();
}

fn question_candidate(mut value: Value) -> Value {
    value["surfaces"][0]["domains"] = json!(["unknown"]);
    value["surfaces"][0]["question_refs"] = json!([0]);
    value["questions"] = json!([{"question":"Who will call the library?","why":"This determines how the library is connected.","options":["Another local program","A web service"],"proposed_default":"Another local program","recommendation_reason":"This fits the observed local library without adding a service."}]);
    value
}
fn passing_projection() -> Value {
    json!({"question_checks":[{
        "question_path":"/questions/0","primary_axis":"Who will call the library?",
        "options":[{"index":0,"primary_answer":["Another local program"],"extra_commitments":[]},{"index":1,"primary_answer":["A web service"],"extra_commitments":[]}],
        "ruling":"pass","explanation":"The options name distinct callers for one decision."
    }]})
}
fn prose_finding(severity: &str, excerpt: &str) -> Value {
    json!({"lens":"prose","findings":[{"severity":severity,"claim":"The caller wording needs clarification.","evidence":{"kind":"excerpt","doc":"question:/questions/0","excerpt":excerpt},"fix":"Clarify the caller wording without choosing an answer."}]})
}
fn request_text(body: &Value) -> String {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_question_components_retry_within_limits_and_never_repair_the_author() {
    for component in ["projection", "prose"] {
        let f = fixture(
            |_| {},
            |_, value| {
                let value = question_candidate(value);
                let mut calls = vec![call("assurance-classifier", &value)];
                calls.extend(classification_critics());
                if component == "projection" {
                    let mut bad = passing_projection();
                    bad["question_checks"][0]["options"][0]["primary_answer"] =
                        json!(["An invented caller"]);
                    calls.extend([
                        call("assurance-question-projector", &bad),
                        call("assurance-question-projector", &bad),
                    ]);
                } else {
                    calls.push(call("assurance-question-projector", &passing_projection()));
                    let bad =
                        prose_finding("blocking", "A quotation absent from the original question.");
                    calls.extend([
                        call("assurance-classification-question-reviewer", &bad),
                        call("assurance-classification-question-reviewer", &bad),
                    ]);
                }
                calls
            },
        )
        .await;
        let outcome = f.classify().await.unwrap();
        let record = f.record(&outcome);
        assert_eq!(outcome["reviewed"], false, "{component}");
        assert_eq!(
            record["ledger"]["stop"], "model_failure",
            "{}",
            record["ledger"]["notes"]
        );
        assert_eq!(record["candidate"], question_candidate(f.expected.clone()));
        let attempts = record["ledger"]["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1, "no author repair on unadmitted evidence");
        assert_eq!(attempts[0]["passed"], false);
        assert_eq!(attempts[0]["featureCritics"].as_array().unwrap().len(), 5);
        assert!(
            attempts[0].get("questionAssessments").is_none(),
            "a missing half is not a complete unit"
        );
        let logs: Vec<Value> = fs::read_dir(f.dir.path().join(".qboot/log/calls"))
            .unwrap()
            .map(|e| serde_json::from_slice(&fs::read(e.unwrap().path()).unwrap()).unwrap())
            .collect();
        let role = if component == "projection" {
            "assurance-question-projector"
        } else {
            "assurance-classification-question-reviewer"
        };
        let failed = logs.iter().find(|log| log["role"] == role).unwrap();
        assert_eq!(failed["status"], "failed");
        assert_eq!(failed["attempts"].as_array().unwrap().len(), 2);
        assert!(failed["parsed"].is_null());
        for a in failed["attempts"].as_array().unwrap() {
            assert!(
                !a["raw"].as_str().unwrap().is_empty(),
                "retain actual rejected output"
            );
        }
        let requests = f.server.requests();
        assert_eq!(
            requests.len(),
            if component == "projection" { 20 } else { 21 }
        );
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty(), "{:?}", f.server.failures());
        let retry = request_text(&requests.last().unwrap().body);
        assert!(retry.contains(if component == "projection" {
            "An invented caller"
        } else {
            "A quotation absent from the original question."
        }));
        for request in &requests[12..] {
            assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
            assert!(request_text(&request.body).contains(&record["model_inputs"].to_string()));
        }
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn split_question_findings_keep_their_actual_call_and_severity() {
    for severity in ["major", "blocking"] {
        let f = fixture(
            |_| {},
            |_, value| {
                let value = question_candidate(value);
                let mut calls = vec![call("assurance-classifier", &value)];
                calls.extend(classification_critics());
                calls.push(call("assurance-question-projector", &passing_projection()));
                calls.push(call(
                    "assurance-classification-question-reviewer",
                    &prose_finding(severity, "Who will call the library?"),
                ));
                if severity == "blocking" {
                    calls.push(call("assurance-classification-repairer", &value));
                }
                calls
            },
        )
        .await;
        let outcome = f.classify().await.unwrap();
        let record = f.record(&outcome);
        assert_eq!(outcome["reviewed"], severity == "major");
        let attempt = &record["ledger"]["attempts"][0];
        let prose = &attempt["questionAssessments"][0]["splitReview"]["prose"];
        let finding = &attempt["findings"][0];
        assert_eq!(finding["severity"], severity);
        assert_eq!(finding["callId"], prose["callId"]);
        assert_ne!(
            finding["callId"],
            attempt["questionAssessments"][0]["callId"]
        );
        let raw: Value = serde_json::from_str(prose["responseJson"].as_str().unwrap()).unwrap();
        assert_eq!(raw, prose_finding(severity, "Who will call the library?"));
        assert_eq!(record["candidate"], question_candidate(f.expected.clone()));
        if severity == "blocking" {
            assert_eq!(record["ledger"]["stop"], "cycle");
        }
        assert_eq!(
            f.server.requests().len(),
            if severity == "major" { 20 } else { 21 }
        );
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty(), "{:?}", f.server.failures());
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_question_prompts_keep_complete_scope_sources_and_review_instructions() {
    let f=fixture(|root| {
        fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        for (role,schema) in [("assurance-question-projector","question_projection"),("assurance-classification-question-reviewer","feature_assurance_findings")] {
            fs::write(root.join(format!(".qboot/prompts/{role}.md")),format!("+++\nrole='{role}'\nschema='{schema}'\nmax_tokens=2500\n+++\nReview.\n=== TASK ===\nReturn JSON.\n")).unwrap();
        }
    },|_,value| {
        let value=question_candidate(value);
        let mut calls=vec![call("assurance-classifier",&value)];
        calls.extend(classification_critics());
        calls.push(call("assurance-question-projector",&passing_projection()));
        calls.push(call("assurance-classification-question-reviewer",&json!({"lens":"prose","findings":[]})));
        calls
    }).await;
    let outcome = f.classify().await.unwrap();
    let record = f.record(&outcome);
    assert_eq!(outcome["reviewed"], true, "{}", record["ledger"]["notes"]);
    let requests = f.server.requests();
    assert_eq!(requests.len(), 20);
    for request in &requests[18..] {
        let text = request_text(&request.body);
        assert!(text.contains(&record["model_inputs"].to_string()));
        assert!(text.contains("/questions/0"));
        assert!(text.contains(&qboot_core::review::artifact_hash(&record["candidate"])));
        assert!(text.contains("Who will call the library?"));
        assert!(!text.contains("This test surface checks the approved arithmetic behaviour."));
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    let prose = requests[19].body["messages"][0]["content"]
        .as_str()
        .unwrap();
    assert!(
        prose.contains("prose"),
        "custom prompt cannot omit the required lens"
    );
    assert!(prose.contains("Free text"));
    assert!(prose.contains("Preserve meaning"));
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changing_sources_during_either_question_component_prevents_publication() {
    for component in ["projection", "prose"] {
        let f = fixture(
            |_| {},
            |root, value| {
                let value = question_candidate(value);
                let mut calls = vec![call("assurance-classifier", &value)];
                calls.extend(classification_critics());
                let source = root.join("src/lib.rs");
                let change = move || {
                    fs::write(
                        &source,
                        "pub fn add(a: i32,b: i32)->i32 { a.wrapping_add(b) }\n",
                    )
                    .unwrap()
                };
                let projection = call("assurance-question-projector", &passing_projection());
                if component == "projection" {
                    calls.push(projection.before_reply(change));
                } else {
                    calls.push(projection);
                    calls.push(
                        call(
                            "assurance-classification-question-reviewer",
                            &json!({"lens":"prose","findings":[]}),
                        )
                        .before_reply(change),
                    );
                }
                calls
            },
        )
        .await;
        assert!(
            f.classify().await.is_err(),
            "{component} source change must invalidate the original witnesses"
        );
        assert_eq!(
            f.server.requests().len(),
            if component == "projection" { 19 } else { 20 }
        );
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty(), "{:?}", f.server.failures());
        let private = f
            .dir
            .path()
            .join(".qboot/features/STORY-001/assurance-classifications");
        assert!(!private.exists() || fs::read_dir(private).unwrap().next().is_none());
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn question_component_schema_substitution_stops_before_classification_authoring() {
    for role in [
        "assurance-question-projector",
        "assurance-classification-question-reviewer",
    ] {
        let f=fixture(|root| {
            fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
            fs::write(root.join(format!(".qboot/prompts/{role}.md")),format!("+++\nrole='{role}'\nschema='review_findings'\nmax_tokens=2500\n+++\nReview.\n=== TASK ===\nReturn JSON.\n")).unwrap();
        },|_,_| vec![]).await;
        assert!(f.classify().await.is_err(), "{role}");
        assert_eq!(
            f.server.requests().len(),
            12,
            "no classification author call"
        );
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unseen_candidate_content_is_not_question_prose_evidence() {
    for unseen in ["projection", "sibling"] {
        let f = fixture(
            |_| {},
            |_, value| {
                let excerpt = if unseen == "projection" {
                    "The options name distinct callers for one decision.".to_string()
                } else {
                    value["surfaces"][1]["reason"].as_str().unwrap().to_string()
                };
                let value = question_candidate(value);
                let mut calls = vec![call("assurance-classifier", &value)];
                calls.extend(classification_critics());
                calls.push(call("assurance-question-projector", &passing_projection()));
                let invalid = prose_finding("blocking", &excerpt);
                calls.extend([
                    call("assurance-classification-question-reviewer", &invalid),
                    call("assurance-classification-question-reviewer", &invalid),
                ]);
                calls
            },
        )
        .await;
        let outcome = f.classify().await.unwrap();
        let record = f.record(&outcome);
        assert_eq!(outcome["reviewed"], false, "{unseen}");
        assert_eq!(record["ledger"]["stop"], "model_failure");
        let attempts = record["ledger"]["attempts"].as_array().unwrap();
        assert_eq!(
            attempts.len(),
            1,
            "no author repair for unadmitted {unseen} evidence"
        );
        assert_eq!(attempts[0]["passed"], false);
        assert!(
            attempts[0].get("questionAssessments").is_none(),
            "unseen {unseen} cannot complete the pair"
        );
        assert_eq!(f.server.requests().len(), 21);
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty(), "{:?}", f.server.failures());
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_complete_classification_requests_stop_before_http() {
    let f=fixture(|root| {
        fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        fs::write(root.join(".qboot/prompts/assurance-classifier.md"),format!("+++\nrole='assurance-classifier'\nschema='feature_assurance_classification'\nmax_tokens=3000\n+++\n{}\n=== TASK ===\nClassify the surfaces.\n","Preserve all original sources. ".repeat(450))).unwrap();
    },|_,_| vec![]).await;
    let error = f.classify().await.unwrap_err();
    assert!(
        matches!(
            error,
            qboot_core::error::CoreError::Model(_, "model.input_budget")
        ),
        "{error}"
    );
    assert_eq!(
        f.server.requests().len(),
        12,
        "no oversized author request was sent"
    );
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
