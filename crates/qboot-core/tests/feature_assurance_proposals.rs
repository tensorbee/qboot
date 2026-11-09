//! Genuine Engine calls with controlled model output; no real-Qwen claim.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::{Command, Engine, Outcome},
    feature_design::{ApprovedStory, AssuranceProposal},
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};
fn call(role: &str, value: &Value) -> ScriptedCall {
    ScriptedCall::new(role, &value.to_string())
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
    .map(|lens| call("reviewer", &json!({"lens":lens,"findings":[]})))
    .collect()
}
fn task_critics() -> Vec<ScriptedCall> {
    [
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]
    .iter()
    .map(|lens| call("feature-task-reviewer", &json!({"lens":lens,"findings":[]})))
    .collect()
}
fn design(root: &Path) -> Value {
    let mut v: Value = serde_json::from_str(include_str!(
        "../../qboot-testkit/fixtures/schemas/feature_design/library.json"
    ))
    .unwrap();
    v["citations"][0]["sha256"] =
        qboot_core::hash::sha256_hex(&fs::read(root.join("backlog/stories/STORY-001.md")).unwrap())
            .into();
    v
}
fn cards() -> Value {
    json!({"tasks":[{"key":"tmp:1","title":"Preserve callable addition","story":"STORY-001","files":["src/lib.rs","new:tests/library.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the existing addition operation.","traces":["AC1","R-CON-001"]}],"tests":[{"name":"library_is_callable","covers":["AC1"]}],"edge_cases":["Preserve the approved arithmetic boundary."],"depends_on":[],"est_lines":20,"context_files":["src/lib.rs","docs/architecture.md"]}]})
}
fn attach(engine: &Engine, server: &MockServer, root: &Path) {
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
        .with_log_dir(root.join(".qboot/log/calls")),
    )));
}
async fn source(engine: &Engine) -> (String, String) {
    let Outcome::FeatureDesignProposed {
        run_id,
        hash,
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
    (run_id, hash)
}

fn assurance(root: &Path) -> Value {
    let citation = design(root)["citations"][0].clone();
    let surfaces = ["src/lib.rs", "tests/library.rs"]
        .iter()
        .map(|path| {
            json!({
                "task_key":"tmp:1","path":path,"domains":["quality"],
                "traces":["R-CON-001"],
                "reason":"This planned arithmetic library change preserves the approved operation.",
                "skills":[],"guard_duties":[],"question_refs":[],"citations":[citation.clone()]
            })
        })
        .collect::<Vec<_>>();
    json!({
        "story_id":"STORY-001",
        "surfaces":surfaces,
        "questions":[],"policy_changes":[],"new_assurance":[]
    })
}
fn assurance_critics() -> Vec<ScriptedCall> {
    ["faithfulness", "gaps", "scope", "testability", "prose"]
        .iter()
        .map(|lens| call("assurance-reviewer", &json!({"lens":lens,"findings":[]})))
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
}
async fn fixture(
    setup: impl FnOnce(&Path),
    extra: impl FnOnce(&Path) -> Vec<ScriptedCall>,
) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    for (name, text) in [
        ("skills", "version=1\nskills=[]\n"),
        ("guards", "version=1\nguards=[]\n"),
    ] {
        fs::create_dir_all(dir.path().join(format!(".qboot/{name}"))).unwrap();
        fs::write(
            dir.path().join(format!(".qboot/{name}/registry.toml")),
            text,
        )
        .unwrap();
    }
    setup(dir.path());
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(call("feature-task-planner", &cards()));
    calls.extend(task_critics());
    calls.extend(extra(dir.path()));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (design_run, design_hash) = source(&engine).await;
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
    Fixture {
        dir,
        engine,
        server,
        design_run,
        design_hash,
        tasks_run,
        tasks_hash,
    }
}
impl Fixture {
    async fn propose(&self) -> Result<Outcome, qboot_core::error::CoreError> {
        self.engine
            .run(Command::ProposeFeatureAssurance {
                story: "STORY-001".into(),
                design_run_id: self.design_run.clone(),
                design_hash: self.design_hash.clone(),
                tasks_run_id: self.tasks_run.clone(),
                tasks_hash: self.tasks_hash.clone(),
            })
            .await
    }
}

