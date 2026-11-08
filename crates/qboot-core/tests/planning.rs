//! M10 planning gates and file ownership. Tests exercise files, not UI state.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use qboot_core::{
    planning::{self, StoryDoc, StoryStatus, artifacts, gates},
    project::Project,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn apply(root: &Path, changes: qboot_core::interview::Changes) {
    for path in changes.remove {
        let _ = fs::remove_file(root.join(path));
    }
    for (path, text) in changes.files {
        write(root, &path, &text);
    }
}
fn project(root: &Path) -> Project {
    write(
        root,
        "qboot.toml",
        "[intake]\nname = 'pilot'\n\n[model]\ncontext_tokens = 32768\nbudget_ratio = 0.6\n",
    );
    write(root, "CONVENTIONS.md", "# Conventions\nUse Rust.\n");
    write(
        root,
        "docs/diagrams/conventions.md",
        include_str!("../../../assets/templates/common/docs/diagrams/conventions.md"),
    );
    write(
        root,
        "docs/requirements.toml",
        "[[requirement]]\nid='R-VIS-001'\nlayer='vision'\ntext='Invite users'\n",
    );
    Project::load(root).unwrap()
}
fn stories() -> Value {
    json!({"epics":[{"key":"tmp:1","title":"Onboarding","traces":["R-VIS-001"]}],"stories":[{
        "key":"tmp:2","epic":"tmp:1","title":"Invite a pilot","role":"Coordinator","capability":"invite a pilot","outcome":"the pilot can sign in",
        "acceptance":[{"given":"a coordinator","when":"an invitation is sent","then":"the pilot gets a sign-in link","traces":["R-VIS-001"]}],
        "depends_on":[],"priority":1,"screens":[],"walking_skeleton":true,"traces":["R-VIS-001"]
    }],"new_questions":[]})
}
fn split(p: &Project) {
    assert!(artifacts::check_stories(p, &stories()).is_empty());
    apply(
        &p.root,
        artifacts::apply_stories(
            p,
            &serde_json::from_value(stories()).unwrap(),
            "2026-10-30T12:00:00Z",
        )
        .0,
    );
}
fn tests(id: &str, covers: Vec<String>) -> Value {
    json!({"story":id,"tests":[{"name":"invite_sends_link","given":"a coordinator","when":"an invitation is sent","then":"a sign-in link is queued","covers":covers}]})
}
fn card(lines: u32) -> Value {
    json!({"tasks":[{"key":"tmp:1","title":"Queue invitation","story":"STORY-001","files":["new:src/invite.rs"],"contract":{"language":"rust","code":"fn invite() -> Result<(), Error>;"},"behaviour":[{"text":"Queue the sign-in link","traces":["AC1"]}],"tests":[{"name":"invite_sends_link","covers":["AC1"]}],"edge_cases":[],"depends_on":[],"est_lines":lines,"context_files":["CONVENTIONS.md"]}]})
}

#[test]
fn proposed_task_cannot_declare_an_existing_file_new() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let p = Project::load(dir.path()).unwrap();
    apply(
        dir.path(),
        artifacts::apply_tests(
            &p,
            &serde_json::from_value(tests("STORY-001", vec!["AC1".into()])).unwrap(),
        ),
    );
    write(dir.path(), "src/invite.rs", "pub fn invite() {}\n");
    let p = Project::load(dir.path()).unwrap();
    let issues = artifacts::check_tasks(&p, "STORY-001", &card(80));
    assert!(
        issues
            .iter()
            .any(|i| i.code == "task_cards.target" && i.message.contains("already exists")),
        "{issues:?}"
    );
    let mut existing = card(80);
    existing["tasks"][0]["files"] = json!(["src/invite.rs"]);
    assert!(artifacts::check_tasks(&p, "STORY-001", &existing).is_empty());
}

