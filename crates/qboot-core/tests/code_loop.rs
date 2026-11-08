//! The reality checks execute a real tiny crate; mocks cannot manufacture red-first.
#![allow(clippy::unwrap_used)]
use qboot_core::{
    code_loop::{self, TaskState},
    planning::TaskDoc,
    project::Project,
};
use serde_json::json;
use std::fs;
use tokio_util::sync::CancellationToken;

fn response(role: &str, value: serde_json::Value) -> qboot_testkit::mock::ScriptedCall {
    qboot_testkit::mock::ScriptedCall::new(role, &value.to_string())
}
fn no_findings(lens: &str) -> qboot_testkit::mock::ScriptedCall {
    response("reviewer", json!({"lens":lens,"findings":[]}))
}
fn test_change(expected: i32) -> serde_json::Value {
    json!({"files":[{"path":"tests/add.rs","content":format!("// R-CON-001: add returns the arithmetic sum.\n#[test]\nfn adds_values() {{ assert_eq!(sample::add(1, 2), {expected}); }}\n")}],"summary":"Check the approved addition contract"})
}
fn implementation() -> serde_json::Value {
    json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32, b: i32) -> i32 { a + b }\n"}],"summary":"Return the arithmetic sum"})
}
fn plan() -> serde_json::Value {
    json!({"tasks":[{"key":"tmp:1","title":"Connect addition path","story":"sprint0","files":["src/lib.rs","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the approved addition function","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scoped_task_refuses_oversized_required_author_context_before_calling_the_model() {
    use qboot_core::{engine::Command, error::CoreError};
    let original = "pub fn add(a: i32, b: i32) -> i32 { a + b }\n";
    let mut task_plan = plan();
    task_plan["tasks"][0]["edit_scope"] = json!({"version":1,"files":[{"path":"src/lib.rs","source_sha256":qboot_core::hash::sha256_hex(original.as_bytes()),"spans":[{"start":0,"text":original}]}]});
    let (dir,engine,server,_)=engine_setup_with_plan(
        vec![response("test-writer",json!({"files":[{"path":"tests/add.rs","content":"bad"}]}))],
        false,
        |root| {
            let path=root.join(".qboot/prompts/test-writer.md");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path,format!("+++\nrole='test-writer'\nschema='code_change'\nmax_tokens=8000\n+++\n{}\n=== TASK ===\nWrite TASK-001 tests.\n","Required contract detail. ".repeat(950))).unwrap();
        },
        task_plan,false,
    ).await;
    let result = engine
        .run(Command::RunCodeTask {
            task_id: "TASK-001".into(),
        })
        .await;
    assert!(
        matches!(result, Err(CoreError::OverBudget { budget: 6000, .. })),
        "{result:?}"
    );
    assert_eq!(
        server.requests().len(),
        2,
        "only the already-completed plan author/reviewer may run"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        original
    );
    assert!(!dir.path().join("tests/add.rs").exists());
}

fn scoped_plan(source: &str) -> serde_json::Value {
    let mut value = plan();
    value["tasks"][0]["edit_scope"] = json!({"version":1,"files":[{"path":"src/lib.rs","source_sha256":qboot_core::hash::sha256_hex(source.as_bytes()),"spans":[{"start":0,"text":source}]}]});
    value
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scoped_execution_records_the_input_limit_for_every_author_and_review() {
    use qboot_core::engine::{Command, Outcome};
    let source = "pub fn add(a: i32, b: i32) -> i32 { a - b }\n";
    let implementation = json!({"edits":[{"path":"src/lib.rs","source_sha256":qboot_core::hash::sha256_hex(source.as_bytes()),"replacements":[{"old":"a - b","new":"a + b"}]}]});
    let (dir, engine, server, _) = engine_setup_with_plan(
        vec![
            response("test-writer", test_change(3)),
            response("implementer", implementation),
            no_findings("spec_conformance"),
            no_findings("edge_cases"),
        ],
        false,
        |root| {
            fs::write(root.join("src/lib.rs"), source).unwrap();
        },
        scoped_plan(source),
        true,
    )
    .await;
    assert!(matches!(
        engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into()
            })
            .await
            .unwrap(),
        Outcome::Done
    ));
    let mut bounded = 0;
    for path in fs::read_dir(dir.path().join(".qboot/log/calls")).unwrap() {
        let log: qboot_model::calllog::CallLog =
            serde_json::from_slice(&fs::read(path.unwrap().path()).unwrap()).unwrap();
        if log
            .scope
            .as_deref()
            .is_some_and(|s| s.starts_with("code:TASK-001:"))
        {
            assert_eq!(log.input_limit_tokens, Some(6000));
            assert_eq!(log.status, qboot_model::calllog::CallStatus::Ok);
            assert!(
                log.attempts
                    .iter()
                    .all(|a| a.usage.is_some_and(|u| !u.estimated
                        && u.prompt_tokens > 0
                        && u.prompt_tokens <= 6000))
            );
            bounded += 1;
        }
    }
    assert_eq!(bounded, 5);
    assert_eq!(server.requests().len(), 7);
    assert!(code_loop::accepted(
        &Project::load(dir.path()).unwrap(),
        &code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001")
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scoped_review_overflow_retains_the_candidate_as_unreviewed_without_freezing_tests() {
    use qboot_core::{
        engine::{Command, Outcome},
        review::StopReason,
    };
    let source = "pub fn add(a: i32, b: i32) -> i32 { a - b }\n";
    let (dir, engine, server, _) = engine_setup_with_plan(
        vec![response("test-writer", test_change(3))],
        false,
        |root| {
            fs::write(root.join("src/lib.rs"), source).unwrap();
            let path = root.join(".qboot/prompts/reviewer.md");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let prompt = include_str!("../../../assets/prompts/reviewer.md").replacen(
                "=== TASK ===",
                &format!("{}\n=== TASK ===", "Required review context. ".repeat(950)),
                1,
            );
            fs::write(path, prompt).unwrap();
        },
        scoped_plan(source),
        false,
    )
    .await;
    let outcome = engine
        .run(Command::RunCodeTask {
            task_id: "TASK-001".into(),
        })
        .await
        .unwrap();
    let Outcome::Escalated { run_id, .. } = outcome else {
        panic!("{outcome:?}")
    };
    let ledger = qboot_core::review::load_ledger(dir.path(), &run_id).unwrap();
    assert_eq!(ledger.stop, Some(StopReason::TooLarge));
    assert!(
        !ledger.attempts.last().unwrap().passed,
        "a missing review cannot be a passing attempt"
    );
    assert!(ledger.attempts.last().unwrap().lenses.is_empty());
    assert_eq!(server.requests().len(), 3);
    assert!(!dir.path().join("tests/add.rs").exists());
    assert_eq!(
        fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        source
    );
    let candidate: serde_json::Value = serde_json::from_slice(
        &fs::read(dir.path().join(qboot_core::review::pending_path(&run_id))).unwrap(),
    )
    .unwrap();
    assert_eq!(candidate, test_change(3));
}

async fn engine_setup(
    calls: Vec<qboot_testkit::mock::ScriptedCall>,
) -> (
    tempfile::TempDir,
    qboot_core::engine::Engine,
    qboot_testkit::mock::MockServer,
    qboot_core::engine::Outcome,
) {
    engine_setup_mode(calls, true).await
}

async fn engine_setup_mode(
    calls: Vec<qboot_testkit::mock::ScriptedCall>,
    automatic: bool,
) -> (
    tempfile::TempDir,
    qboot_core::engine::Engine,
    qboot_testkit::mock::MockServer,
    qboot_core::engine::Outcome,
) {
    engine_setup_custom(calls, automatic, |_| {}).await
}

async fn engine_setup_custom(
    calls: Vec<qboot_testkit::mock::ScriptedCall>,
    automatic: bool,
    configure: impl FnOnce(&std::path::Path),
) -> (
    tempfile::TempDir,
    qboot_core::engine::Engine,
    qboot_testkit::mock::MockServer,
    qboot_core::engine::Outcome,
) {
    engine_setup_with_plan(calls, automatic, configure, plan(), true).await
}

async fn engine_setup_with_plan(
    calls: Vec<qboot_testkit::mock::ScriptedCall>,
    automatic: bool,
    configure: impl FnOnce(&std::path::Path),
    task_plan: serde_json::Value,
    insert_test_reviews: bool,
) -> (
    tempfile::TempDir,
    qboot_core::engine::Engine,
    qboot_testkit::mock::MockServer,
    qboot_core::engine::Outcome,
) {
    use qboot_core::engine::{Command, Engine};
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    configure(dir.path());
    if !automatic {
        let path = dir.path().join("qboot.toml");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, format!("{text}\n[planning]\nrun_code_loop=false\n")).unwrap();
    }
    let mut script = vec![
        response("task-carder", task_plan),
        no_findings("completeness"),
    ];
    let mut calls = calls.into_iter().peekable();
    while let Some(call) = calls.next() {
        let test_writer = call.role == "test-writer";
        script.push(call);
        if insert_test_reviews
            && test_writer
            && calls.peek().is_none_or(|next| next.role != "reviewer")
        {
            script.push(no_findings("spec_conformance"));
        }
    }
    let server = qboot_testkit::mock::MockServer::start(qboot_testkit::mock::Scenario::new(script))
        .await
        .unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..ModelConfig::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap()
        .with_log_dir(dir.path().join(".qboot/log/calls")),
    )));
    let proposed = engine.run(Command::PlanSprint0).await.unwrap();
    let result = if let qboot_core::engine::Outcome::PlanProposed { run_id, hash } = proposed {
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        engine.run(Command::PlanSprint0).await.unwrap()
    } else {
        proposed
    };
    (dir, engine, server, result)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_rust_test_repairs_cannot_omit_the_approved_task_inputs() {
    use qboot_core::engine::Outcome;
    let mut task_plan = plan();
    task_plan["tasks"][0]["files"] = json!(["src/add.py", "new:tests/test_add.py"]);
    task_plan["tasks"][0]["contract"] =
        json!({"language":"python","code":"def add(a: int, b: int) -> int:"});
    let invalid = json!({"files":[
        {"path":"tests/test_add.py","content":"# Duplicate file, rejected before execution.\n"},
        {"path":"tests/test_add.py","content":"# Duplicate file, rejected before execution.\n"}
    ],"summary":"A deliberately invalid development control"});
    let (_dir, _engine, server, planned) = engine_setup_with_plan(vec![
        response("test-writer", invalid.clone()), response("repairer", invalid),
    ], true, |root| {
        fs::write(root.join("src/add.py"), "def add(a, b):\n    return a + b\n").unwrap();
        let dir = root.join(".qboot/prompts");fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("repairer.md"), "+++\nrole='repairer'\n+++\nRepair the artifact.\n=== TASK ===\nFix {{artifact_kind}}.\n").unwrap();
    }, task_plan, false).await;
    assert!(matches!(planned, Outcome::Escalated { .. }), "{planned:?}");
    let calls: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|r| r.role == "repairer")
        .collect();
    assert_eq!(calls.len(), 1);
    let user = &calls[0].messages()[1].1;
    assert!(
        user.contains("R-CON-001") && user.contains("def add(a: int, b: int) -> int:"),
        "{user}"
    );
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn implementation_path_guidance_stays_literal_for_author_repair_and_review() {
    use qboot_core::engine::Outcome;
    for path in ["src/{{round}}.rs", "src/{{task_id}}.rs"] {
        let mut task_plan = plan();
        task_plan["tasks"][0]["files"][0] = json!(path);
        let mut code = implementation();
        code["files"][0]["path"] = json!(path);
        let mut unfinished = code.clone();
        unfinished["files"][0]["content"] =
            json!("pub fn add(a: i32, b: i32) -> i32 { todo!() }\n");
        let (_dir, engine, server, planned) = engine_setup_with_plan(
            vec![
                response("test-writer", test_change(3)),
                response("implementer", unfinished),
                response("repairer", code),
                no_findings("spec_conformance"),
                no_findings("edge_cases"),
            ],
            true,
            |root| {
                fs::rename(root.join("src/lib.rs"), root.join(path)).unwrap();
                let manifest = root.join("Cargo.toml");
                let text = fs::read_to_string(&manifest).unwrap();
                fs::write(manifest, format!("{text}\n[lib]\npath='{path}'\n")).unwrap();
            },
            task_plan,
            true,
        )
        .await;
        assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
        let calls: Vec<_> = server
            .requests()
            .into_iter()
            .filter(|r| {
                matches!(r.role.as_str(), "implementer" | "repairer")
                    || (r.role == "reviewer"
                        && r.body.to_string().contains("runnable counterexample"))
            })
            .collect();
        assert_eq!(
            calls.len(),
            4,
            "author, repair and both implementation lenses"
        );
        for call in calls {
            let text = &call.messages()[1].1;
            assert!(
                text.contains(&format!(
                    "Writable implementation outputs (return only these paths): {path}."
                )),
                "{text}"
            );
            assert!(
                !text.contains("src/TASK-001.rs"),
                "a filename became a template: {text}"
            );
        }
        assert!(engine.root().join(path).exists());
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert_eq!(server.remaining(), 0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_authors_and_reviewers_receive_the_actual_project_type() {
    use qboot_core::engine::Outcome;
    let (_dir, _engine, server, planned) = engine_setup_custom(
        vec![
            response("test-writer", test_change(3)),
            response("implementer", implementation()),
            no_findings("spec_conformance"),
            no_findings("edge_cases"),
        ],
        true,
        |root| {
            let config = root.join("qboot.toml");
            let mut parsed: toml::Table = fs::read_to_string(&config).unwrap().parse().unwrap();
            parsed
                .entry("intake")
                .or_insert_with(|| toml::Value::Table(Default::default()))
                .as_table_mut()
                .unwrap()
                .insert("project_type".into(), toml::Value::String("library".into()));
            fs::write(config, toml::to_string(&parsed).unwrap()).unwrap();
            for role in ["test-writer", "implementer", "reviewer"] {
                let dir = root.join(".qboot/prompts");
                fs::create_dir_all(&dir).unwrap();
                let template = qboot_core::prompts::default_text(role).unwrap();
                fs::write(
                    dir.join(format!("{role}.md")),
                    format!("{template}\nProject type: {{{{project_type}}}}.\n"),
                )
                .unwrap();
            }
        },
    )
    .await;
    assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
    for role in ["test-writer", "implementer", "reviewer"] {
        let calls: Vec<_> = server
            .requests()
            .into_iter()
            .filter(|r| r.role == role)
            .collect();
        assert!(!calls.is_empty(), "{role}");
        for call in calls {
            assert!(
                call.messages()[1].1.contains("Project type: library."),
                "{}",
                call.messages()[1].1
            );
        }
    }
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn normal_code_loop_freezes_red_tests_before_accepting_implementation() {
    use qboot_core::engine::{Command, Outcome};
    let (_dir, engine, server, planned) = engine_setup(vec![
        response("test-writer", test_change(3)),
        response("implementer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ])
    .await;
    assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
    assert!(engine.snapshot().sprint0_ready);
    let result = engine
        .run(Command::RunCodeTask {
            task_id: "TASK-001".into(),
        })
        .await
        .unwrap();
    assert_eq!(result, Outcome::Done);
    let project = Project::load(engine.root()).unwrap();
    let state = code_loop::load(&project, "TASK-001");
    assert!(state.red_first && code_loop::accepted(&project, &state));
    assert!(
        qboot_core::gates::g11(&project).0.passed,
        "Sprint 0 leaves backlog approval unchanged"
    );
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
    assert!(
        engine
            .calls()
            .unwrap()
            .calls
            .iter()
            .all(|c| c.scope.is_some()),
        "reviewer calls with no findings still retain their workflow scope"
    );
    let first = server
        .requests()
        .into_iter()
        .find(|r| r.role == "test-writer")
        .unwrap();
    assert!(
        !first.body.to_string().contains("a + b"),
        "the test writer never sees the implementation"
    );
    let code_calls: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|request| {
            matches!(request.role.as_str(), "test-writer" | "implementer")
                || (request.role == "reviewer"
                    && ["Generated tests", "Sprint 0 implementation"]
                        .iter()
                        .any(|kind| request.body.to_string().contains(kind)))
        })
        .collect();
    assert_eq!(code_calls.len(), 5);
    for request in code_calls {
        let text = request.body.to_string();
        assert!(
            text.contains("qboot-declared-rust-config-v1"),
            "{} must receive pinned configuration facts",
            request.role
        );
        assert!(text.contains("2024"));
        assert!(text.contains(&qboot_core::hash::sha256_hex(
            &fs::read(engine.root().join("Cargo.toml")).unwrap()
        )));
    }
    for path in ["scripts/audit.py", "Cargo.lock"] {
        let file = engine.root().join(path);
        let old = fs::read(&file).ok();
        fs::write(&file, "externally changed verification input\n").unwrap();
        assert!(
            !code_loop::accepted(&Project::load(engine.root()).unwrap(), &state),
            "{path} invalidates old evidence"
        );
        match old {
            Some(bytes) => fs::write(file, bytes).unwrap(),
            None => fs::remove_file(file).unwrap(),
        }
        assert!(code_loop::accepted(
            &Project::load(engine.root()).unwrap(),
            &state
        ));
    }
    let mut legacy = state.clone();
    legacy.accepted_inputs = None;
    assert!(
        !code_loop::accepted(&project, &legacy),
        "legacy acceptance needs fresh review, not a synthesized witness"
    );
    let history_path = engine.root().join(qboot_core::execution::HISTORY);
    let original_history = fs::read(&history_path).unwrap();
    let mut history: qboot_core::execution::History =
        serde_json::from_slice(&original_history).unwrap();
    assert_eq!(
        history.runs.len(),
        2,
        "both accepted tests and code remain in replay history"
    );
    history.runs.remove(0);
    fs::write(&history_path, serde_json::to_vec(&history).unwrap()).unwrap();
    assert!(
        qboot_core::execution::plan_inputs(&Project::load(engine.root()).unwrap()).is_err(),
        "a missing intermediate accepted write cannot be skipped"
    );
    assert!(!code_loop::accepted(
        &Project::load(engine.root()).unwrap(),
        &state
    ));
    fs::write(&history_path, &original_history).unwrap();
    fs::remove_file(engine.root().join("tests/add.rs")).unwrap();
    assert!(
        !qboot_core::sprint0::review_gate(&Project::load(engine.root()).unwrap(), false).passed,
        "restoring pre-task bytes cannot erase historical accepted outputs"
    );
    fs::write(
        engine.root().join("tests/add.rs"),
        test_change(3)["files"][0]["content"].as_str().unwrap(),
    )
    .unwrap();
    assert!(code_loop::accepted(
        &Project::load(engine.root()).unwrap(),
        &state
    ));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut witness =
            qboot_core::execution::StageInputs::capture(&Project::load(engine.root()).unwrap())
                .unwrap();
        let test = engine.root().join("tests/add.rs");
        let permissions = fs::metadata(&test).unwrap().permissions();
        fs::set_permissions(
            &test,
            fs::Permissions::from_mode(permissions.mode() | 0o111),
        )
        .unwrap();
        witness
            .advance_tests(&Project::load(engine.root()).unwrap(), "TASK-001", &state)
            .unwrap();
        assert!(
            !witness.matches_fresh(engine.root()),
            "an unchanged byte hash cannot authorize an outside permission change"
        );
        fs::set_permissions(test, permissions).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edits_during_author_or_blind_review_preserve_the_candidate_without_accepting_it() {
    use qboot_core::engine::{Command, Outcome};
    for during_review in [false, true] {
        let edit_path = std::sync::Arc::new(std::sync::Mutex::new(None::<std::path::PathBuf>));
        let edited = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let hook_path = edit_path.clone();
        let hook_edited = edited.clone();
        let edit = move || {
            let path = hook_path.lock().unwrap().clone().unwrap();
            let text = fs::read_to_string(&path).unwrap();
            fs::write(path, format!("{text}\n// outside edit during model call\n")).unwrap();
            hook_edited.store(true, std::sync::atomic::Ordering::SeqCst);
        };
        let mut author = response("implementer", implementation());
        let mut critic = no_findings("spec_conformance");
        if during_review {
            critic = critic.before_reply(edit);
        } else {
            author = author.before_reply(edit);
        }
        let (_dir, engine, server, planned) = engine_setup_mode(
            vec![
                response("test-writer", test_change(3)),
                author,
                critic,
                no_findings("edge_cases"),
            ],
            false,
        )
        .await;
        assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
        *edit_path.lock().unwrap() = Some(engine.root().join(if during_review {
            qboot_core::sprint0::task_path("TASK-001")
        } else {
            "src/lib.rs".into()
        }));
        let result = engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into(),
            })
            .await;
        assert!(edited.load(std::sync::atomic::Ordering::SeqCst));
        let Outcome::Escalated { run_id, .. } = result.unwrap() else {
            panic!("stale candidate accepted")
        };
        let ledger = qboot_core::review::load_ledger(engine.root(), &run_id).unwrap();
        assert_eq!(
            ledger.stop,
            Some(qboot_core::review::StopReason::FrozenInput)
        );
        assert!(
            engine
                .root()
                .join(qboot_core::review::pending_path(&run_id))
                .is_file()
        );
        let changed = if during_review {
            qboot_core::sprint0::task_path("TASK-001")
        } else {
            "src/lib.rs".into()
        };
        assert!(
            fs::read_to_string(engine.root().join(changed))
                .unwrap()
                .contains("outside edit")
        );
        assert!(!code_loop::accepted(
            &Project::load(engine.root()).unwrap(),
            &code_loop::load(&Project::load(engine.root()).unwrap(), "TASK-001")
        ));
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert_eq!(
            server.remaining(),
            if during_review { 1 } else { 2 },
            "no stale follow-up model calls"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn outside_edits_after_planning_cannot_become_a_new_task_baseline() {
    use qboot_core::engine::{Command, Outcome};
    let (_dir, engine, server, planned) = engine_setup_mode(vec![], false).await;
    assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
    assert!(qboot_core::sprint0::review_gate(&Project::load(engine.root()).unwrap(), false).passed);
    let source = engine.root().join("src/lib.rs");
    let original = fs::read_to_string(&source).unwrap();
    fs::write(
        &source,
        format!("{original}\n// outside edit after planning\n"),
    )
    .unwrap();
    assert!(
        !qboot_core::sprint0::review_gate(&Project::load(engine.root()).unwrap(), false).passed,
        "plan approval cannot adopt outside source edits"
    );
    assert!(
        engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into()
            })
            .await
            .is_err()
    );
    assert!(
        fs::read_to_string(&source)
            .unwrap()
            .contains("outside edit")
    );
    assert!(
        server.failures().is_empty(),
        "no model call is authorized on a stale plan"
    );
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_metadata_destination_failure_cannot_partially_publish_reviewed_source() {
    use qboot_core::engine::{Command, Outcome};
    let revised = "pub fn add(a: i32, b: i32) -> i32 { a + b }\n// reviewed implementation\n";
    let (_dir, engine, server, planned) = engine_setup_mode(
        vec![
            response("test-writer", test_change(3)),
            response(
                "implementer",
                json!({"files":[{"path":"src/lib.rs","content":revised}]}),
            ),
            no_findings("spec_conformance")
                .latency(200)
                .chunk_size(4096),
            no_findings("edge_cases"),
        ],
        false,
    )
    .await;
    assert!(matches!(planned, Outcome::Checked { .. }));
    let original = fs::read(engine.root().join("src/lib.rs")).unwrap();
    let interfere = async {
        // This waits for real compiler-backed red-first work under parallel CI;
        // the guard being tested is not a model/command latency limit.
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            while server
                .requests()
                .iter()
                .filter(|r| r.role == "reviewer")
                .count()
                < 3
            {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let state = engine.root().join(code_loop::state_path("TASK-001"));
        fs::rename(&state, engine.root().join(".qboot/code/task-state-backup")).unwrap();
        fs::create_dir(state).unwrap();
    };
    let (result, ()) = tokio::join!(
        engine.run(Command::RunCodeTask {
            task_id: "TASK-001".into()
        }),
        interfere
    );
    assert!(result.is_err());
    assert_eq!(
        fs::read(engine.root().join("src/lib.rs")).unwrap(),
        original,
        "all metadata destinations must be admitted before source files change"
    );
    assert!(server.failures().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reapproving_a_changed_design_does_not_revalidate_old_execution() {
    let (_dir, engine, server, planned) = engine_setup(vec![
        response("test-writer", test_change(3)),
        response("implementer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ])
    .await;
    assert!(
        matches!(planned, qboot_core::engine::Outcome::Checked { .. }),
        "{planned:?}"
    );
    let project = Project::load(engine.root()).unwrap();
    assert!(qboot_core::sprint0::review_gate(&project, true).passed);
    assert!(engine.snapshot().sprint0_ready);
    let path = engine.root().join("docs/architecture.md");
    let old = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        format!("{old}\nThe arithmetic path requires an additional audit boundary. [R-CON-001]\n"),
    )
    .unwrap();
    // Simulate a separately reviewed and approved design revision. IDs and all
    // existing code/tests stay the same; the approved content hash changes.
    let mut project = Project::load(engine.root()).unwrap();
    let (hash, files) = qboot_core::hash::approval_hash(
        engine.root(),
        &qboot_core::hash::layer_artifacts(engine.root(), qboot_core::Layer::Architecture),
    )
    .unwrap();
    let layer = project.state.get_mut(qboot_core::Layer::Architecture);
    layer.approved_hash = Some(hash);
    layer.artifact_hashes = files;
    fs::write(
        engine.root().join(".qboot/state.toml"),
        project.state.write(),
    )
    .unwrap();
    let project = Project::load(engine.root()).unwrap();
    assert!(qboot_core::gates::g11(&project).0.passed);
    assert!(
        !qboot_core::sprint0::review_gate(&project, false).passed,
        "old plan must need review against the new design"
    );
    assert!(
        !code_loop::accepted(&project, &code_loop::load(&project, "TASK-001")),
        "old implementation must not be reused"
    );
    assert!(!project.snapshot(1, &[]).sprint0_ready);
    assert!(server.failures().is_empty());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repair_that_weakens_frozen_tests_escalates_immediately() {
    use qboot_core::{engine::Outcome, review};
    let bad = json!({"files":[{"path":"src/lib.rs","content":"pub fn add(_: i32, _: i32) -> i32 { 0 }\n"}]});
    let weakened =
        json!({"files":[{"path":"tests/add.rs","content":"#[test] fn adds_values() {}\n"}]});
    let (_dir, engine, server, planned) = engine_setup(vec![
        response("test-writer", test_change(3)),
        response("implementer", bad),
        response("repairer", weakened),
    ])
    .await;
    let result = planned;
    let Outcome::Escalated { run_id, .. } = result else {
        panic!("{result:?}")
    };
    let ledger = review::load_ledger(engine.root(), &run_id).unwrap();
    assert_eq!(ledger.stop, Some(review::StopReason::FrozenInput));
    assert_eq!(ledger.attempts.len(), 2);
    assert!(
        fs::read_to_string(engine.root().join("tests/add.rs"))
            .unwrap()
            .contains("assert_eq!")
    );
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upheld_dispute_rewrites_tests_and_must_pass_red_first_again() {
    use qboot_core::engine::{Command, Outcome};
    let dispute = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The test expects four for one plus two; the contract requires their arithmetic sum."});
    let ruling = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The expected value contradicts the specified arithmetic sum.","spec_excerpt":"add returns the arithmetic sum of its two inputs.","ruling":"upheld"});
    let (_dir, engine, server, planned) = engine_setup(vec![
        response("test-writer", test_change(4)),
        response("implementer", implementation()),
        response("repairer", json!({"dispute":dispute})),
        response("test-auditor", ruling),
        response("test-writer", test_change(3)),
        response("repairer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ])
    .await;
    assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
    assert!(engine.snapshot().sprint0_ready);
    let result = engine
        .run(Command::RunCodeTask {
            task_id: "TASK-001".into(),
        })
        .await
        .unwrap();
    assert_eq!(result, Outcome::Done);
    let project = Project::load(engine.root()).unwrap();
    let state = code_loop::load(&project, "TASK-001");
    assert_eq!(state.upheld_disputes, 1);
    assert!(state.red_first && code_loop::accepted(&project, &state));
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
    let audit = server
        .requests()
        .into_iter()
        .find(|r| r.role == "test-auditor")
        .unwrap();
    for request in server
        .requests()
        .into_iter()
        .filter(|r| r.role == "repairer")
    {
        assert!(
            request
                .body
                .to_string()
                .contains("qboot-declared-rust-config-v1")
        );
        assert!(request.body.to_string().contains("2024"));
    }
    assert!(
        !audit.body.to_string().contains("a + b"),
        "the auditor never sees the implementation"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failing_counterexample_is_audited_before_it_joins_frozen_tests() {
    use qboot_core::engine::Outcome;
    let incomplete = json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32, b: i32) -> i32 { if a == 1 && b == 2 { 3 } else { 0 } }\n"}]});
    let evidence = json!({"kind":"counterexample","test_name":"adds_other_values","test_code":"// R-CON-001: addition must work for other inputs.\n#[test]\nfn adds_other_values() { assert_eq!(sample::add(2, 2), 4); }","covers":"R-CON-001"});
    let finding = json!({"lens":"spec_conformance","findings":[{"severity":"blocking","claim":"The implementation only handles one plus two.","evidence":evidence,"fix":"Return the arithmetic sum for all inputs."}]});
    let ruling = json!({"test_name":"adds_other_values","spec_ref":"R-CON-001","reason":"The counterexample checks the arithmetic sum required by the contract.","spec_excerpt":"","ruling":"rejected"});
    let (_dir, engine, server, planned) = engine_setup(vec![
        response("test-writer", test_change(3)),
        response("implementer", incomplete),
        response("reviewer", finding),
        no_findings("edge_cases"),
        response("test-auditor", ruling),
        response("repairer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ])
    .await;
    assert!(matches!(planned, Outcome::Checked { .. }), "{planned:?}");
    let project = Project::load(engine.root()).unwrap();
    let state = code_loop::load(&project, "TASK-001");
    assert_eq!(state.counterexamples, 1);
    assert!(state.test_names.contains(&"adds_other_values".into()));
    assert!(code_loop::accepted(&project, &state));
    assert!(engine.snapshot().sprint0_ready);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
    fs::write(
        engine.root().join("tests/add.rs"),
        "#[test] fn adds_values() {}\n",
    )
    .unwrap();
    let reopened = qboot_core::engine::Engine::open(engine.root(), true).unwrap();
    assert!(
        !reopened.snapshot().sprint0_ready,
        "a changed frozen test invalidates readiness on reopen"
    );
}

fn setup() -> (tempfile::TempDir, Project, TaskDoc) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a+b }\n",
    )
    .unwrap();
    fs::write(dir.path().join("qboot.toml"), "[intake]\nname='sample'\n").unwrap();
    let project = Project::load(dir.path()).unwrap();
    let task = TaskDoc {
        id: "TASK-001".into(),
        story: "sprint0".into(),
        title: "Add values".into(),
        est_lines: 30,
        files: vec!["src/lib.rs".into(), "new:tests/add.rs".into()],
        context_files: vec![],
        depends_on: vec![],
        tests: vec!["adds_values".into()],
        text: "## Contract\n```rust\npub fn add(a: i32, b: i32) -> i32;\n```\n".into(),
    };
    (dir, project, task)
}

#[test]
fn red_first_requires_a_real_discovered_failure_from_the_stub() {
    let (_dir, project, task) = setup();
    let state = TaskState {
        test_names: task.tests.clone(),
        ..TaskState::default()
    };
    let candidate = |code: &str| json!({"files":[{"path":"tests/add.rs","content":code}]});
    let verify = |v: &serde_json::Value| {
        code_loop::verify(
            &project,
            &task,
            &state,
            true,
            v,
            &CancellationToken::new(),
            &mut |_, _| {},
        )
    };
    let good = candidate("#[test]\nfn adds_values() { assert_eq!(sample::add(1, 2), 3); }\n");
    assert!(code_loop::precheck(&project, &task, &state, true, &good).is_empty());
    assert!(verify(&good).is_empty());
    assert!(
        !verify(&candidate(
            "#[test]\nfn adds_values() { assert_eq!(1+2, 3); }\n"
        ))
        .is_empty(),
        "passing without invoking the stub is not red-first"
    );
    assert!(
        !verify(&candidate(
            "#[test]\nfn wrong_name() { assert_eq!(sample::add(1, 2), 3); }\n"
        ))
        .is_empty(),
        "a missing planned test is not red-first"
    );
    assert!(
        !verify(&candidate(
            "#[test]\nfn adds_values() { sample::missing(); }\n"
        ))
        .is_empty(),
        "a compile error is not red-first"
    );
    assert_eq!(
        fs::read_to_string(project.root.join("src/lib.rs")).unwrap(),
        "pub fn add(a: i32, b: i32) -> i32 { a+b }\n"
    );
    assert!(
        !project.root.join("tests/add.rs").exists(),
        "verification never writes tests into the project"
    );
}

#[test]
fn implementer_cannot_change_frozen_tests_or_escape_the_task() {
    let (_dir, project, task) = setup();
    fs::create_dir_all(project.root.join("tests")).unwrap();
    fs::write(project.root.join("tests/add.rs"), "frozen test\n").unwrap();
    let state = TaskState {
        frozen_hashes: [(
            "tests/add.rs".into(),
            qboot_core::hash::sha256_hex(b"frozen test\n"),
        )]
        .into(),
        ..TaskState::default()
    };
    let candidate = json!({"files":[{"path":"tests/add.rs","content":"weakened test"}]});
    assert!(
        code_loop::precheck(&project, &task, &state, false, &candidate)
            .iter()
            .any(|e| e.code == "code.frozen_input")
    );
    let escape = json!({"files":[{"path":"../escape.rs","content":"anything"}]});
    assert!(
        code_loop::precheck(&project, &task, &state, false, &escape)
            .iter()
            .any(|e| e.code == "code.path")
    );
}

#[cfg(unix)]
#[test]
fn implementer_cannot_replace_a_read_only_task_target() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, project, task) = setup();
    fs::set_permissions(
        project.root.join("src/lib.rs"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let errors = code_loop::precheck(
        &project,
        &task,
        &TaskState::default(),
        false,
        &implementation(),
    );
    assert!(
        errors
            .iter()
            .any(|e| e.code == "code.target" && e.message.contains("read-only")),
        "{errors:?}"
    );
}

#[test]
fn protected_paths_are_case_insensitive_even_when_the_task_declares_them() {
    let (_dir, project, mut task) = setup();
    for path in [
        "DOCS/rogue.rs",
        "BACKLOG/rogue.rs",
        "SPRINTS/rogue.rs",
        ".QBOOT/rogue.rs",
        ".GIT/rogue.rs",
        "QBOOT.TOML",
        "TARGET/rogue.rs",
        "src/NODE_MODULES/rogue.rs",
        "DIST/rogue.rs",
        ".VENV/rogue.rs",
    ] {
        if let Some(parent) = project.root.join(path).parent() {
            fs::create_dir_all(parent).unwrap();
        }
        task.files = vec![format!("new:{path}")];
        let value = json!({"files":[{"path":path,"content":"pub fn rogue() {}\n"}]});
        let errors = code_loop::precheck(&project, &task, &TaskState::default(), false, &value);
        assert!(
            errors.iter().any(|e| e.code == "code.path"),
            "{path}: {errors:?}"
        );
    }
}

#[test]
fn an_exact_edit_reconstructs_and_tests_a_large_file_without_returning_its_contents() {
    let (_dir, project, mut task) = setup();
    fs::create_dir(project.root.join("scripts")).unwrap();
    fs::write(
        project.root.join("scripts/check.sh"),
        "#!/bin/sh\nset -eu\ncargo test --offline\n",
    )
    .unwrap();
    let prefix = "// Preserve this unrelated source byte-for-byte.\r\n".repeat(1600);
    let original = "pub fn add(a: i32, b: i32) -> i32 { 0 }\n";
    let source = format!("{prefix}{original}");
    fs::write(project.root.join("src/lib.rs"), &source).unwrap();
    fs::create_dir(project.root.join("tests")).unwrap();
    let tests = "#[test]\nfn adds_values() { assert_eq!(sample::add(1,2),3); }\n";
    fs::write(project.root.join("tests/add.rs"), tests).unwrap();
    let source_hash = qboot_core::hash::sha256_hex(source.as_bytes());
    let scope = json!({"version":1,"files":[{"path":"src/lib.rs","source_sha256":source_hash,"spans":[{"start":prefix.len(),"text":original}]}]});
    task.text
        .push_str(&format!("\n## Exact edit scope\n```json\n{scope}\n```\n"));
    let value = json!({"edits":[{"path":"src/lib.rs","source_sha256":source_hash,"replacements":[{"old":"{ 0 }","new":"{ a + b }"}]}],"summary":"Implement addition in the approved span"});
    let state = TaskState {
        red_first: true,
        test_names: task.tests.clone(),
        frozen_hashes: [(
            "tests/add.rs".into(),
            qboot_core::hash::sha256_hex(tests.as_bytes()),
        )]
        .into(),
        ..Default::default()
    };
    let errors = code_loop::precheck(&project, &task, &state, false, &value);
    assert!(errors.is_empty(), "{errors:?}");
    let errors = code_loop::verify(
        &project,
        &task,
        &state,
        false,
        &value,
        &CancellationToken::new(),
        &mut |_, _| {},
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        fs::read_to_string(project.root.join("src/lib.rs")).unwrap(),
        source
    );
    for (bad, expected) in [
        (
            json!({"edits":[{"path":"src/lib.rs","source_sha256":"0".repeat(64),"replacements":[{"old":"{ 0 }","new":"{ a+b }"}]}]}),
            "code.exact_edit",
        ),
        (
            json!({"edits":[{"path":"tests/add.rs","source_sha256":source_hash,"replacements":[{"old":"3","new":"0"}]}]}),
            "code.exact_edit",
        ),
        (
            json!({"edits":[{"path":"src/lib.rs","source_sha256":source_hash,"replacements":[{"old":"// Preserve","new":"// Change"}]}]}),
            "code.exact_edit",
        ),
    ] {
        let errors = code_loop::precheck(&project, &task, &state, false, &bad);
        assert!(errors.iter().any(|e| e.code == expected), "{errors:?}");
    }
}

#[test]
fn exact_edit_counterexamples_execute_the_reconstructed_candidate() {
    let (_dir, project, mut task) = setup();
    fs::create_dir(project.root.join("docs")).unwrap();
    fs::write(
        project.root.join("docs/requirements.toml"),
        "[[requirement]]\nid='R-CON-001'\nlayer='contracts'\ntext='Return the arithmetic sum.'\n",
    )
    .unwrap();
    let project = Project::load(&project.root).unwrap();
    fs::create_dir(project.root.join("tests")).unwrap();
    let tests = "#[test]\nfn adds_values() { assert_eq!(sample::add(1,2),3); }\n";
    fs::write(project.root.join("tests/add.rs"), tests).unwrap();
    let source = fs::read_to_string(project.root.join("src/lib.rs")).unwrap();
    let source_hash = qboot_core::hash::sha256_hex(source.as_bytes());
    let scope = json!({"version":1,"files":[{"path":"src/lib.rs","source_sha256":source_hash,"spans":[{"start":0,"text":source}]}]});
    task.text
        .push_str(&format!("\n## Exact edit scope\n```json\n{scope}\n```\n"));
    let candidate = json!({"edits":[{"path":"src/lib.rs","source_sha256":source_hash,"replacements":[{"old":"a+b","new":"3"}]}]});
    let state = TaskState {
        test_names: task.tests.clone(),
        frozen_hashes: [(
            "tests/add.rs".into(),
            qboot_core::hash::sha256_hex(tests.as_bytes()),
        )]
        .into(),
        ..Default::default()
    };
    let evidence = json!({"covers":"R-CON-001","test_name":"adds_other_values","test_code":"#[test] fn adds_other_values() { assert_eq!(sample::add(2,3),5); }"});
    assert!(matches!(
        code_loop::counterexample(
            &project,
            &task,
            &state,
            &evidence,
            &candidate,
            &CancellationToken::new()
        ),
        qboot_core::evidence::Verdict::Verified
    ));
    assert_eq!(
        fs::read_to_string(project.root.join("src/lib.rs")).unwrap(),
        source
    );
    assert_eq!(
        fs::read_to_string(project.root.join("tests/add.rs")).unwrap(),
        tests
    );
}

#[test]
fn approved_dispute_schema_accepts_no_code_but_rejects_mixed_responses() {
    let dispute = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The expectation contradicts the approved contract."});
    let schemas = qboot_model::SchemaStore::builtin().unwrap();
    for candidate in [
        json!({"dispute":dispute}),
        json!({"files":[],"dispute":dispute}),
    ] {
        assert!(
            schemas
                .validate("code_change", &candidate)
                .unwrap()
                .is_empty()
        );
    }
    assert!(
        !schemas
            .validate("code_change", &json!({"files":[]}))
            .unwrap()
            .is_empty()
    );
    assert!(
        !schemas
            .validate(
                "code_change",
                &json!({"files":[{"path":"src/lib.rs","content":"changed"}],"dispute":dispute})
            )
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_authorized_rewrite_preserves_other_tests_and_handles_rust_literals() {
    let before = "// fn adds_values() { fake }\n#[test]\nfn adds_values() { let text = r#\" } café { \"#; /* } */ assert_eq!(1, 2); }\n#[test]\nfn other() { assert!(true); }\n";
    let after = before.replace("assert_eq!(1, 2)", "assert_eq!(1, 1)");
    assert!(code_loop::rewrite_only(before, &after, "adds_values"));
    assert!(!code_loop::rewrite_only(
        before,
        &after.replace("assert!(true)", "assert!(false)"),
        "adds_values"
    ));
    assert!(!code_loop::rewrite_only(
        before,
        &after.replace("#[test]\nfn other", "#[test]\n#[ignore]\nfn other"),
        "adds_values"
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blind_contract_review_repairs_a_wrong_expectation_before_test_freeze() {
    use qboot_core::engine::Outcome;
    let finding = json!({"lens":"spec_conformance","findings":[{"severity":"blocking","claim":"The expected result contradicts the arithmetic contract.","evidence":{"kind":"contradiction","excerpt":"assert_eq!(sample::add(1, 2), 4)","against":"R-CON-001"},"fix":"Expect three for one plus two."}]});
    let (_dir, engine, server, result) = engine_setup(vec![
        response("test-writer", test_change(4)),
        response("reviewer", finding),
        response("repairer", test_change(3)),
        no_findings("spec_conformance"),
        response("implementer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ])
    .await;
    assert!(matches!(result, Outcome::Checked { .. }), "{result:?}");
    let snapshot = engine.snapshot();
    let task = &snapshot.sprint0.unwrap().tasks[0];
    assert!(task.accepted && task.state.red_first);
    assert_eq!(task.state.upheld_disputes, 0);
    let tests =
        qboot_core::review::load_ledger(engine.root(), task.state.test_run.as_deref().unwrap())
            .unwrap();
    assert_eq!(tests.attempts.len(), 2);
    let request = server
        .requests()
        .into_iter()
        .find(|r| {
            r.role == "reviewer"
                && r.body
                    .to_string()
                    .contains("assert_eq!(sample::add(1, 2), 4)")
        })
        .unwrap();
    assert!(
        !request.body.to_string().contains("a + b"),
        "the test reviewer must never see the implementation"
    );
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn audit_requests_require_a_ruling_and_keep_the_same_schema_and_rust_facts_on_repair() {
    use qboot_core::engine::Outcome;
    let dispute = json!({"dispute":{"test_name":"adds_values","spec_ref":"R-CON-001","reason":"One plus two must be three."}});
    let bad = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"Wrong expectation","spec_excerpt":"invented quotation","ruling":"upheld"});
    let good = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The assertion expects four instead of the sum three.","spec_excerpt":"add returns the arithmetic sum of its two inputs.","ruling":"upheld"});
    let (_dir, engine, server, outcome) = engine_setup_custom(vec![
        response("test-writer", test_change(4)),
        response("implementer", implementation()),
        response("repairer", dispute),
        response("test-auditor", bad),
        response("repairer", good),
        response("test-writer", test_change(3)),
        response("repairer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ], true, |root| {
        let body = qboot_core::assets::PROMPTS.iter().find(|(name, _)| *name == "repairer.md").unwrap().1;
        let boundary = body.find("\n+++\n").unwrap();
        let added = "\n[[slot]]\nname = \"Implementation sentinel\"\nsource = \"file:src/lib.rs\"\npriority = 1\n";
        let text = format!("{}{}{}", &body[..boundary], added, &body[boundary..]);
        fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        fs::write(root.join(".qboot/prompts/repairer.md"), text).unwrap();
    })
    .await;
    assert!(matches!(outcome, Outcome::Checked { .. }), "{outcome:?}");
    let audit: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|r| {
            r.role == "test-auditor"
                || (r.role == "repairer" && r.body.to_string().contains("test dispute ruling"))
        })
        .collect();
    assert_eq!(audit.len(), 2);
    let manifest =
        qboot_core::hash::sha256_hex(&fs::read(engine.root().join("Cargo.toml")).unwrap());
    for request in audit {
        assert_eq!(
            request.body["response_format"]["json_schema"]["name"],
            "test_audit"
        );
        let required = request.body["response_format"]["json_schema"]["schema"]["required"]
            .as_array()
            .unwrap();
        assert!(required.contains(&json!("ruling")));
        let text = request.body.to_string();
        assert!(text.contains("qboot-declared-rust-config-v1"));
        assert!(text.contains(&manifest));
        assert!(text.contains("2024"));
        assert!(
            !text.contains("a + b"),
            "auditing remains blind to implementation"
        );
    }
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(
        code_loop::load(&Project::load(engine.root()).unwrap(), "TASK-001").upheld_disputes,
        1
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_first_auditor_call_leaves_no_dangling_cache_and_reopens_without_lost_work() {
    use qboot_core::engine::{Command, Engine, Outcome};
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use std::sync::Arc;
    let dispute = json!({"dispute":{"test_name":"adds_values","spec_ref":"R-CON-001","reason":"One plus two is three, not four."}});
    let ruling = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The expectation contradicts the arithmetic sum.","spec_excerpt":"add returns the arithmetic sum of its two inputs.","ruling":"upheld"});
    let (dir, engine, server, plan) = engine_setup_mode(
        vec![
            response("test-writer", test_change(4)),
            response("implementer", implementation()),
            response("repairer", dispute),
            response("test-auditor", json!({}))
                .fault(qboot_testkit::mock::Fault::ReasoningExhausted),
            response("test-auditor", ruling),
            response("test-writer", test_change(3)),
            response("repairer", implementation()),
            no_findings("spec_conformance"),
            no_findings("edge_cases"),
        ],
        false,
    )
    .await;
    assert!(matches!(plan, Outcome::Checked { .. }), "{plan:?}");
    assert!(
        engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into()
            })
            .await
            .is_err()
    );
    let before = code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001").frozen_hashes;
    assert!(!before.is_empty());
    let cache = dir.path().join(".qboot/code/audits");
    assert_eq!(
        fs::read_dir(&cache).map(|items| items.count()).unwrap_or(0),
        0,
        "a failed first call must not publish a pointer to an unrecorded ledger"
    );
    let subjects: Vec<_> = fs::read_dir(dir.path().join(".qboot/review"))
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".audit.json"))
        .map(|p| {
            let bytes = fs::read(&p).unwrap();
            (p, bytes)
        })
        .collect();
    assert_eq!(subjects.len(), 1);
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.role == "test-auditor")
            .count(),
        1
    );
    drop(engine);
    let engine = Engine::open(dir.path(), false).unwrap();
    assert!(!engine.read_only());
    assert_eq!(
        code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001").frozen_hashes,
        before
    );
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..ModelConfig::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap()
        .with_log_dir(dir.path().join(".qboot/log/calls")),
    )));
    assert_eq!(
        engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into()
            })
            .await
            .unwrap(),
        Outcome::Done
    );
    assert!(code_loop::accepted(
        &Project::load(dir.path()).unwrap(),
        &code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001")
    ));
    for (path, bytes) in subjects {
        assert_eq!(
            fs::read(path).unwrap(),
            bytes,
            "orphan subject remains immutable"
        );
    }
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.role == "test-auditor")
            .count(),
        2
    );
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    for item in fs::read_dir(cache).unwrap() {
        let value: serde_json::Value =
            serde_json::from_slice(&fs::read(item.unwrap().path()).unwrap()).unwrap();
        let ledger =
            qboot_core::review::load_ledger(dir.path(), value["run_id"].as_str().unwrap()).unwrap();
        assert_eq!(ledger.status, qboot_core::review::ReviewStatus::Accepted);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changed_audit_subjects_and_cache_mappings_refuse_before_resume_or_reuse() {
    use qboot_core::{
        conduct::EscalationAction,
        engine::{Command, Outcome},
    };
    for edit_subject in [true, false] {
        let dispute = json!({"dispute":{"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The expected four contradicts the sum."}});
        let bad = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"Wrong expectation","spec_excerpt":"invented quotation","ruling":"upheld"});
        let (_dir, engine, server, outcome) = engine_setup(vec![
            response("test-writer", test_change(4)),
            response("implementer", implementation()),
            response("repairer", dispute),
            response("test-auditor", bad.clone()),
            response("repairer", bad),
        ])
        .await;
        let Outcome::Escalated { run_id, .. } = outcome else {
            panic!("expected audit escalation: {outcome:?}")
        };
        let subject = format!(".qboot/review/{run_id}.audit.json");
        let cache = fs::read_dir(engine.root().join(".qboot/code/audits"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let target = if edit_subject {
            engine.root().join(&subject)
        } else {
            cache
        };
        let original_subject = fs::read(engine.root().join(&subject)).unwrap();
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
        value["test_text"] = "A different test subject, with the same test name.".into();
        let edited = serde_json::to_vec_pretty(&value).unwrap();
        fs::write(&target, &edited).unwrap();
        let before =
            code_loop::load(&Project::load(engine.root()).unwrap(), "TASK-001").frozen_hashes;
        let requests = server.requests().len();
        let command = if edit_subject {
            Command::ResolveEscalation {
                run_id,
                action: EscalationAction::RetryWithNote {
                    note: "Check the original frozen test.".into(),
                },
            }
        } else {
            Command::RunCodeTask {
                task_id: "TASK-001".into(),
            }
        };
        let result = engine.run(command).await;
        assert!(
            result.is_err(),
            "an altered audit subject/cache must be refused: {result:?}"
        );
        assert_eq!(
            server.requests().len(),
            requests,
            "refuse before another model request"
        );
        assert_eq!(fs::read(&target).unwrap(), edited, "preserve outside edits");
        assert_eq!(
            code_loop::load(&Project::load(engine.root()).unwrap(), "TASK-001").frozen_hashes,
            before
        );
        if !edit_subject {
            assert_eq!(
                fs::read(engine.root().join(subject)).unwrap(),
                original_subject
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_escalated_audit_resumes_without_losing_the_disputed_candidate() {
    use qboot_core::{
        conduct::EscalationAction,
        engine::{Command, Outcome},
    };
    let dispute = json!({"dispute":{"test_name":"adds_values","spec_ref":"R-CON-001","reason":"The contract requires three, not four."}});
    let bad_ruling = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"Incorrect quotation","spec_excerpt":"an invented sentence","ruling":"upheld"});
    let ruling = json!({"test_name":"adds_values","spec_ref":"R-CON-001","reason":"One plus two is three.","spec_excerpt":"add returns the arithmetic sum of its two inputs.","ruling":"upheld"});
    let (_dir, engine, server, result) = engine_setup(vec![
        response("test-writer", test_change(4)),
        response("implementer", implementation()),
        response("repairer", dispute),
        response("test-auditor", bad_ruling.clone()),
        response("repairer", bad_ruling),
        response("repairer", ruling),
        response("test-writer", test_change(3)),
        response("repairer", implementation()),
        no_findings("spec_conformance"),
        no_findings("edge_cases"),
    ])
    .await;
    let Outcome::Escalated { run_id, .. } = result else {
        panic!("expected audit escalation: {result:?}")
    };
    assert_eq!(
        qboot_core::review::load_ledger(engine.root(), &run_id)
            .unwrap()
            .kind,
        "test_dispute"
    );
    let outcome = engine
        .run(Command::ResolveEscalation {
            run_id,
            action: EscalationAction::RetryWithNote {
                note: "Quote the approved arithmetic contract exactly.".into(),
            },
        })
        .await
        .unwrap();
    assert_eq!(outcome, Outcome::Done);
    let project = Project::load(engine.root()).unwrap();
    let state = code_loop::load(&project, "TASK-001");
    assert!(code_loop::accepted(&project, &state));
    assert_eq!(state.upheld_disputes, 1);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_operator_decision_cannot_freeze_tests_or_accept_implementation() {
    use qboot_core::engine::{Command, Outcome};
    let prompt = json!({"question":"What should addition do on integer overflow?",
        "why":"This decides overflow behaviour. I recommend rejecting overflow because it prevents a silently incorrect result.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
        "proposed_default":"Reject overflow", "options":["Reject overflow","Wrap within the integer range"]});
    for tests in [false, true] {
        let evidence = if tests {
            json!({"kind":"contradiction","excerpt":"sample::add(1, 2)","against":"R-CON-001"})
        } else {
            json!({"kind":"counterexample","test_name":"adds_tens_counterexample","test_code":"// R-CON-001\n#[test]\nfn adds_tens_counterexample() { assert_eq!(sample::add(10,20),30); }\n","covers":"R-CON-001"})
        };
        let finding = json!({"lens":"spec_conformance","findings":[{
            "severity":"blocking","claim":"An operator decision is required before accepting this change.",
            "evidence":evidence,"question_for_user":prompt}]});
        let mut script = vec![response("test-writer", test_change(3))];
        if tests {
            script.push(response("reviewer", finding.clone()));
        }
        let changed = if tests {
            implementation()
        } else {
            json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32,b: i32)->i32 { if a==10 && b==20 { 0 } else { a+b } }\n"}]})
        };
        script.push(response("implementer", changed));
        if tests {
            script.push(no_findings("spec_conformance"));
        } else {
            script.push(response("reviewer", finding));
        }
        script.push(no_findings("edge_cases"));
        let (_dir, engine, server, planned) = engine_setup_mode(script, false).await;
        assert!(matches!(planned, Outcome::Checked { .. }));
        let source = fs::read(engine.root().join("src/lib.rs")).unwrap();
        let outcome = engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into(),
            })
            .await
            .unwrap();
        let inspected = Project::load(engine.root()).unwrap();
        let review_key = format!(
            "{}/{}",
            qboot_core::sprint0::task_path("TASK-001"),
            if tests { "tests" } else { "code" }
        );
        let panel = qboot_core::review::panel(&inspected, &review_key).unwrap();
        assert!(
            panel.findings.iter().any(|f| f.verified() && f.asks()),
            "the fixture must establish a verified decision: {:?}",
            panel.findings
        );
        let Outcome::Escalated { run_id, .. } = outcome else {
            panic!("an unanswered decision was accepted (tests={tests}): {outcome:?}");
        };
        let ledger = qboot_core::review::load_ledger(engine.root(), &run_id).unwrap();
        assert_eq!(
            serde_json::to_value(ledger.stop).unwrap(),
            "operator_decision"
        );
        assert!(
            ledger
                .attempts
                .last()
                .unwrap()
                .findings
                .iter()
                .any(|f| f.verified() && f.asks())
        );
        assert_eq!(fs::read(engine.root().join("src/lib.rs")).unwrap(), source);
        if tests {
            assert!(!engine.root().join("tests/add.rs").exists());
        }
        let p = Project::load(engine.root()).unwrap();
        assert!(!code_loop::accepted(&p, &code_loop::load(&p, "TASK-001")));
        assert!(
            !server.requests().iter().any(|r| r.role == "repairer"),
            "models cannot answer an operator decision"
        );
    }
}