fn assert_assurance_request_limits(root: &Path) {
    let mut checked = 0;
    for entry in fs::read_dir(root.join(".qboot/log/calls")).unwrap() {
        let log: Value = serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap();
        if !log["role"].as_str().unwrap().starts_with("assurance-") {
            continue;
        }
        assert_eq!(log["input_limit_tokens"], 6000);
        for attempt in log["attempts"].as_array().unwrap() {
            let body = attempt["request"].to_string();
            assert!(
                qboot_model::tokens::estimate(&body).tokens <= 6000,
                "complete serialized request exceeded its limit: {}",
                log["role"]
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn observed_skill_and_guard_selection_bind_clauses_domains_and_requirement_traces() {
    let skill = "Preserve the approved arithmetic boundary.\n";
    let f = fixture(|root| {
        let checker = "# Observation only, not an executed or accepted guard.\n";
        for (path, text) in [
            (".qboot/skills/rust.md", skill),
            ("scripts/boundary.py", checker),
            ("guard-fixtures/good.txt", "valid\n"),
            ("guard-fixtures/bad.txt", "invalid\n")
        ] {
            fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            fs::write(root.join(path), text).unwrap();
        }
        let skills = json!({"version":1,"skills":[{"id":"rust-boundary","path":".qboot/skills/rust.md","sha256":qboot_core::hash::sha256_hex(skill.as_bytes()),"technology":"rust","traces":["R-CON-001"]}]});
        let guards = json!({"version":1,"guards":[{"id":"boundary","purpose":"Check the approved boundary.","domains":["workflow"],"traces":["R-CON-001"],"checker_files":[{"path":"scripts/boundary.py","sha256":qboot_core::hash::sha256_hex(checker.as_bytes())}],"command":["python3","scripts/boundary.py","@subjects"],"self_test":["python3","scripts/boundary.py","--self-test"],"subjects":["src/lib.rs"],"positive_inputs":["guard-fixtures/good.txt"],"negative_inputs":["guard-fixtures/bad.txt"],"trigger_inputs":["docs/architecture.md"]}]});
        for (name, registry) in [("skills", skills), ("guards", guards)] {
            fs::write(root.join(format!(".qboot/{name}/registry.toml")), toml::to_string(&registry).unwrap()).unwrap();
        }
    }, |_|vec![]).await;
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let mut valid = assurance(f.dir.path());
    valid["surfaces"][0]["skills"] = json!([{"id":"rust-boundary","sha256":qboot_core::hash::sha256_hex(skill.as_bytes()),"clause":skill.trim()}]);
    valid["surfaces"][0]["domains"] = json!(["workflow"]);
    valid["surfaces"][0]["guard_duties"] = json!([{"guard_id":"boundary","purpose":"Preserve the declared workflow boundary.","traces":["R-CON-001"],"citations":valid["surfaces"][0]["citations"]}]);
    assert!(
        inputs.check_assurance(&valid).is_empty(),
        "{:?}",
        inputs.check_assurance(&valid)
    );
    for fault in ["clause", "skill_hash", "guard_domain", "guard_trace"] {
        let mut bad = valid.clone();
        match fault {
            "clause" => {
                bad["surfaces"][0]["skills"][0]["clause"] = "An invented instruction.".into()
            }
            "skill_hash" => bad["surfaces"][0]["skills"][0]["sha256"] = "0".repeat(64).into(),
            "guard_domain" => bad["surfaces"][0]["domains"] = json!(["security", "workflow"]),
            "guard_trace" => bad["surfaces"][0]["guard_duties"][0]["traces"] = json!(["R-CON-999"]),
            _ => unreachable!(),
        }
        assert!(!inputs.check_assurance(&bad).is_empty(), "{fault}");
    }
    assert_eq!(f.server.requests().len(), 12);
    fs::write(
        f.dir.path().join(".qboot/skills/rust.md"),
        "Changed outside the proposal.\n",
    )
    .unwrap();
    assert!(inputs.require_current().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn assurance_repairs_invalid_citations_without_changing_the_original_sources() {
    let f = fixture(
        |_| {},
        |root| {
            let valid = assurance(root);
            let mut bad = valid.clone();
            bad["surfaces"][0]["citations"][0]["quote"] = "An invented source quotation.".into();
            let mut calls = vec![
                call("assurance-planner", &bad),
                call("assurance-repairer", &valid),
            ];
            calls.extend(assurance_critics());
            calls
        },
    )
    .await;
    let Outcome::FeatureAssuranceProposed { path, reviewed, .. } = f.propose().await.unwrap()
    else {
        panic!("private assurance")
    };
    let proposal: AssuranceProposal =
        serde_json::from_slice(&fs::read(f.dir.path().join(path)).unwrap()).unwrap();
    assert!(reviewed, "{:?}", proposal.ledger);
    assert_assurance_request_limits(f.dir.path());
    assert_eq!(proposal.ledger.attempts.len(), 2);
    assert!(!proposal.ledger.attempts[0].passed);
    assert_eq!(proposal.candidate, Some(assurance(f.dir.path())));
    assert_eq!(f.server.requests().len(), 19);
    let repair = &f.server.requests()[13];
    let text = repair.body.to_string();
    assert!(text.contains("An invented source quotation."));
    assert!(text.contains("Cite an exact visible source"));
    assert!(text.contains("approved_story"));
    assert!(f.server.failures().is_empty(), "{:?}", f.server.failures());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_assurance_critic_evidence_exhausts_as_unreviewed_instead_of_disappearing() {
    let f=fixture(|_|{},|root|{
        let invalid=json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"A claimed source requires another boundary.","evidence":{"kind":"excerpt","doc":"feature assurance proposal","excerpt":"Words which never occurred."},"fix":"Clarify the stated boundary."}]});
        vec![call("assurance-planner",&assurance(root)),call("assurance-reviewer",&invalid),call("assurance-reviewer",&invalid)]
    }).await;
    let Outcome::FeatureAssuranceProposed { path, reviewed, .. } = f.propose().await.unwrap()
    else {
        panic!("private assurance")
    };
    assert!(!reviewed);
    let proposal: AssuranceProposal =
        serde_json::from_slice(&fs::read(f.dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::ModelFailure)
    );
    assert!(proposal.ledger.attempts[0].feature_critics.is_empty());
    assert!(!proposal.ledger.attempts[0].passed);
    assert_eq!(f.server.requests().len(), 15);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty(), "{:?}", f.server.failures());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_assurance_critic_question_stops_planning_without_rewriting_its_severity() {
    let question = json!({"question":"Who will call the library?","why":"This determines how the library is connected.","options":["Another local program","A web service"],"proposed_default":"Another local program","recommendation_reason":"This fits the observed local library without adding a service."});
    let q = question.clone();
    let f=fixture(|_|{},move|root|{
        let mut reviews = assurance_critics();
        reviews[0] = call("assurance-reviewer",&json!({"lens":"faithfulness","findings":[{
            "severity":"major","claim":"The caller boundary needs an operator decision.",
            "evidence":{"kind":"excerpt","doc":"feature assurance proposal","excerpt":"This planned arithmetic library change preserves the approved operation."},
            "question_for_user":q
        }]}));
        let mut calls = vec![call("assurance-planner",&assurance(root))];
        calls.extend(reviews);
        calls
    }).await;
    let Outcome::FeatureAssuranceProposed { path, reviewed, .. } = f.propose().await.unwrap()
    else {
        panic!("private assurance")
    };
    assert!(!reviewed);
    let proposal: AssuranceProposal =
        serde_json::from_slice(&fs::read(f.dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::OperatorDecision),
        "{:?}; mock failures: {:?}",
        proposal.ledger.notes,
        f.server.failures()
    );
    let finding = &proposal.ledger.attempts[0].findings[0];
    assert_eq!(finding.severity, qboot_core::review::Severity::Major);
    assert_eq!(
        serde_json::to_value(finding.question_prompt.as_ref().unwrap()).unwrap(),
        question
    );
    assert_eq!(proposal.ledger.attempts[0].feature_critics.len(), 5);
    assert_eq!(f.server.requests().len(), 18);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_proposed_assurance_question_needs_its_own_assessment_and_remains_unanswered() {
    let f=fixture(|_|{},|root|{
        let mut value=assurance(root);
        value["surfaces"][0]["domains"]=json!(["unknown"]);
        value["surfaces"][0]["question_refs"]=json!([0]);
        value["questions"]=json!([{"question":"Who will call the library?","why":"This determines how the library is connected.","options":["Another local program","A web service"],"proposed_default":"Another local program","recommendation_reason":"This fits the observed local library without adding a service."}]);
        let mut calls=vec![call("assurance-planner",&value)];calls.extend(assurance_critics());
        calls.push(call("assurance-question-reviewer",&json!({"lens":"prose","findings":[],"question_checks":[{
            "question_path":"/questions/0","primary_axis":"Who will call the library?",
            "options":[{"index":0,"primary_answer":["Another local program"],"extra_commitments":[]},{"index":1,"primary_answer":["A web service"],"extra_commitments":[]}],
            "ruling":"pass","explanation":"The choices name distinct callers for one decision."
        }]})));calls
    }).await;
    let state = fs::read(f.dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(f.dir.path().join(".qboot/ids.toml")).unwrap();
    let Outcome::FeatureAssuranceProposed { path, reviewed, .. } = f.propose().await.unwrap()
    else {
        panic!("private assurance")
    };
    let bytes = fs::read(f.dir.path().join(&path)).unwrap();
    let proposal: AssuranceProposal = serde_json::from_slice(&bytes).unwrap();
    assert!(reviewed, "{:?}", proposal.ledger);
    let last = proposal.ledger.attempts.last().unwrap();
    assert_eq!(last.feature_critics.len(), 5);
    assert_eq!(last.question_assessments.len(), 1);
    assert_eq!(
        last.question_assessments[0].question_path.as_deref(),
        Some("/questions/0")
    );
    assert!(
        proposal
            .blockers
            .iter()
            .any(|b| b.contains("operator questions"))
    );
    assert!(
        proposal
            .blockers
            .iter()
            .any(|b| b.contains("classifications"))
    );
    assert_eq!(
        fs::read(f.dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(f.dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    assert!(
        Project::load(f.dir.path())
            .unwrap()
            .questions
            .items
            .is_empty()
    );
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let draft = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = draft.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let run = proposal.ledger.run_id.clone();
    inputs
        .retained_assurance(&run, &qboot_core::hash::sha256_hex(&bytes))
        .unwrap();
    let mut forged = proposal;
    forged
        .ledger
        .attempts
        .last_mut()
        .unwrap()
        .question_assessments
        .clear();
    let changed = serde_json::to_vec_pretty(&forged).unwrap();
    fs::write(f.dir.path().join(path), &changed).unwrap();
    assert!(
        inputs
            .retained_assurance(&run, &qboot_core::hash::sha256_hex(&changed))
            .is_err()
    );
    assert_assurance_request_limits(f.dir.path());
    assert_eq!(f.server.requests().len(), 19);
    assert_eq!(f.server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn incomplete_unknown_unbound_and_uncovered_assurance_cannot_pass_precheck() {
    let f = fixture(|_| {}, |_| vec![]).await;
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let valid = assurance(f.dir.path());
    assert!(inputs.check_assurance(&valid).is_empty());
    for fault in [
        "missing",
        "duplicate",
        "foreign_path",
        "foreign_task",
        "foreign_story",
        "trace",
        "quote",
        "source_hash",
        "basis",
        "security_without_guard",
        "workflow_without_guard",
        "unknown_without_question",
        "mixed_unknown",
        "foreign_skill",
        "foreign_guard",
        "unproposed_guard",
        "policy_without_question",
    ] {
        let mut v = valid.clone();
        match fault {
            "missing" => {
                v["surfaces"].as_array_mut().unwrap().pop();
            }
            "duplicate" => v["surfaces"][1] = v["surfaces"][0].clone(),
            "foreign_path" => v["surfaces"][0]["path"] = "src/elsewhere.rs".into(),
            "foreign_task" => v["surfaces"][0]["task_key"] = "tmp:2".into(),
            "foreign_story" => v["story_id"] = "STORY-002".into(),
            "trace" => v["surfaces"][0]["traces"] = json!(["R-CON-999"]),
            "quote" => {
                v["surfaces"][0]["citations"][0]["quote"] =
                    "A quotation that never occurred.".into()
            }
            "source_hash" => v["surfaces"][0]["citations"][0]["sha256"] = "0".repeat(64).into(),
            "basis" => v["surfaces"][0]["citations"][0]["basis"] = "observed".into(),
            "security_without_guard" => v["surfaces"][0]["domains"] = json!(["security"]),
            "workflow_without_guard" => v["surfaces"][0]["domains"] = json!(["workflow"]),
            "unknown_without_question" => v["surfaces"][0]["domains"] = json!(["unknown"]),
            "mixed_unknown" => v["surfaces"][0]["domains"] = json!(["unknown", "quality"]),
            "foreign_skill" => {
                v["surfaces"][0]["skills"] = json!([{"id":"unknown-skill","sha256":"0".repeat(64),"clause":"An invented clause."}])
            }
            "foreign_guard" | "unproposed_guard" => {
                v["surfaces"][0]["domains"] = json!(["security"]);
                v["surfaces"][0]["guard_duties"] = json!([{"purpose":"Enforce the declared boundary.","traces":["R-CON-001"],"guard_id":if fault=="foreign_guard" {json!("unknown-guard")}else{Value::Null},"citations":v["surfaces"][0]["citations"]}]);
            }
            "policy_without_question" => {
                v["policy_changes"] = json!([{"path":"docs/architecture.md","change":"Change the caller boundary.","question_ref":0,"citations":v["surfaces"][0]["citations"]}])
            }
            _ => unreachable!(),
        }
        assert!(!inputs.check_assurance(&v).is_empty(), "{fault}");
    }
    assert_eq!(
        f.server.requests().len(),
        12,
        "prechecks never call a model"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_request_budget_includes_custom_author_instructions_before_sending() {
    let f = fixture(
        |root| {
            let mut prompt = fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets/prompts/assurance-planner.md"),
            )
            .unwrap();
            prompt.push_str(&"\nKeep every supplied source and approved constraint.".repeat(800));
            fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
            fs::write(root.join(".qboot/prompts/assurance-planner.md"), prompt).unwrap();
        },
        |root| {
            let mut calls = vec![call("assurance-planner", &assurance(root))];
            calls.extend(assurance_critics());
            calls
        },
    )
    .await;
    let state = fs::read(f.dir.path().join(".qboot/state.toml")).unwrap();
    let error = f.propose().await.unwrap_err();
    assert!(error.to_string().contains("input tokens"), "{error}");
    assert_eq!(f.server.requests().len(), 12);
    assert_eq!(
        fs::read(f.dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert!(
        !f.dir
            .path()
            .join(".qboot/features/STORY-001/assurance-proposals")
            .exists()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edit_during_assurance_authoring_stops_before_critique_or_publication() {
    let f = fixture(
        |_| {},
        |root| {
            let target = root.join("src/lib.rs");
            vec![
                call("assurance-planner", &assurance(root)).before_reply(move || {
                    fs::write(&target, "// outside source change\n").unwrap()
                }),
            ]
        },
    )
    .await;
    assert!(f.propose().await.is_err());
    assert_eq!(f.server.requests().len(), 13);
    assert_eq!(
        fs::read_to_string(f.dir.path().join("src/lib.rs")).unwrap(),
        "// outside source change\n"
    );
    assert!(
        !f.dir
            .path()
            .join(".qboot/features/STORY-001/assurance-proposals")
            .exists()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn assurance_is_a_reviewed_private_proposal_bound_to_the_exact_retained_tasks() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    for (name, text) in [
        ("skills", "version=1\nskills=[]\n"),
        ("guards", "version=1\nguards=[]\n"),
    ] {
        fs::create_dir_all(dir.path().join(format!(".qboot/{name}"))).unwrap();
        fs::write(
            dir.path().join(format!(".qboot/{name}/registry.toml")),
            text,
        )
        .unwrap();
    }
    let expected = assurance(dir.path());
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(call("feature-task-planner", &cards()));
    calls.extend(task_critics());
    calls.push(call("assurance-planner", &expected));
    calls.extend(assurance_critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (design_run, design_hash) = source(&engine).await;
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
    let outcome = engine
        .run(Command::ProposeFeatureAssurance {
            story: "STORY-001".into(),
            design_run_id: design_run.clone(),
            design_hash: design_hash.clone(),
            tasks_run_id: tasks_run.clone(),
            tasks_hash: tasks_hash.clone(),
        })
        .await
        .unwrap_or_else(|error| {
            panic!(
                "{error}; model requests already sent: {}",
                server.requests().len()
            )
        });
    let (run_id, path, hash) = match outcome {
        Outcome::FeatureAssuranceProposed {
            run_id,
            path,
            hash,
            reviewed,
            ..
        } => {
            if !reviewed {
                let record: Value =
                    serde_json::from_slice(&fs::read(dir.path().join(&path)).unwrap()).unwrap();
                panic!(
                    "assurance remained unreviewed after {} calls: {}",
                    server.requests().len(),
                    record["ledger"]
                );
            }
            (run_id, path, hash)
        }
        other => panic!("expected reviewed private assurance, received {other:?}"),
    };
    let bytes = fs::read(dir.path().join(&path)).unwrap();
    assert_eq!(qboot_core::hash::sha256_hex(&bytes), hash);
    let proposal: AssuranceProposal = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(proposal.candidate, Some(expected));
    assert_eq!(proposal.task_hash, tasks_hash);
    assert_eq!(proposal.design_hash, design_hash);
    assert!(
        !proposal.blockers.is_empty(),
        "review cannot supply runtime proof or plan approval"
    );
    assert_eq!(
        proposal
            .ledger
            .attempts
            .last()
            .unwrap()
            .feature_critics
            .len(),
        5
    );
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    assert_eq!(
        fs::read_to_string(dir.path().join(".qboot/guards/registry.toml")).unwrap(),
        "version=1\nguards=[]\n"
    );
    assert!(!dir.path().join("sprints/sprint-1").exists());
    assert_eq!(server.requests().len(), 18);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let draft = packet.retained_draft(&design_run, &design_hash).unwrap();
    let tasks = draft.retained_tasks(&tasks_run, &tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let model_inputs = inputs.model_inputs().unwrap();
    assert_eq!(proposal.inputs, *inputs.body());
    assert_eq!(proposal.model_inputs, model_inputs);
    for (key, original) in inputs.body().as_object().unwrap() {
        if key != "feature_sources" {
            assert_eq!(&model_inputs[key], original, "lost input {key}");
        }
    }
    for (key, original) in inputs.body()["feature_sources"].as_object().unwrap() {
        if matches!(key.as_str(), "approved_versions" | "sources") {
            continue; // Full original witnesses remain stored above, not repeated in model text.
        }
        if matches!(
            key.as_str(),
            "approved_documents"
                | "repository_sources"
                | "manifest_declarations"
                | "guidance"
                | "assurance_registries"
        ) {
            let projected = model_inputs["feature_sources"][key].as_array().unwrap();
            let rows = original.as_array().unwrap();
            assert_eq!(projected.len(), rows.len());
            for (before, after) in rows.iter().zip(projected) {
                for (field, value) in before.as_object().unwrap() {
                    assert_eq!(&after[field], value, "changed {key}.{field}");
                }
            }
        } else {
            assert_eq!(
                &model_inputs["feature_sources"][key], original,
                "lost source data {key}"
            );
        }
    }
    assert_eq!(
        model_inputs["original_inputs_sha256"],
        qboot_core::hash::sha256_hex(&serde_json::to_vec(inputs.body()).unwrap())
    );
    let retained = inputs.retained_assurance(&run_id, &hash).unwrap();
    assert_eq!(retained.path(), path);
    assert_eq!(retained.hash(), hash);
    retained.require_current().unwrap();
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    for fault in [
        "parent",
        "inputs",
        "model_inputs",
        "candidate",
        "critic",
        "blockers",
    ] {
        let mut changed = original.clone();
        match fault {
            "parent" => changed["task_hash"] = "0".repeat(64).into(),
            "inputs" => changed["inputs"]["scope"] = "An invented approval.".into(),
            "model_inputs" => {
                changed["model_inputs"]["feature_sources"]["approved_story"] =
                    "A substituted source.".into()
            }
            "candidate" => changed["candidate"]["surfaces"][0]["domains"] = json!(["security"]),
            "critic" => changed["ledger"]["attempts"][0]["featureCritics"] = json!([]),
            "blockers" => changed["blockers"] = json!([]),
            _ => unreachable!(),
        }
        let changed: AssuranceProposal = serde_json::from_value(changed).unwrap();
        let changed = serde_json::to_vec_pretty(&changed).unwrap();
        fs::write(dir.path().join(&path), &changed).unwrap();
        assert!(retained.require_current().is_err(), "held {fault}");
        assert!(
            inputs
                .retained_assurance(&run_id, &qboot_core::hash::sha256_hex(&changed))
                .is_err(),
            "rehashed {fault}"
        );
        fs::write(dir.path().join(&path), &bytes).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let target = dir.path().join(&path);
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(retained.require_current().is_err());
        assert!(inputs.retained_assurance(&run_id, &hash).is_err());
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        retained.require_current().unwrap();
        let outside_dir = tempfile::tempdir().unwrap();
        let outside = outside_dir.path().join("outside-assurance.json");
        fs::write(&outside, &bytes).unwrap();
        fs::remove_file(&target).unwrap();
        symlink(&outside, &target).unwrap();
        assert!(retained.require_current().is_err());
        assert!(inputs.retained_assurance(&run_id, &hash).is_err());
        assert_eq!(fs::read(&outside).unwrap(), bytes);
        fs::remove_file(&target).unwrap();
        fs::write(&target, &bytes).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert_assurance_request_limits(dir.path());
    retained.require_current().unwrap();
}