#[cfg(unix)]
#[test]
fn proposed_tasks_refuse_read_only_files_even_with_new_prefix() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let p = Project::load(dir.path()).unwrap();
    apply(
        dir.path(),
        artifacts::apply_tests(
            &p,
            &serde_json::from_value(tests("STORY-001", vec!["AC1".into()])).unwrap(),
        ),
    );
    write(dir.path(), "src/invite.rs", "pub fn invite() {}\n");
    fs::set_permissions(
        dir.path().join("src/invite.rs"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let p = Project::load(dir.path()).unwrap();
    for path in ["src/invite.rs", "new:src/invite.rs"] {
        let mut value = card(80);
        value["tasks"][0]["files"] = json!([path]);
        let issues = artifacts::check_tasks(&p, "STORY-001", &value);
        assert!(
            issues
                .iter()
                .any(|i| i.code == "task_cards.target" && i.message.contains("read-only")),
            "{issues:?}"
        );
        value["tasks"][0]["story"] = json!("sprint0");
        value["tasks"][0]["tests"][0]["covers"] = json!(["R-VIS-001"]);
        let issues = qboot_core::sprint0::check(&p, &value);
        assert!(
            issues
                .iter()
                .any(|i| i.code == "sprint0.target" && i.message.contains("read-only")),
            "{issues:?}"
        );
    }
}

#[test]
fn sprint0_trace_diagnostic_identifies_the_invalid_reference_not_the_valid_one() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let mut value = card(80);
    value["tasks"][0]["story"] = json!("sprint0");
    value["tasks"][0]["tests"][0]["covers"] = json!(["R-VIS-001", "AC00"]);
    let issues = qboot_core::sprint0::check(&p, &value);
    let diagnostic = issues
        .iter()
        .find(|i| {
            i.message
                .starts_with("invite_sends_link cites unknown or inactive traces:")
        })
        .expect("specific trace failure");
    assert!(diagnostic.message.contains("AC00"));
    assert!(!diagnostic.message.contains("R-VIS-001"));
    assert!(diagnostic.message.contains("no story-local AC labels"));
}

#[test]
fn split_test_and_card_round_trip_without_replacing_human_sections() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let mut p = Project::load(dir.path()).unwrap();
    let path = planning::story_path("STORY-001");
    let text = fs::read_to_string(dir.path().join(&path)).unwrap().replace(
        "## Out of scope\n",
        "## Out of scope\nHuman-owned detail. [R-VIS-001]\n",
    );
    write(dir.path(), &path, &text);
    let list = tests("STORY-001", vec!["AC1".into()]);
    assert!(artifacts::check_tests(&p, "STORY-001", &list).is_empty());
    apply(
        dir.path(),
        artifacts::apply_tests(&p, &serde_json::from_value(list).unwrap()),
    );
    p = Project::load(dir.path()).unwrap();
    assert_eq!(
        planning::status(&p, &p.backlog.stories[0]),
        StoryStatus::Ready
    );
    assert!(gates::templates(&p).passed, "{:?}", gates::templates(&p));
    assert!(
        gates::traceability(&p).passed,
        "{:?}",
        gates::traceability(&p)
    );
    let errors = artifacts::check_tasks(&p, "STORY-001", &card(120));
    assert!(errors.is_empty(), "{errors:?}");
    apply(
        dir.path(),
        artifacts::apply_tasks(&p, "STORY-001", &serde_json::from_value(card(120)).unwrap()),
    );
    let p = Project::load(dir.path()).unwrap();
    assert_eq!(
        planning::status(&p, &p.backlog.stories[0]),
        StoryStatus::Carded
    );
    assert!(gates::g9(&p, &p.backlog.stories[0]).passed);
    assert!(
        StoryDoc::read(&p, "STORY-001")
            .unwrap()
            .text
            .contains("Human-owned detail.")
    );
    assert!(
        gates::traceability(&p).passed,
        "{:?}",
        gates::traceability(&p)
    );
    assert!(gates::templates(&p).passed, "{:?}", gates::templates(&p));
    let old_ids = p.ids.write();
    let before = StoryDoc::read(&p, "STORY-001").unwrap();
    let set = serde_json::from_value(stories()).unwrap();
    apply(
        dir.path(),
        artifacts::apply_stories(&p, &set, "2026-10-30T00:00:00Z").0,
    );
    let p = Project::load(dir.path()).unwrap();
    assert_eq!(p.backlog.stories[0].id, "STORY-001");
    assert_eq!(p.backlog.epics[0].id, "E-001");
    assert_eq!(
        p.ids.write(),
        old_ids,
        "unchanged entities do not allocate fresh IDs"
    );
    let after = StoryDoc::read(&p, "STORY-001").unwrap();
    for heading in ["Test list", "Tasks", "Out of scope"] {
        assert_eq!(
            planning::section(&before.text, heading),
            planning::section(&after.text, heading)
        );
    }
    assert_eq!(
        planning::status(&p, &p.backlog.stories[0]),
        StoryStatus::Carded
    );
}

#[test]
fn g8_requires_each_contract_transition_and_accepts_coverage_across_stories() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let mut set = stories();
    let mut second = set["stories"][0].clone();
    second["key"] = json!("tmp:3");
    set["stories"].as_array_mut().unwrap().push(second);
    apply(
        dir.path(),
        artifacts::apply_stories(&p, &serde_json::from_value(set).unwrap(), "now").0,
    );
    let diagram: Value = serde_json::from_str(include_str!(
        "../../qboot-diagram/fixtures/state-small.json"
    ))
    .unwrap();
    write(
        dir.path(),
        "docs/diagrams/contracts/doc-lifecycle.json",
        &json!({"qboot_diagram":1,"layer":"contracts","version":1,"diagram":diagram}).to_string(),
    );
    let p = Project::load(dir.path()).unwrap();
    let report = gates::g8(&p);
    assert!(!report.passed);
    assert_eq!(report.items.len(), 3);
    let mut covers: Vec<_> = gates::transitions(&p).into_iter().collect();
    let last = covers.pop().unwrap();
    covers.push("AC1".into());
    let list = tests("STORY-001", covers);
    assert!(artifacts::check_tests(&p, "STORY-001", &list).is_empty());
    apply(
        dir.path(),
        artifacts::apply_tests(&p, &serde_json::from_value(list).unwrap()),
    );
    let p = Project::load(dir.path()).unwrap();
    assert_eq!(gates::g8(&p).items.len(), 1);
    let list = tests("STORY-002", vec!["AC1".into(), last]);
    assert!(artifacts::check_tests(&p, "STORY-002", &list).is_empty());
    apply(
        dir.path(),
        artifacts::apply_tests(&p, &serde_json::from_value(list).unwrap()),
    );
    assert!(gates::g8(&Project::load(dir.path()).unwrap()).passed);
}

#[test]
fn g10_checks_lines_context_and_symlink_escape() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let p = Project::load(dir.path()).unwrap();
    apply(
        dir.path(),
        artifacts::apply_tests(
            &p,
            &serde_json::from_value(tests("STORY-001", vec!["AC1".into()])).unwrap(),
        ),
    );
    let p = Project::load(dir.path()).unwrap();
    assert!(
        artifacts::check_tasks(&p, "STORY-001", &card(301))
            .iter()
            .any(|e| e.code == "g10.split" && e.message.contains("split this task"))
    );
    write(dir.path(), "large.txt", &"context ".repeat(20_000));
    let mut large = card(100);
    large["tasks"][0]["context_files"] = json!(["large.txt"]);
    assert!(
        artifacts::check_tasks(&p, "STORY-001", &large)
            .iter()
            .any(|e| e.message.contains("context needs"))
    );
    assert!(gates::safe_path(&p, "../escape").is_none());
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("outside")).unwrap();
        assert!(gates::safe_path(&p, "outside/new.rs").is_none());
    }
}

#[tokio::test]
async fn reorder_preserves_priority_and_unknown_fields_and_cannot_change_column() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let mut set = stories();
    let mut second = set["stories"][0].clone();
    second["key"] = json!("tmp:3");
    second["priority"] = json!(3);
    set["stories"].as_array_mut().unwrap().push(second);
    apply(
        dir.path(),
        artifacts::apply_stories(&p, &serde_json::from_value(set).unwrap(), "now").0,
    );
    let mut p = Project::load(dir.path()).unwrap();
    p.backlog
        .extra
        .insert("future".into(), toml::Value::String("kept".into()));
    let reordered = planning::reordered(&p, "STORY-002", Some("STORY-001")).unwrap();
    assert_eq!(reordered.stories[1].priority, 3);
    assert_eq!(reordered.stories[1].rank, 0);
    assert!(reordered.extra.contains_key("future"));
    let mut changes = qboot_core::interview::Changes::default();
    artifacts::save_backlog(&mut changes, &p.backlog);
    apply(dir.path(), changes);
    let mut state = qboot_core::state::StateFile::default();
    state.get_mut(qboot_core::Layer::Backlog).state = qboot_core::LayerState::Drafting;
    write(dir.path(), ".qboot/state.toml", &state.write());
    let engine = qboot_core::engine::Engine::open(dir.path(), false).unwrap();
    engine
        .run(qboot_core::engine::Command::ReorderStory {
            story: "STORY-002".into(),
            before: Some("STORY-001".into()),
        })
        .await
        .unwrap();
    let stored = Project::load(dir.path()).unwrap();
    assert_eq!(stored.backlog.stories[1].rank, 0);
    assert_eq!(stored.backlog.stories[1].priority, 3);
    assert!(stored.backlog.extra.contains_key("future"));
    assert!(
        !fs::read_to_string(dir.path().join(planning::STORE))
            .unwrap()
            .contains("status =")
    );
    p.backlog.stories[0].refine_started = true;
    assert!(planning::reordered(&p, "STORY-002", Some("STORY-001")).is_err());
}

#[test]
fn story_questions_and_requirements_have_explicit_scope_and_global_ids() {
    use qboot_core::interview::{
        self, AnswerAnalysis, BatchQuestion, NewRequirement, QuestionBatch,
    };
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let p = Project::load(dir.path()).unwrap();
    let scope = planning::story_scope("STORY-001");
    apply(dir.path(), interview::start(&p, &scope));
    let batch = QuestionBatch {
        questions: vec![BatchQuestion {
            key: "tmp:1".into(),
            category: "permissions".into(),
            question: "Who may invite?".into(),
            why: "Controls access".into(),
            recommendation_reason: "The coordinator already owns invitations.".into(),
            proposed_default: "Coordinator".into(),
            options: vec![],
            blocks: vec![],
            priority: 1,
        }],
        contradictions: vec![],
        coverage_view: vec![],
    };
    apply(
        dir.path(),
        interview::apply_batch(&p, &scope, &batch, "now").0,
    );
    let p = Project::load(dir.path()).unwrap();
    assert_eq!(p.questions.items[0].layer, "story");
    assert_eq!(p.questions.items[0].story, "STORY-001");
    assert!(p.story_coverage.contains_key("STORY-001"));
    assert_eq!(interview::view(&p, "story:STORY-002").questions.len(), 0);
    let analysis: AnswerAnalysis = serde_json::from_value(json!({})).unwrap();
    let analysis = AnswerAnalysis {
        new_requirements: vec![NewRequirement {
            key: "tmp:1".into(),
            text: "Only coordinators invite".into(),
            sources: vec![p.questions.items[0].id.clone()],
        }],
        ..analysis
    };
    apply(
        dir.path(),
        interview::apply_analysis(&p, &scope, &analysis, "now").0,
    );
    let p = Project::load(dir.path()).unwrap();
    let r = p.requirements.items.last().unwrap();
    assert_eq!(r.id, "R-STY-001");
    assert_eq!(r.story, "STORY-001");
    assert!(!planning::in_scope(&r.layer, &r.story, "story:STORY-002"));
    let mut foreign = analysis.clone();
    foreign.superseded = vec![
        interview::Superseded {
            old: "R-VIS-001".into(),
            by: "tmp:1".into(),
            reason: "Wrong upstream mutation".into(),
        },
        interview::Superseded {
            old: "R-STY-001".into(),
            by: "tmp:1".into(),
            reason: "Wrong other-story mutation".into(),
        },
    ];
    let (changes, summary) = interview::apply_analysis(&p, "story:STORY-002", &foreign, "now");
    assert!(summary.superseded.is_empty());
    apply(dir.path(), changes);
    let p = Project::load(dir.path()).unwrap();
    for id in ["R-VIS-001", "R-STY-001"] {
        assert_eq!(
            p.requirements
                .items
                .iter()
                .find(|r| r.id == id)
                .unwrap()
                .status,
            "active"
        );
    }
}

#[tokio::test]
async fn oversized_task_is_sent_back_to_carder_once_then_escalates() {
    use qboot_core::{
        Layer, LayerState,
        engine::{Command, Engine, Outcome},
        state::StateFile,
    };
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let mut p = Project::load(dir.path()).unwrap();
    apply(
        dir.path(),
        artifacts::apply_tests(
            &p,
            &serde_json::from_value(tests("STORY-001", vec!["AC1".into()])).unwrap(),
        ),
    );
    p.backlog.stories[0].refine_started = true;
    p.backlog.stories[0].interview_closed = true;
    let mut changes = qboot_core::interview::Changes::default();
    artifacts::save_backlog(&mut changes, &p.backlog);
    apply(dir.path(), changes);
    let mut state = StateFile::default();
    state.get_mut(Layer::Backlog).state = LayerState::Drafting;
    write(dir.path(), ".qboot/state.toml", &state.write());
    let bad = card(301).to_string();
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new("task-carder", &bad),
        ScriptedCall::new("task-carder", &bad),
    ]))
    .await
    .unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    let client = Client::new(
        cfg,
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin().unwrap()),
    )
    .unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(client)));
    let outcome = engine
        .run(Command::Refine {
            story: "STORY-001".into(),
            step: planning::RefineStep::Tasks,
        })
        .await
        .unwrap();
    let Outcome::Escalated { run_id, .. } = outcome else {
        panic!("expected escalation, got {outcome:?}")
    };
    let ledger = qboot_core::review::load_ledger(dir.path(), &run_id).unwrap();
    assert_eq!(ledger.attempts.len(), 2);
    assert!(ledger.attempts.iter().all(|a| a.role == "task-carder"));
    assert!(
        ledger.attempts[1]
            .digest
            .iter()
            .any(|d| d.contains("split this task"))
    );
    assert!(
        StoryDoc::read(&Project::load(dir.path()).unwrap(), "STORY-001")
            .unwrap()
            .tasks
            .is_empty()
    );
}

#[tokio::test]
async fn reviewed_split_and_refinement_approve_backlog_and_freeze_story_edits() {
    use qboot_core::{
        Layer, LayerState,
        engine::{Command, Engine, Outcome},
        state::StateFile,
    };
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let mut state = StateFile::default();
    for layer in [Layer::Vision, Layer::Architecture, Layer::Contracts] {
        let files = qboot_core::hash::layer_artifacts(dir.path(), layer);
        let (hash, hashes) = qboot_core::hash::approval_hash(dir.path(), &files).unwrap();
        let r = state.get_mut(layer);
        r.state = LayerState::Approved;
        r.approved_hash = Some(hash);
        r.artifacts = files;
        r.artifact_hashes = hashes;
    }
    state.get_mut(Layer::Backlog).state = LayerState::Interviewing;
    write(dir.path(), ".qboot/state.toml", &state.write());
    let graph = json!({"diagrams":[{"name":"epics","kind":"graph","title":"Pilot onboarding","graph":{"direction":"LR","nodes":[{"id":"onboarding","kind":"system","label":"Pilot onboarding","tags":["R-VIS-001"]}],"edges":[]}}],"new_questions":[],"not_drawn":[]});
    let reviewed =
        |lens: &str| ScriptedCall::new("reviewer", &json!({"lens":lens,"findings":[]}).to_string());
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new("story-splitter", &stories().to_string()),
        reviewed("testability"),
        reviewed("scope"),
        ScriptedCall::new("playback", &graph.to_string()),
        reviewed("faithfulness"),
        ScriptedCall::new(
            "test-lister",
            &tests("STORY-001", vec!["AC1".into()]).to_string(),
        ),
        reviewed("edge_cases"),
        ScriptedCall::new("task-carder", &card(120).to_string()),
        reviewed("completeness"),
    ]))
    .await
    .unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            cfg,
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    assert!(
        engine.run(Command::Split).await.is_err(),
        "Split must not bypass G3 close"
    );
    let split = engine
        .run(Command::CloseInterview {
            layer: Layer::Backlog,
            reason: Some("The owner has resolved the backlog scope.".into()),
        })
        .await
        .unwrap();
    assert!(matches!(split, Outcome::Drafted { .. }), "{split:?}");
    assert!(
        engine
            .snapshot()
            .backlog
            .as_ref()
            .and_then(|b| b.review.as_ref())
            .is_some(),
        "the board must expose the story-set review"
    );
    assert_eq!(
        engine.snapshot().layer(Layer::Backlog).unwrap().state,
        LayerState::Playback
    );
    let drawn = engine
        .run(Command::Playback {
            layer: Layer::Backlog,
        })
        .await
        .unwrap();
    assert!(matches!(drawn, Outcome::Drawn { .. }), "{drawn:?}");
    let playback_request = server
        .requests()
        .into_iter()
        .find(|r| r.role == "playback")
        .unwrap();
    assert!(
        playback_request
            .messages()
            .iter()
            .any(|(role, text)| role == "user"
                && text.contains("[[story]]")
                && text.contains("STORY-001")),
        "backlog playback must see the accepted story metadata"
    );
    engine
        .run(Command::Draft {
            layer: Layer::Backlog,
        })
        .await
        .unwrap();
    assert_eq!(
        engine.snapshot().layer(Layer::Backlog).unwrap().state,
        LayerState::Drafting
    );
    engine
        .run(Command::Refine {
            story: "STORY-001".into(),
            step: planning::RefineStep::Interview,
        })
        .await
        .unwrap();
    engine
        .run(Command::CloseStoryInterview {
            story: "STORY-001".into(),
            reason: Some("No unresolved story choices.".into()),
        })
        .await
        .unwrap();
    let tests = engine
        .run(Command::Refine {
            story: "STORY-001".into(),
            step: planning::RefineStep::Tests,
        })
        .await
        .unwrap();
    assert!(matches!(tests, Outcome::Drafted { .. }), "{tests:?}");
    assert_eq!(
        engine.snapshot().layer(Layer::Backlog).unwrap().state,
        LayerState::Review
    );
    let cards = engine
        .run(Command::Refine {
            story: "STORY-001".into(),
            step: planning::RefineStep::Tasks,
        })
        .await
        .unwrap();
    assert!(matches!(cards, Outcome::Drafted { .. }), "{cards:?}");
    let request = server
        .requests()
        .into_iter()
        .find(|r| r.role == "task-carder")
        .unwrap();
    assert!(
        request.messages().iter().any(|(role, text)| role == "user"
            && text.contains("Existing project files")
            && text.contains("backlog/backlog.toml")),
        "the carder needs the actual file inventory, not guessed paths"
    );
    let approval = engine
        .run(Command::Approve {
            layer: Layer::Backlog,
        })
        .await
        .unwrap();
    let Outcome::ApprovalCheck {
        approved, reports, ..
    } = approval
    else {
        panic!("approval outcome")
    };
    assert!(approved, "{reports:?}");
    let path = planning::story_path("STORY-001");
    let text = fs::read_to_string(dir.path().join(&path)).unwrap();
    write(
        dir.path(),
        &path,
        &text.replace("a coordinator", "an authorised coordinator"),
    );
    engine.run(Command::Reload).await.unwrap();
    assert_eq!(
        engine.snapshot().layer(Layer::Backlog).unwrap().state,
        LayerState::Review
    );
    assert!(!engine.snapshot().sprint0_ready);
    assert!(p.backlog.stories.is_empty());
}

#[tokio::test]
async fn story_wireframes_are_reviewed_scoped_and_versioned() {
    use qboot_core::{
        Layer, LayerState,
        engine::{Command, Engine, Outcome},
        state::StateFile,
    };
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    let mut set = stories();
    set["stories"][0]["screens"] = json!(["invite"]);
    apply(
        dir.path(),
        artifacts::apply_stories(&p, &serde_json::from_value(set).unwrap(), "now").0,
    );
    let mut p = Project::load(dir.path()).unwrap();
    p.backlog.stories[0].interview_closed = true;
    let mut changes = qboot_core::interview::Changes::default();
    artifacts::save_backlog(&mut changes, &p.backlog);
    apply(dir.path(), changes);
    let mut state = StateFile::default();
    state.get_mut(Layer::Backlog).state = LayerState::Drafting;
    write(dir.path(), ".qboot/state.toml", &state.write());
    let frame = json!({"diagrams":[{"name":"story-001-invite","kind":"wireframe","title":"Invite pilot","wireframe":{"screen":"Invite pilot","lines":["Invite pilot","Email [____________]","[ Send invitation ]"],"annotations":[{"id":"send","line":2,"label":"queues a sign-in link","tags":["AC1"]}]}}],"new_questions":[],"not_drawn":[]});
    let mut wrong_action = frame.clone();
    wrong_action["diagrams"][0]["wireframe"]["lines"][2] = json!("[ Delete invitation ]");
    let finding = json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"The action deletes an invitation instead of sending the required sign-in link.","evidence":{"kind":"contradiction","excerpt":"[ Delete invitation ]","against":"AC1"},"fix":"Show Send invitation so the action creates the required invitation."}]}).to_string();
    let review = json!({"lens":"faithfulness","findings":[]}).to_string();
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new("wireframer", &wrong_action.to_string()),
        ScriptedCall::new("reviewer", &finding),
        ScriptedCall::new("repairer", &frame.to_string()),
        ScriptedCall::new("reviewer", &review),
        ScriptedCall::new("wireframer", &frame.to_string()),
        ScriptedCall::new("reviewer", &review),
    ]))
    .await
    .unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            cfg,
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    for version in 1..=2 {
        let outcome = engine
            .run(Command::Refine {
                story: "STORY-001".into(),
                step: planning::RefineStep::Wireframes,
            })
            .await
            .unwrap();
        assert!(matches!(outcome, Outcome::Drafted { .. }), "{outcome:?}");
        let story = engine.story("STORY-001").unwrap();
        assert_eq!(story.wireframes.len(), 1);
        assert_eq!(story.wireframes[0].version, version);
        assert!(!story.wireframes[0].text.contains("(not found)"));
        let exported = fs::read_to_string(
            dir.path()
                .join("docs/diagrams/story/STORY-001/story-001-invite.txt"),
        )
        .unwrap();
        assert!(!exported.contains("(not found)"));
    }
    assert!(
        dir.path()
            .join(".qboot/diagrams/story/STORY-001/story-001-invite.v1.json")
            .is_file()
    );
    assert!(
        engine
            .snapshot()
            .reviews
            .iter()
            .any(|r| r.artifact == planning::wireframe_dir("STORY-001"))
    );
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.role == "repairer")
            .count(),
        1,
        "a raw AC1 finding must block and repair within its story scope"
    );
}

#[test]
fn story_role_context_resolves_referenced_requirements_without_unrelated_content() {
    use qboot_core::{
        context::{self, Params},
        prompts::Prompt,
    };
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let mut p = Project::load(dir.path()).unwrap();
    for requirement in [
        json!({"id":"R-VIS-002","layer":"vision","text":"Unrelated upstream rule"}),
        json!({"id":"R-STY-001","layer":"story","story":"STORY-001","text":"Explain queue-full failures to the coordinator"}),
        json!({"id":"R-STY-002","layer":"story","story":"STORY-002","text":"Unrelated story export rule"}),
    ] {
        p.requirements
            .items
            .push(serde_json::from_value(requirement).unwrap());
    }
    let prompt = Prompt::load(&p.root, "test-lister").unwrap();
    let params = Params {
        values: vec![("story_id", "STORY-001".into())],
    };
    let inputs = context::inputs(&p, &prompt, &params).unwrap();
    assert!(inputs.contains("R-VIS-001 — Invite users"));
    assert!(inputs.contains("Explain queue-full failures to the coordinator"));
    assert!(!inputs.contains("Unrelated upstream rule"));
    assert!(!inputs.contains("Unrelated story export rule"));
}

#[tokio::test]
async fn story_set_review_decisions_become_tracked_questions() {
    use qboot_core::{
        Layer, LayerState,
        engine::{Command, Engine, Outcome},
        state::StateFile,
    };
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    project(dir.path());
    let mut state = StateFile::default();
    state.get_mut(Layer::Backlog).state = LayerState::Interviewing;
    write(dir.path(), ".qboot/state.toml", &state.write());
    let finding = json!({"lens":"scope","findings":[{"severity":"blocking","claim":"The landing-page outcome needs an owner decision.","evidence":{"kind":"excerpt","doc":"backlog/stories/STORY-001.md","excerpt":"the pilot can sign in"},"question_for_user":{"question":"Should the pilot land on the checklist after sign-in?","why":"This decides the first screen after sign-in. I recommend the checklist because it shows the pilot their next step.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.","proposed_default":"Open the checklist","options":["Open the checklist","Open a welcome page"]}}]});
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new("story-splitter", &stories().to_string()),
        ScriptedCall::new(
            "reviewer",
            &json!({"lens":"testability","findings":[]}).to_string(),
        ),
        ScriptedCall::new("reviewer", &finding.to_string()),
    ]))
    .await
    .unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            cfg,
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    let result = engine
        .run(Command::CloseInterview {
            layer: Layer::Backlog,
            reason: Some("Owner approved the scope.".into()),
        })
        .await
        .unwrap();
    assert!(matches!(result, Outcome::Drafted { .. }), "{result:?}");
    let p = Project::load(dir.path()).unwrap();
    assert!(p.questions.items.iter().any(|q| q.layer == "backlog"
        && q.origin == "review"
        && q.status == "open"
        && q.text.contains("land on the checklist")));
    assert!(!qboot_core::gates::g4(&p, Layer::Backlog).passed);
}

#[tokio::test]
async fn test_list_review_question_blocks_ready_and_automatic_backlog_review() {
    use qboot_core::{
        Layer, LayerState,
        engine::{Command, Engine, Outcome},
        state::StateFile,
    };
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path());
    split(&p);
    let mut p = Project::load(dir.path()).unwrap();
    p.backlog.stories[0].interview_closed = true;
    let mut changes = qboot_core::interview::Changes::default();
    artifacts::save_backlog(&mut changes, &p.backlog);
    apply(dir.path(), changes);
    let mut state = StateFile::default();
    state.get_mut(Layer::Backlog).state = LayerState::Drafting;
    write(dir.path(), ".qboot/state.toml", &state.write());
    let finding = json!({"lens":"edge_cases","findings":[{"severity":"blocking","claim":"The queue-full outcome needs an owner decision.","evidence":{"kind":"excerpt","doc":"backlog/stories/STORY-001.md","excerpt":"invite_sends_link"},"question_for_user":{"question":"Should a full mail queue reject the invitation?","why":"This decides the full-queue outcome. I recommend refusing the invitation because otherwise its email cannot be queued reliably.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.","proposed_default":"Refuse the invitation","options":["Refuse the invitation","Create the invitation and report that no email was queued"]}}]});
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new(
            "test-lister",
            &tests("STORY-001", vec!["AC1".into()]).to_string(),
        ),
        ScriptedCall::new("reviewer", &finding.to_string()),
    ]))
    .await
    .unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            cfg,
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    let result = engine
        .run(Command::Refine {
            story: "STORY-001".into(),
            step: planning::RefineStep::Tests,
        })
        .await
        .unwrap();
    assert!(matches!(result, Outcome::Drafted { .. }), "{result:?}");
    let view = engine.story("STORY-001").unwrap();
    assert_eq!(view.summary.open_questions, 1);
    assert_eq!(view.summary.status, StoryStatus::Refining);
    assert_eq!(
        engine.snapshot().layer(Layer::Backlog).unwrap().state,
        LayerState::Drafting
    );
    let p = Project::load(dir.path()).unwrap();
    assert!(p.questions.items.iter().any(|q| q.layer == "story"
        && q.story == "STORY-001"
        && q.origin == "review"
        && q.status == "open"));
}

#[test]
fn task_cover_schema_matches_test_list_lifecycle_refs() {
    let actual = "transition:auth-token-lifecycle/active_to_expired".to_string();
    let maximum = format!("transition:{}/{}", "a".repeat(48), "a".repeat(32));
    assert_eq!(actual.len(), 49);
    assert_eq!(maximum.len(), 92);
    for reference in [&actual, &maximum] {
        let list = tests("STORY-001", vec![reference.clone()]);
        assert!(artifacts::schema("test_list", &list).is_empty());
        let mut cards = card(120);
        cards["tasks"][0]["tests"][0]["covers"] = json!([reference]);
        assert!(
            artifacts::schema("task_cards", &cards).is_empty(),
            "{reference}"
        );
    }
    for reference in [format!("{maximum}a"), "not_a_cover_reference".into()] {
        let list = tests("STORY-001", vec![reference.clone()]);
        assert!(!artifacts::schema("test_list", &list).is_empty());
        let mut cards = card(120);
        cards["tasks"][0]["tests"][0]["covers"] = json!([reference]);
        assert!(!artifacts::schema("task_cards", &cards).is_empty());
    }
}
