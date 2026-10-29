//! The interview loop and the review engine on the mock model (spec/12 M5).

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use qboot_core::conduct::EscalationAction;
use qboot_core::engine::{Command, Engine, Outcome};
use qboot_core::error::CoreError;
use qboot_core::init::{InitOptions, init};
use qboot_core::intake::{self, IntakeAnswers, IntakeDefaults};
use qboot_core::interview::{self, AnswerKind};
use qboot_core::review::{self, ReviewStatus, StopReason};
use qboot_core::{Layer, LayerState};
use qboot_model::{Capabilities, Client, ModelConfig, RetryPolicy, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Recorded, Scenario, ScriptedCall};
use serde_json::{Value, json};

const VISION: &str = "vision";

fn answers() -> IntakeAnswers {
    IntakeAnswers {
        purpose: Some("Track which pilot users finished onboarding.".into()),
        users: vec!["Coordinator: invites pilot users".into()],
        project_type: Some("cli".into()),
        ..IntakeAnswers::default()
    }
}

/// A fresh project from init (no `git init`). The M5–M7 tests check the
/// deterministic part of the loop, so analyses and diagrams get no critique;
/// `critique.rs` covers the reviewer calls.
fn project(dir: &Path) -> PathBuf {
    let root = dir.join("pilot");
    let intake = intake::resolve(&answers(), &IntakeDefaults::for_folder("pilot")).expect("intake");
    init(&root, &intake, &InitOptions::default()).expect("init");
    let config = root.join("qboot.toml");
    let mut text = fs::read_to_string(&config).expect("config");
    text.push_str("\n[review.lenses]\nanalysis = []\ndiagrams = []\n");
    fs::write(&config, text).expect("write config");
    root
}

fn client(server: &MockServer, context_tokens: u32) -> Client {
    let cfg = ModelConfig {
        base_url: server.base_url(),
        context_tokens,
        ..ModelConfig::default()
    };
    let policy = RetryPolicy {
        transport_backoff: vec![Duration::from_millis(10)],
        rate_limit_backoff: Duration::from_millis(10),
        connect_timeout: Duration::from_millis(500),
        idle_timeout: Duration::from_secs(5),
    };
    Client::with_policy(
        cfg,
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin().expect("schemas")),
        policy,
    )
    .expect("client")
}

struct Setup {
    _dir: tempfile::TempDir,
    root: PathBuf,
    engine: Engine,
    server: MockServer,
}

async fn setup(calls: Vec<ScriptedCall>) -> Setup {
    setup_with(calls, 32_768).await
}

async fn setup_with(calls: Vec<ScriptedCall>, context_tokens: u32) -> Setup {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = project(dir.path());
    let server = MockServer::start(Scenario::new(calls)).await.expect("mock");
    let engine = Engine::open(&root, false).expect("open");
    engine.set_model(Some(Arc::new(
        client(&server, context_tokens).with_log_dir(root.join(".qboot/log/calls")),
    )));
    engine
        .run(Command::StartLayer {
            layer: Layer::Vision,
        })
        .await
        .expect("start");
    Setup {
        _dir: dir,
        root,
        engine,
        server,
    }
}

// ── model outputs ────────────────────────────────────────────────────────

fn q(key: u32, category: &str, text: &str) -> Value {
    json!({
        "key": format!("tmp:{key}"),
        "category": category,
        "question": text,
        "why": format!("It decides how we handle {category}."),
        "proposed_default": format!("The usual choice for {category}."),
        "options": [],
        "blocks": [],
        "priority": 1
    })
}

fn batch(questions: Vec<Value>) -> String {
    json!({"questions": questions, "contradictions": [], "coverage_view": []}).to_string()
}

fn interviewer(questions: Vec<Value>) -> ScriptedCall {
    ScriptedCall::new("interviewer", &batch(questions))
}

fn analyst(value: Value) -> ScriptedCall {
    ScriptedCall::new("answer-analyst", &value.to_string())
}

fn repairer(output: &str) -> ScriptedCall {
    ScriptedCall::new("repairer", output)
}

fn round1() -> Vec<Value> {
    vec![
        q(1, "actors", "Who invites the pilot users?"),
        q(2, "goals", "What must a coordinator see at a glance?"),
        q(
            3,
            "non-goals",
            "Should onboarding content be authored here?",
        ),
        q(
            4,
            "success measures",
            "What completion rate counts as success?",
        ),
        q(5, "external systems", "Which system sends the invitations?"),
        q(
            6,
            "constraints",
            "Must it run without a network connection?",
        ),
    ]
}

/// Answers Q-VIS-001..006: free, free, default, skip, free, free.
fn analysis1() -> Value {
    json!({
        "new_requirements": [
            {"key": "tmp:1", "text": "Only coordinators invite pilot users.", "sources": ["Q-VIS-001"]},
            {"key": "tmp:2", "text": "The coordinator sees each user's onboarding state.", "sources": ["Q-VIS-002"]},
            {"key": "tmp:3", "text": "Invitations are sent by email through the company mail relay.", "sources": ["Q-VIS-005"]},
            {"key": "tmp:4", "text": "The tool works offline and syncs when connected.", "sources": ["Q-VIS-006"]}
        ],
        "superseded": [],
        "assumptions": [
            {"source": "Q-VIS-003", "text": "Onboarding content is authored elsewhere.", "kind": "default"},
            {"source": "Q-VIS-004", "text": "No success threshold is set yet.", "kind": "skipped"}
        ],
        "category_updates": [
            {"category": "actors", "status": "confirmed", "evidence": ["tmp:1"]},
            {"category": "goals", "status": "confirmed", "evidence": ["tmp:2"]},
            {"category": "non-goals", "status": "assumed", "evidence": []},
            {"category": "success measures", "status": "assumed", "evidence": []},
            {"category": "external systems", "status": "confirmed", "evidence": ["tmp:3"]},
            {"category": "constraints", "status": "confirmed", "evidence": ["tmp:4"]}
        ],
        "contradictions": []
    })
}

fn round2() -> Vec<Value> {
    vec![q(1, "top risks", "What is the biggest risk to the pilot?")]
}

fn analysis2() -> Value {
    json!({
        "new_requirements": [
            {"key": "tmp:1", "text": "Reminders go out when a user stalls for three days.", "sources": ["Q-VIS-007"]}
        ],
        "superseded": [],
        "assumptions": [],
        "category_updates": [
            {"category": "top risks", "status": "confirmed", "evidence": ["tmp:1"]}
        ],
        "contradictions": []
    })
}

fn round3() -> Vec<Value> {
    vec![q(1, "constraints", "Is there a deadline for the pilot?")]
}

fn analysis3() -> Value {
    json!({
        "new_requirements": [],
        "superseded": [],
        "assumptions": [
            {"source": "Q-VIS-008", "text": "The pilot has no fixed deadline.", "kind": "default"}
        ],
        "category_updates": [],
        "contradictions": []
    })
}

// ── helpers ──────────────────────────────────────────────────────────────

async fn run(e: &Engine, cmd: Command) -> Outcome {
    e.run(cmd).await.expect("command")
}

async fn answer(e: &Engine, qid: &str, text: &str) {
    run(
        e,
        Command::SetAnswer {
            scope: VISION.into(),
            qid: qid.into(),
            answer: text.into(),
        },
    )
    .await;
}

async fn round(e: &Engine) -> Outcome {
    run(
        e,
        Command::RunRound {
            scope: VISION.into(),
        },
    )
    .await
}

async fn ingest(e: &Engine) -> Outcome {
    run(
        e,
        Command::IngestAnswers {
            scope: VISION.into(),
        },
    )
    .await
}

async fn answer_round1(e: &Engine) {
    answer(e, "Q-VIS-001", "The pilot coordinator, nobody else.").await;
    answer(e, "Q-VIS-002", "Who has finished and who is stuck.").await;
    answer(e, "Q-VIS-003", "default").await;
    answer(e, "Q-VIS-004", "skip").await;
    answer(e, "Q-VIS-005", "The company mail relay.").await;
    answer(e, "Q-VIS-006", "Yes, it must work offline.").await;
}

/// RFC 3339 timestamps replaced, so stores compare across runs.
fn stable(text: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let looks = i + 20 <= chars.len()
            && chars[i..i + 4].iter().all(char::is_ascii_digit)
            && chars[i + 4] == '-'
            && chars[i + 10] == 'T'
            && chars[i + 19] == 'Z';
        if looks {
            out.push_str("<time>");
            i += 20;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn requests(s: &Setup, role: &str) -> Vec<Recorded> {
    s.server
        .requests()
        .into_iter()
        .filter(|r| r.role == role)
        .collect()
}

fn ledger_of(s: &Setup, run_id: &str) -> review::Ledger {
    review::load_ledger(&s.root, run_id).expect("ledger")
}

fn record_of(s: &Setup, artifact: &str) -> qboot_core::review::ReviewRecord {
    let project = qboot_core::project::Project::load(&s.root).expect("load");
    project
        .state
        .review
        .get(artifact)
        .cloned()
        .unwrap_or_else(|| panic!("no review record for {artifact}"))
}

// ── acceptance ───────────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn three_rounds_reach_g3_and_stores_match_golden_files() {
    let s = setup(vec![
        interviewer(round1()).slots(&[
            "Intake",
            "Requirements",
            "Categories for this layer",
            "Coverage",
            "Last round",
        ]),
        analyst(analysis1()).slots(&["Categories for this layer", "Answers to analyse"]),
        interviewer(round2()),
        analyst(analysis2()),
        interviewer(round3()),
        analyst(analysis3()),
    ])
    .await;
    let e = &s.engine;

    let Outcome::Round {
        round: n,
        questions,
    } = round(e).await
    else {
        panic!("round 1")
    };
    assert_eq!((n, questions.len()), (1, 6));
    let view = e.snapshot().interview.expect("interview view");
    assert_eq!(view.round, 1);
    assert!(!view.all_answered);
    answer_round1(e).await;
    let view = e.snapshot().interview.expect("interview view");
    assert!(view.all_answered);
    assert_eq!(view.questions[2].answer_kind, AnswerKind::Default);
    let Outcome::Analysed { summary } = ingest(e).await else {
        panic!("analysis 1")
    };
    assert_eq!(summary.requirements.len(), 4);
    assert_eq!(summary.assumptions.len(), 2);
    assert!(!e.snapshot().interview.expect("view").stop_rule_met);

    round(e).await;
    answer(
        e,
        "Q-VIS-007",
        "Coordinators forget to chase stalled users.",
    )
    .await;
    ingest(e).await;
    let view = e.snapshot().interview.expect("view");
    assert!(!view.stop_rule_met, "round 2 still added a requirement");

    round(e).await;
    answer(e, "Q-VIS-008", "default").await;
    ingest(e).await;
    let view = e.snapshot().interview.expect("view");
    assert!(view.stop_rule_met, "{:?}", view.stop_rule_problems);
    assert_eq!(s.server.failures(), Vec::<String>::new());
    assert_eq!(s.server.remaining(), 0);

    let mut golden = String::new();
    for rel in [
        "docs/requirements.toml",
        "docs/assumptions.toml",
        "docs/questions.toml",
        "docs/interview/vision/coverage.toml",
        "docs/interview/vision/round-03.md",
    ] {
        golden.push_str(&format!("=== {rel}\n{}\n", stable(&read(&s.root, rel))));
    }
    insta::assert_snapshot!("vision_three_rounds", golden);

    // Every model output was reviewed and accepted (spec/15 §7).
    let project = qboot_core::project::Project::load(&s.root).expect("load");
    assert_eq!(project.state.review.len(), 6);
    assert!(
        project
            .state
            .review
            .values()
            .all(|r| r.status == ReviewStatus::Accepted)
    );
    assert_eq!(project.state.get(Layer::Vision).rounds, 3);

    run(
        e,
        Command::CloseInterview {
            layer: Layer::Vision,
            reason: None,
        },
    )
    .await;
    assert_eq!(
        e.snapshot().layer(Layer::Vision).map(|l| l.state),
        Some(LayerState::Playback)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn over_budget_context_is_refused_before_sending() {
    // 4 096 × 0.6 − 3 000 = 0 tokens for the prompt.
    let s = setup_with(vec![interviewer(round1())], 5_000).await;
    let err = s
        .engine
        .run(Command::RunRound {
            scope: VISION.into(),
        })
        .await
        .expect_err("over budget");
    let CoreError::OverBudget {
        tokens,
        budget,
        slots,
    } = &err
    else {
        panic!("{err:?}")
    };
    assert!(tokens > budget);
    assert_eq!(err.code(), "context.over_budget");
    assert!(
        slots.windows(2).all(|w| w[0].tokens >= w[1].tokens),
        "slots are listed largest first: {slots:?}"
    );
    assert!(s.server.requests().is_empty(), "nothing was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicate_question_fails_precheck_and_a_repair_fixes_it() {
    let mut dup = round2();
    dup.push(q(2, "goals", "What must a coordinator see at a glance?"));
    let s = setup(vec![
        interviewer(round1()),
        analyst(analysis1()),
        interviewer(dup),
        repairer(&batch(round2())),
    ])
    .await;
    let e = &s.engine;
    round(e).await;
    answer_round1(e).await;
    ingest(e).await;
    let Outcome::Round { questions, .. } = round(e).await else {
        panic!("round 2")
    };
    assert_eq!(questions, vec!["Q-VIS-007"]);
    let record = record_of(&s, "docs/interview/vision/round-02.md");
    assert_eq!(record.status, ReviewStatus::Accepted);
    let ledger = ledger_of(&s, &record.run_id);
    assert_eq!(ledger.attempts.len(), 2);
    assert!(!ledger.attempts[0].passed);
    assert!(
        ledger.attempts[0].digest[0]
            .starts_with("question_batch.duplicate_question /questions/1/question"),
        "{:?}",
        ledger.attempts[0].digest
    );
    assert_eq!(ledger.attempts[1].role, "repairer");
    assert!(ledger.attempts[1].passed);
    assert_eq!(ledger.attempts[1].summary, "questions: 1 removed");
    assert!(s.root.join(review::report_path(&ledger)).is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_assumption_fails_precheck_and_a_repair_fixes_it() {
    let mut bad = analysis1();
    bad["assumptions"].as_array_mut().expect("array").pop();
    let s = setup(vec![
        interviewer(round1()),
        analyst(bad),
        repairer(&analysis1().to_string()),
    ])
    .await;
    let e = &s.engine;
    round(e).await;
    answer_round1(e).await;
    let Outcome::Analysed { summary } = ingest(e).await else {
        panic!("analysis")
    };
    assert_eq!(summary.assumptions.len(), 2);
    let record = record_of(&s, "docs/interview/vision/round-01.md#analysis");
    let ledger = ledger_of(&s, &record.run_id);
    assert_eq!(ledger.kind, "answer_analysis");
    assert!(ledger.attempts[0].digest[0].starts_with("answer_analysis.missing_assumption"));
    assert!(ledger.attempts[1].passed);
}

#[tokio::test(flavor = "multi_thread")]
async fn repair_requests_carry_digest_and_ledger_and_no_earlier_messages() {
    let mut dup = round2();
    dup.push(q(2, "goals", "What must a coordinator see at a glance?"));
    let mut dup2 = round2();
    dup2.push(q(2, "unicorns", "What about unicorns?"));
    let s = setup(vec![
        interviewer(round1()),
        analyst(analysis1()),
        interviewer(dup),
        repairer(&batch(dup2)),
        repairer(&batch(round2())),
    ])
    .await;
    let e = &s.engine;
    round(e).await;
    answer_round1(e).await;
    ingest(e).await;
    round(e).await;
    let earlier: BTreeSet<String> = s
        .server
        .requests()
        .iter()
        .filter(|r| r.role != "repairer")
        .flat_map(|r| r.messages().into_iter().map(|(_, c)| c))
        .collect();
    let repairs = requests(&s, "repairer");
    assert_eq!(repairs.len(), 2);
    for (i, r) in repairs.iter().enumerate() {
        let messages = r.messages();
        assert_eq!(
            messages
                .iter()
                .map(|(role, _)| role.as_str())
                .collect::<Vec<_>>(),
            vec!["system", "user"],
            "a repair is one fresh exchange"
        );
        for (_, content) in &messages {
            assert!(
                !earlier.contains(content),
                "repair {i} reuses an earlier message"
            );
        }
        let user = &messages[1].1;
        assert!(user.contains("## What failed\n- question_batch."), "{user}");
        assert!(
            user.contains("## Earlier attempts\n1. interviewer (failed)"),
            "{user}"
        );
        assert!(user.contains("## Current artifact\n{"), "{user}");
        assert!(messages[0].1.starts_with("You are a correction engine."));
    }
    // The second repair sees both earlier attempts, one line each.
    let user = &repairs[1].messages()[1].1;
    assert!(
        user.contains("\n2. repairer (failed): questions: 1 changed"),
        "{user}"
    );
    let digest = user
        .split("## What failed\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("digest");
    assert!(digest.contains("unknown_category"), "{digest}");
    assert!(
        !digest.contains("duplicate"),
        "the digest holds the latest failure only"
    );
}

// ── stop rules and escalation ────────────────────────────────────────────

fn with_bad_categories(n: usize, salt: &str) -> String {
    let mut qs = Vec::new();
    for i in 0..n {
        qs.push(q(
            u32::try_from(i + 1).unwrap(),
            &format!("bogus-{i}"),
            &format!("Odd question {i} {salt}?"),
        ));
    }
    qs.push(q(
        9,
        "actors",
        &format!("Who invites the pilot users {salt}?"),
    ));
    batch(qs)
}

async fn escalate(calls: Vec<ScriptedCall>) -> (Setup, review::Ledger) {
    let s = setup(calls).await;
    let Outcome::Escalated { run_id, artifact } = round(&s.engine).await else {
        panic!("expected an escalation")
    };
    assert_eq!(artifact, "docs/interview/vision/round-01.md");
    let ledger = ledger_of(&s, &run_id);
    assert_eq!(ledger.status, ReviewStatus::NeedsHuman);
    let snap = s.engine.snapshot();
    assert_eq!(snap.escalations.len(), 1);
    assert!(
        !s.root.join(&artifact).exists(),
        "nothing is written before Accept"
    );
    assert!(s.root.join(review::pending_path(&run_id)).is_file());
    (s, ledger)
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_rule_attempt_cap() {
    let (_s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(4, "a")),
        repairer(&with_bad_categories(3, "b")),
        repairer(&with_bad_categories(2, "c")),
        repairer(&with_bad_categories(1, "d")),
    ])
    .await;
    assert_eq!(ledger.stop, Some(StopReason::MaxAttempts));
    assert_eq!(ledger.attempts.len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_rule_same_signature() {
    let (_s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(1, "a")),
        repairer(&with_bad_categories(1, "b")),
    ])
    .await;
    assert_eq!(ledger.stop, Some(StopReason::SameSignature));
    assert_eq!(ledger.attempts.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_rule_cycle() {
    let (_s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(2, "a")),
        repairer(&with_bad_categories(1, "b")),
        repairer(&with_bad_categories(2, "a")),
    ])
    .await;
    assert_eq!(ledger.stop, Some(StopReason::Cycle));
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_rule_no_progress() {
    let (_s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(2, "a")),
        repairer(&with_bad_categories(1, "b")),
        repairer(&with_bad_categories(2, "c")),
    ])
    .await;
    assert_eq!(ledger.stop, Some(StopReason::NoProgress));
}

async fn resolve(s: &Setup, run_id: &str, action: EscalationAction) -> Result<Outcome, CoreError> {
    s.engine
        .run(Command::ResolveEscalation {
            run_id: run_id.into(),
            action,
        })
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn escalation_retry_with_a_note_repairs_once_more() {
    let (s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(1, "a")),
        repairer(&with_bad_categories(1, "b")),
        repairer(&batch(round1())),
    ])
    .await;
    let out = resolve(
        &s,
        &ledger.run_id,
        EscalationAction::RetryWithNote {
            note: "Use only the vision categories.".into(),
        },
    )
    .await
    .expect("retry");
    assert!(matches!(out, Outcome::Round { round: 1, .. }), "{out:?}");
    let last = requests(&s, "repairer").pop().expect("repair");
    assert!(
        last.messages()[1]
            .1
            .contains("Note from the user: Use only the vision categories.")
    );
    let ledger = ledger_of(&s, &ledger.run_id);
    assert_eq!(ledger.status, ReviewStatus::Accepted);
    assert_eq!(ledger.attempts.len(), 3);
    assert!(s.root.join("docs/interview/vision/round-01.md").is_file());
    assert!(s.engine.snapshot().escalations.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn escalation_fix_it_myself_resumes_when_the_file_changes() {
    let (s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(1, "a")),
        repairer(&with_bad_categories(1, "b")),
    ])
    .await;
    let out = resolve(&s, &ledger.run_id, EscalationAction::FixMyself)
        .await
        .expect("fix");
    let Outcome::Opened { path } = out else {
        panic!("{out:?}")
    };
    assert!(s.engine.snapshot().escalations[0].fixing);
    let abs = s.engine.root().join(&path);
    fs::write(&abs, batch(round1())).expect("write fix");
    s.engine.on_changes(&BTreeSet::from([abs]));
    // The loop resumes from Precheck on the edited file and accepts it.
    let mut ledger = ledger_of(&s, &ledger.run_id);
    for _ in 0..300 {
        if ledger.status == ReviewStatus::Accepted {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        ledger = ledger_of(&s, &ledger.run_id);
    }
    assert_eq!(ledger.status, ReviewStatus::Accepted);
    assert!(s.root.join("docs/interview/vision/round-01.md").is_file());
    let last = ledger.attempts.last().expect("attempt");
    assert_eq!(
        (last.role.as_str(), last.summary.as_str()),
        ("user", "edited by hand")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn escalation_override_is_refused_and_discard_clears_it() {
    let (s, ledger) = escalate(vec![
        ScriptedCall::new("interviewer", &with_bad_categories(1, "a")),
        repairer(&with_bad_categories(1, "b")),
        interviewer(round1()),
    ])
    .await;
    let err = resolve(
        &s,
        &ledger.run_id,
        EscalationAction::AcceptOverride {
            reason: "fine".into(),
        },
    )
    .await
    .expect_err("deterministic failures cannot be overridden");
    assert!(err.to_string().contains("deterministic"), "{err}");
    // A new round waits for the escalation.
    assert!(
        s.engine
            .run(Command::RunRound {
                scope: VISION.into()
            })
            .await
            .is_err()
    );
    resolve(&s, &ledger.run_id, EscalationAction::Discard)
        .await
        .expect("discard");
    assert!(s.engine.snapshot().escalations.is_empty());
    assert_eq!(
        ledger_of(&s, &ledger.run_id).status,
        ReviewStatus::Discarded
    );
    let Outcome::Round { round: 1, .. } = round(&s.engine).await else {
        panic!("a fresh round after discard")
    };
}

// ── answers ──────────────────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn answers_in_the_app_and_in_the_file_behave_identically() {
    let app = setup(vec![interviewer(round1())]).await;
    let file = setup(vec![interviewer(round1())]).await;
    round(&app.engine).await;
    round(&file.engine).await;
    let rel = "docs/interview/vision/round-01.md";
    let entries = [
        ("Q-VIS-001", "The pilot coordinator, nobody else."),
        ("Q-VIS-003", "default"),
        ("Q-VIS-004", "skip"),
    ];
    for (qid, text) in entries {
        answer(&app.engine, qid, text).await;
    }
    // The same answers typed into the answer blocks by hand.
    let mut text = read(&file.root, rel);
    for (qid, answer) in entries {
        let open = format!("<!-- qboot:answer id={qid} -->\n");
        let at = text.find(&open).expect("answer block") + open.len();
        text.insert_str(at, &format!("{answer}\n"));
    }
    fs::write(file.root.join(rel), &text).expect("edit");
    file.engine
        .on_changes(&BTreeSet::from([file.root.join(rel)]));
    assert_eq!(
        stable(&read(&app.root, rel)),
        stable(&read(&file.root, rel))
    );
    let a = app.engine.snapshot().interview.expect("view");
    let b = file.engine.snapshot().interview.expect("view");
    assert_eq!(a.questions, b.questions);
    assert_eq!(a.questions[2].answer_kind, AnswerKind::Default);
    assert_eq!(a.questions[3].answer_kind, AnswerKind::Skip);
    assert_eq!(a.questions[1].answer_kind, AnswerKind::Unanswered);
    assert_eq!(
        interview::answers(
            &qboot_core::project::Project::load(&app.root).expect("p"),
            VISION
        )
        .len(),
        6
    );
}

// ── contradictions (spec/03 §3b) ─────────────────────────────────────────

const CONFLICT: &str = "The intake says the app talks to no external systems, but invitations use the mail relay: which is right?";

fn with_contradiction(mut a: Value, between: &[&str]) -> Value {
    a["contradictions"] = json!([{
        "between": between,
        "explanation": "The intake and the answers disagree about external systems.",
        "question": CONFLICT
    }]);
    a
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skipped_contradiction_is_not_raised_again() {
    let mut second = analysis2();
    second["assumptions"] = json!([
        {"source": "Q-VIS-007", "text": "Whether the mail relay counts as external is left open.", "kind": "skipped"}
    ]);
    second["new_requirements"][0]["sources"] = json!(["Q-VIS-008"]);
    let s = setup(vec![
        interviewer(round1()),
        analyst(with_contradiction(
            analysis1(),
            &["A-INTAKE-I9", "R-VIS-003"],
        )),
        interviewer(round2()),
        // The analyst raises the same conflict again with other requirement IDs.
        analyst(with_contradiction(
            second.clone(),
            &["A-INTAKE-I9", "R-VIS-003", "R-VIS-004"],
        )),
        repairer(&second.to_string()),
    ])
    .await;
    let e = &s.engine;
    round(e).await;
    answer_round1(e).await;
    let Outcome::Analysed { summary } = ingest(e).await else {
        panic!("analysis 1")
    };
    assert_eq!(summary.contradictions.len(), 1);
    let conflict = &summary.contradictions[0];
    assert_eq!(
        (conflict.id.as_str(), conflict.text.as_str()),
        ("Q-VIS-007", CONFLICT)
    );
    // The contradiction keeps the IDs it named.
    assert!(
        read(&s.root, "docs/questions.toml").contains("between = [\"A-INTAKE-I9\", \"R-VIS-003\"]")
    );

    round(e).await;
    answer(e, "Q-VIS-007", "skip").await;
    answer(
        e,
        "Q-VIS-008",
        "Coordinators forget to chase stalled users.",
    )
    .await;
    let Outcome::Analysed { summary } = ingest(e).await else {
        panic!("analysis 2")
    };
    assert!(summary.contradictions.is_empty(), "{summary:?}");
    let record = record_of(&s, "docs/interview/vision/round-02.md#analysis");
    let ledger = ledger_of(&s, &record.run_id);
    assert!(
        ledger.attempts[0].digest[0].starts_with("answer_analysis.contradiction_repeated"),
        "{:?}",
        ledger.attempts[0].digest
    );
    assert!(ledger.attempts[1].passed);
    let project = qboot_core::project::Project::load(&s.root).expect("load");
    let open_mandatory: Vec<_> = project
        .questions
        .items
        .iter()
        .filter(|q| q.mandatory && q.status == "open")
        .map(|q| q.id.clone())
        .collect();
    assert_eq!(open_mandatory, Vec::<String>::new());
    assert_eq!(s.server.remaining(), 0);
}

// ── playback (spec/12 M7) ────────────────────────────────────────────────

/// The vision context diagram: every round-1 requirement cited, one `?tmp:1`.
fn context_set(mailer_label: &str, extra_node: bool) -> Value {
    let mut nodes = vec![
        json!({"id": "coordinator", "label": "Coordinator", "kind": "actor", "tags": ["R-VIS-001"]}),
        json!({"id": "pilot", "label": "pilot-app", "kind": "system", "tags": ["R-VIS-002", "R-VIS-004"]}),
        json!({"id": "relay", "label": "Mail relay", "kind": "external", "tags": ["R-VIS-003", "?tmp:1"]}),
    ];
    if extra_node {
        nodes.push(
            json!({"id": "user", "label": "Pilot user", "kind": "actor", "tags": ["R-VIS-002"]}),
        );
    }
    json!({
        "diagrams": [{
            "name": "context",
            "kind": "graph",
            "title": "pilot-app in context",
            "graph": {
                "direction": "LR",
                "nodes": nodes,
                "edges": [
                    {"id": "invite", "from": "coordinator", "to": "pilot", "label": "invites", "tags": ["R-VIS-001"]},
                    {"id": "mail", "from": "pilot", "to": "relay", "label": mailer_label, "style": "async", "tags": ["R-VIS-003"]}
                ]
            }
        }],
        "new_questions": [{
            "key": "tmp:1",
            "category": "external systems",
            "question": "Does the mail relay need credentials?",
            "why": "Decides what the deployment must configure.",
            "proposed_default": "No; the relay accepts intranet mail."
        }],
        "not_drawn": []
    })
}

fn playback(v: Value) -> ScriptedCall {
    ScriptedCall::new("playback", &v.to_string())
}

/// Round 1 answered and analysed, then the interview closed with a reason.
async fn closed_after_round1(more: Vec<ScriptedCall>) -> Setup {
    let mut calls = vec![interviewer(round1()), analyst(analysis1())];
    calls.extend(more);
    let s = setup(calls).await;
    round(&s.engine).await;
    answer_round1(&s.engine).await;
    ingest(&s.engine).await;
    run(
        &s.engine,
        Command::CloseInterview {
            layer: Layer::Vision,
            reason: Some("Top risks are decided in architecture.".into()),
        },
    )
    .await;
    assert_eq!(
        s.engine.snapshot().layer(Layer::Vision).map(|l| l.state),
        Some(LayerState::Playback)
    );
    s
}

#[tokio::test(flavor = "multi_thread")]
async fn playback_marks_redraws_and_diffs_exactly_the_changed_elements() {
    // The redraw keeps the ids, renames one edge label and adds one node; the
    // relay keeps its (now real) open question, so it is unchanged.
    let mut second = context_set("sends mail through", true);
    second["diagrams"][0]["graph"]["nodes"][2]["tags"] = json!(["R-VIS-003", "?Q-VIS-007"]);
    second["new_questions"] = json!([]);
    let s = closed_after_round1(vec![
        playback(context_set("notifies via", false)),
        playback(second),
    ])
    .await;
    let e = &s.engine;

    let Outcome::Drawn {
        diagrams,
        questions,
    } = run(
        e,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await
    else {
        panic!("drawn")
    };
    assert_eq!(
        (diagrams, questions.clone()),
        (vec!["context".to_string()], vec!["Q-VIS-007".to_string()])
    );
    // ?tmp:1 is a real question in the IR, questions.toml and the legend.
    let ir = read(&s.root, "docs/diagrams/vision/context.json");
    assert!(
        ir.contains("\"?Q-VIS-007\"") && !ir.contains("?tmp:1"),
        "{ir}"
    );
    assert!(ir.contains("\"version\": 1"));
    let q = read(&s.root, "docs/questions.toml");
    assert!(q.contains("id = \"Q-VIS-007\"") && q.contains("origin = \"playback\""));
    let txt = read(&s.root, "docs/diagrams/vision/context.txt");
    assert!(
        txt.contains("?Q-VIS-007 Does the mail relay need credentials?  ◀ open"),
        "{txt}"
    );
    let snap = e.snapshot();
    let pb = snap.playback.as_ref().expect("playback view");
    assert_eq!(pb.diagrams[0].open_questions, vec!["?Q-VIS-007"]);
    let gate = |id: &str| pb.gates.iter().find(|g| g.gate == id).expect("gate").passed;
    assert!(!gate("G4"), "the open question blocks G4");
    assert!(gate("G7") && gate("G13a"));

    run(
        e,
        Command::MarkDiagram {
            layer: Layer::Vision,
            diagram: "context".into(),
            element: "edge:mail".into(),
            note: "The app sends mail through the relay; it is not notified.".into(),
        },
    )
    .await;
    assert!(
        e.run(Command::MarkDiagram {
            layer: Layer::Vision,
            diagram: "context".into(),
            element: "node:nobody".into(),
            note: "x".into(),
        })
        .await
        .is_err(),
        "only elements of the diagram can be marked"
    );
    let snap = e.snapshot();
    assert_eq!(
        snap.playback.as_ref().expect("pb").diagrams[0].open_notes,
        1
    );

    run(
        e,
        Command::Redraw {
            layer: Layer::Vision,
        },
    )
    .await;
    let redraw = requests(&s, "playback").pop().expect("redraw request");
    let user = &redraw.messages()[1].1;
    assert!(
        user.contains("## Previous diagrams (reuse element ids)\n[{"),
        "{user}"
    );
    assert!(
        user.contains("- context edge:mail: The app sends mail through the relay"),
        "{user}"
    );

    let view = e.diagram(Layer::Vision, "context").expect("view");
    assert_eq!((view.version, view.previous_version), (2, Some(1)));
    let changed: Vec<(String, qboot_diagram::diff::Change)> = view
        .changes
        .iter()
        .map(|c| (c.element.clone(), c.change))
        .collect();
    assert_eq!(
        changed,
        vec![
            ("node:user".to_string(), qboot_diagram::diff::Change::Added),
            (
                "edge:mail".to_string(),
                qboot_diagram::diff::Change::Changed
            ),
        ],
        "{:?}",
        view.changes
    );
    assert!(view.diff_scene.is_some());
    assert_eq!(
        view.notes[0].resolved_in_version, 2,
        "the note is addressed by v2"
    );
    assert!(
        s.root
            .join(".qboot/diagrams/vision/context.v1.json")
            .is_file()
    );
    assert_eq!(s.server.remaining(), 0);
    assert_eq!(s.server.failures(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_requirement_left_out_fails_precheck_and_is_repaired() {
    let mut missing = context_set("notifies via", false);
    // R-VIS-004 is cited nowhere and not listed as not drawn.
    missing["diagrams"][0]["graph"]["nodes"][1]["tags"] = json!(["R-VIS-002"]);
    let s = closed_after_round1(vec![
        playback(missing),
        repairer(&context_set("notifies via", false).to_string()),
    ])
    .await;
    run(
        &s.engine,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await;
    let record = record_of(&s, "docs/diagrams/vision");
    let ledger = ledger_of(&s, &record.run_id);
    assert_eq!(ledger.kind, "diagram_set");
    assert!(
        ledger.attempts[0]
            .digest
            .iter()
            .any(|d| d.starts_with("diagram_set.requirement_not_drawn")),
        "{:?}",
        ledger.attempts[0].digest
    );
    assert!(ledger.attempts[1].passed);
}

#[tokio::test(flavor = "multi_thread")]
async fn playback_questions_are_answered_then_the_interview_reopens() {
    let s = closed_after_round1(vec![playback(context_set("notifies via", false))]).await;
    let e = &s.engine;
    run(
        e,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await;
    // Answered while in playback (spec/09 §5.7 `A`), analysed after Reopen.
    answer(e, "Q-VIS-007", "No credentials; intranet only.").await;
    assert!(
        read(&s.root, "docs/interview/vision/adhoc.md").contains("No credentials; intranet only.")
    );
    run(
        e,
        Command::Reopen {
            layer: Layer::Vision,
        },
    )
    .await;
    assert_eq!(
        e.snapshot().layer(Layer::Vision).map(|l| l.state),
        Some(LayerState::Interviewing)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn after_reopen_only_new_answers_are_analysed_and_assumptions_can_retire() {
    let s = closed_after_round1(vec![
        playback(context_set("notifies via", false)),
        analyst(json!({
            "new_requirements": [
                {"key": "tmp:1", "text": "The mail relay needs no credentials; it accepts intranet mail.", "sources": ["Q-VIS-007"]}
            ],
            "superseded": [],
            "assumptions": [],
            "retired": [
                {"id": "A-VIS-002", "reason": "The relay question is settled, so the pass mark is no longer left open."}
            ],
            "category_updates": [
                {"category": "external systems", "status": "confirmed", "evidence": ["tmp:1"]}
            ],
            "contradictions": []
        })),
    ])
    .await;
    let e = &s.engine;
    run(
        e,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await;
    answer(e, "Q-VIS-007", "No credentials; intranet only.").await;
    run(
        e,
        Command::Reopen {
            layer: Layer::Vision,
        },
    )
    .await;
    let Outcome::Analysed { summary } = ingest(e).await else {
        panic!("analysed")
    };
    // The analyst saw only the new answer, not round 1 again.
    let reqs = requests(&s, "answer-analyst");
    let user = reqs
        .last()
        .and_then(|r| r.messages().last().map(|m| m.1.clone()))
        .unwrap_or_default();
    assert!(user.contains("## Answers to analyse"), "{user}");
    assert!(user.contains("Q-VIS-007") && user.contains("No credentials; intranet only."));
    for old in ["### Q-VIS-001", "### Q-VIS-005", "The company mail relay."] {
        assert!(!user.contains(old), "{old} was sent again:\n{user}");
    }
    // One requirement, and A-VIS-002 retired with its reason.
    assert_eq!(summary.requirements.len(), 1);
    assert_eq!(
        summary
            .retired
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        ["A-VIS-002"]
    );
    let text = read(&s.root, "docs/assumptions.toml");
    let block = text
        .split("[[assumption]]")
        .find(|b| b.contains("id = \"A-VIS-002\""))
        .unwrap_or_default();
    assert!(block.contains("status = \"retired\""), "{block}");
    assert!(block.contains("retired_reason = "), "{block}");
    // Nothing is left to analyse.
    assert!(
        e.run(Command::IngestAnswers {
            scope: VISION.into()
        })
        .await
        .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn evidence_kinds_an_analysis_cannot_carry_are_dropped() {
    let s = setup(vec![
        interviewer(round1()),
        analyst(analysis1()),
        ScriptedCall::new(
            "reviewer",
            &json!({"lens": "contradiction", "findings": [
                {"severity": "blocking", "claim": "R-VIS-001 should be cited.",
                 "evidence": {"kind": "missing_id", "id": "R-VIS-001"}},
                {"severity": "blocking", "claim": "Quoted from the analysis.",
                 "evidence": {"kind": "excerpt", "doc": "analysis", "excerpt": "Only coordinators invite pilot users."}}
            ]})
            .to_string(),
        ),
    ])
    .await;
    // This test turns the analysis lens back on.
    let config = s.root.join("qboot.toml");
    let text = fs::read_to_string(&config).expect("config");
    fs::write(
        &config,
        text.replace("analysis = []", "analysis = [\"contradiction\"]"),
    )
    .expect("config");
    round(&s.engine).await;
    answer_round1(&s.engine).await;
    let Outcome::Analysed { .. } = ingest(&s.engine).await else {
        panic!("analysed")
    };
    assert!(requests(&s, "repairer").is_empty());
    let rec = record_of(&s, "docs/interview/vision/round-01.md#analysis");
    let ledger = ledger_of(&s, &rec.run_id);
    let findings = &ledger.attempts[0].findings;
    assert_eq!(findings.len(), 2);
    for f in findings {
        let review::FindingRecord { verdict, .. } = f;
        assert!(
            matches!(verdict, qboot_core::evidence::Verdict::Dropped(r) if r.contains("does not apply to vision answer analysis")),
            "{verdict:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn analysis_findings_that_need_a_decision_wait_in_the_panel() {
    let s = setup(vec![
        interviewer(round1()),
        analyst(analysis1()),
        ScriptedCall::new(
            "reviewer",
            &json!({"lens": "contradiction", "findings": [
                {"severity": "blocking", "claim": "Offline work conflicts with the mail relay.",
                 "evidence": {"kind": "contradiction", "excerpt": "The tool works offline and syncs when connected.",
                              "against": "Invitations are sent by email through the company mail relay."},
                 "question_for_user": "Must invitations wait until the tool is back online?"}
            ]})
            .to_string(),
        ),
    ])
    .await;
    let config = s.root.join("qboot.toml");
    let text = fs::read_to_string(&config).expect("config");
    fs::write(
        &config,
        text.replace("analysis = []", "analysis = [\"contradiction\"]"),
    )
    .expect("config");
    round(&s.engine).await;
    answer_round1(&s.engine).await;
    let Outcome::Analysed { summary } = ingest(&s.engine).await else {
        panic!("analysed")
    };
    // Accepted, no repair, and no question was opened for it.
    assert!(requests(&s, "repairer").is_empty());
    assert!(summary.contradictions.is_empty());
    let open = |e: &Engine| e.snapshot().open_questions.len();
    assert_eq!(open(&s.engine), 0);
    // It waits in the analysis review panel; the user asks it.
    let key = "docs/interview/vision/round-01.md#analysis";
    let panel = s
        .engine
        .snapshot()
        .interview
        .and_then(|i| i.analysis_review)
        .expect("panel");
    assert_eq!(panel.artifact, key);
    assert!(panel.findings[0].asks(), "{:?}", panel.findings);
    run(
        &s.engine,
        Command::AskFinding {
            layer: Layer::Vision,
            finding: 0,
            artifact: Some(key.into()),
        },
    )
    .await;
    assert_eq!(open(&s.engine), 1);
    assert!(
        read(&s.root, "docs/interview/vision/adhoc.md")
            .contains("Must invitations wait until the tool is back online?")
    );
}

// ── M8: draft, review, approve ───────────────────────────────────────────

/// The context diagram with no open question, so G4 passes.
fn settled_context() -> Value {
    let mut v = context_set("notifies via", false);
    v["diagrams"][0]["graph"]["nodes"][2]["tags"] = json!(["R-VIS-003"]);
    v["new_questions"] = json!([]);
    v
}

/// A vision draft that passes the `spec_draft` checks, G5 and G6.
fn vision_draft(offline: &str) -> Value {
    let block = |kind: &str, text: &str, traces: &[&str]| json!({"type": kind, "text": text, "traces": traces});
    json!({
        "documents": [{
            "doc": "vision",
            "title": "Vision — pilot",
            "sections": [
                {"heading": "Purpose", "blocks": [block("text", "pilot tracks which pilot users finished onboarding.", &["R-VIS-002"])]},
                {"heading": "Actors", "blocks": [block("bullet", "Coordinator: the only person who invites pilot users.", &["R-VIS-001"])]},
                {"heading": "Goals", "blocks": [block("bullet", "The coordinator sees each user's onboarding state.", &["R-VIS-002"])]},
                {"heading": "Non-goals", "blocks": [block("text", "Onboarding content is authored elsewhere.", &["A-VIS-001"])]},
                {"heading": "Success measures", "blocks": [block("text", "No success threshold is set yet.", &["A-VIS-002"])]},
                {"heading": "Constraints", "blocks": [
                    block("bullet", "Invitations go by email through the company mail relay.", &["R-VIS-003"]),
                    block("bullet", offline, &["R-VIS-004"])
                ]},
                {"heading": "Risks", "blocks": [block("text", "Users may stall without the coordinator noticing.", &["R-VIS-002"])]}
            ]
        }],
        "new_questions": []
    })
}

const OFFLINE: &str = "The tool works offline and syncs when connected.";
const LENSES: [&str; 4] = ["gaps", "contradiction", "ambiguity", "testability"];

fn reviewer(lens: &str, findings: Value) -> ScriptedCall {
    ScriptedCall::new(
        "reviewer",
        &json!({"lens": lens, "findings": findings}).to_string(),
    )
}

/// Every document lens with nothing to report.
fn clean_review() -> Vec<ScriptedCall> {
    LENSES.iter().map(|l| reviewer(l, json!([]))).collect()
}

fn spec_writer(v: &Value) -> ScriptedCall {
    ScriptedCall::new("spec-writer", &v.to_string())
}

/// Round 1, closed, the context diagram drawn and accepted: ready to draft.
async fn ready_to_draft(more: Vec<ScriptedCall>) -> Setup {
    let mut calls = vec![playback(settled_context())];
    calls.extend(more);
    let s = closed_after_round1(calls).await;
    run(
        &s.engine,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await;
    s
}

fn state_of(s: &Setup) -> LayerState {
    s.engine
        .snapshot()
        .layer(Layer::Vision)
        .map(|l| l.state)
        .expect("vision")
}

async fn draft(s: &Setup) -> Outcome {
    run(
        &s.engine,
        Command::Draft {
            layer: Layer::Vision,
        },
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn vision_is_drafted_reviewed_and_approved_end_to_end() {
    let mut calls = vec![spec_writer(&vision_draft(OFFLINE))];
    calls.extend(clean_review());
    let s = ready_to_draft(calls).await;

    let Outcome::Drafted {
        documents,
        questions,
    } = draft(&s).await
    else {
        panic!("drafted")
    };
    assert_eq!(documents, vec!["docs/vision.md".to_string()]);
    assert!(questions.is_empty());
    assert_eq!(state_of(&s), LayerState::Review);
    let doc = read(&s.root, "docs/vision.md");
    assert!(doc.starts_with("<!-- qboot:doc layer=vision version=1 -->\n# Vision — pilot\n"));
    assert!(doc.contains("[R-VIS-004]"), "{doc}");
    // Rendering is deterministic: the file is exactly what qboot renders.
    let d: qboot_core::docs::SpecDraft =
        serde_json::from_value(vision_draft(OFFLINE)).expect("draft");
    assert_eq!(doc, qboot_core::docs::render("vision", &d.documents[0], 1));
    assert_eq!(
        record_of(&s, "docs/vision.md").status,
        ReviewStatus::Accepted
    );
    // Every lens ran, one call each.
    let lenses: Vec<String> = requests(&s, "reviewer")
        .iter()
        .map(|r| {
            let user = r.messages().last().map(|m| m.1.clone()).unwrap_or_default();
            LENSES
                .iter()
                .find(|l| user.contains(&format!("for {l}.")))
                .map(|l| l.to_string())
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(lenses, LENSES.map(String::from).to_vec());

    // The approval dialog's gates, then Approve.
    let Outcome::ApprovalCheck {
        reports, approved, ..
    } = run(
        &s.engine,
        Command::ApprovalGates {
            layer: Layer::Vision,
        },
    )
    .await
    else {
        panic!("gates")
    };
    assert!(!approved);
    let ids: Vec<&str> = reports.iter().map(|r| r.gate.as_str()).collect();
    assert_eq!(ids, ["G4", "G5", "G6", "G7", "G11", "G13"]);
    assert!(reports.iter().all(|r| r.passed), "{reports:#?}");
    let Outcome::ApprovalCheck {
        approved,
        hash,
        files,
        report_path,
        ..
    } = run(
        &s.engine,
        Command::Approve {
            layer: Layer::Vision,
        },
    )
    .await
    else {
        panic!("approve")
    };
    assert!(approved);
    assert!(files.contains(&"docs/vision.md".to_string()));
    assert!(files.contains(&"docs/diagrams/vision/context.json".to_string()));
    assert!(report_path.is_some_and(|p| s.root.join(p).is_file()));
    assert_eq!(state_of(&s), LayerState::Approved);

    // The hash is stable: recomputed from the files, and after reopening the
    // project G11 finds nothing changed.
    let project = qboot_core::project::Project::load(&s.root).expect("load");
    let rec = project.state.get(Layer::Vision);
    assert_eq!(rec.approved_hash.as_deref(), Some(hash.as_str()));
    let again = qboot_core::hash::approval_hash(&s.root, &files)
        .expect("hash")
        .0;
    assert_eq!(again, hash);
    let reopened = Engine::open(&s.root, false).expect("reopen");
    let Outcome::Checked { reports, .. } = reopened.run(Command::Check).await.expect("check")
    else {
        panic!("checked")
    };
    assert!(reports.iter().all(|r| r.passed), "{reports:#?}");
    assert_eq!(
        reopened.snapshot().layer(Layer::Vision).map(|l| l.state),
        Some(LayerState::Approved)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn reviewer_calls_see_neither_the_author_reasoning_nor_other_lenses() {
    let author = format!(
        "<think>AUTHOR-REASONING-7731</think>{}",
        vision_draft(OFFLINE)
    );
    let s = ready_to_draft(vec![
        ScriptedCall::new("spec-writer", &author),
        reviewer(
            "gaps",
            json!([{
                "severity": "minor",
                "claim": "GAPS-FINDING-4410: who resets a stalled user?",
                "evidence": {"kind": "excerpt", "doc": "vision", "excerpt": "Users may stall without the coordinator noticing."}
            }]),
        ),
        reviewer("contradiction", json!([])),
        reviewer("ambiguity", json!([])),
        reviewer("testability", json!([])),
    ])
    .await;
    draft(&s).await;
    let reqs = requests(&s, "reviewer");
    assert_eq!(reqs.len(), 4);
    for r in &reqs {
        let all: String = r
            .messages()
            .iter()
            .map(|(_, c)| c.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        // The artifact is there, as a document.
        assert!(all.contains("Coordinator: the only person who invites pilot users."));
        assert!(all.contains("## Artifact to review"), "{all}");
        // Blind: no author reasoning, no other lens's findings, no attempts.
        assert!(!all.contains("AUTHOR-REASONING-7731"));
        assert!(!all.contains("GAPS-FINDING-4410"));
        assert!(!all.contains("spec-writer") && !all.contains("repairer"));
        assert!(!all.to_lowercase().contains("attempt"), "{all}");
        // One user message after the system prompt: no earlier conversation.
        assert_eq!(r.messages().len(), 2);
    }
    // The verified minor finding is shown, not repaired.
    let rec = record_of(&s, "docs/vision.md");
    assert_eq!(rec.status, ReviewStatus::Accepted);
    let ledger = ledger_of(&s, &rec.run_id);
    let f = &ledger.attempts[0].findings[0];
    assert!(f.verified() && !f.blocks());
}

#[tokio::test(flavor = "multi_thread")]
async fn unverified_findings_are_dropped_logged_and_never_block() {
    let s = ready_to_draft(vec![
        spec_writer(&vision_draft(OFFLINE)),
        reviewer(
            "gaps",
            json!([
                {"severity": "blocking", "claim": "Quoted words that are not in the document.",
                 "evidence": {"kind": "excerpt", "doc": "vision", "excerpt": "users are paid a bonus for finishing"}},
                {"severity": "blocking", "claim": "An ID that does not exist.",
                 "evidence": {"kind": "missing_id", "id": "R-VIS-099"}}
            ]),
        ),
        reviewer("contradiction", json!([])),
        reviewer("ambiguity", json!([])),
        reviewer("testability", json!([])),
    ])
    .await;
    let Outcome::Drafted { .. } = draft(&s).await else {
        panic!("drafted")
    };
    assert!(requests(&s, "repairer").is_empty());
    let rec = record_of(&s, "docs/vision.md");
    let ledger = ledger_of(&s, &rec.run_id);
    assert_eq!(ledger.attempts.len(), 1);
    assert!(ledger.attempts[0].passed);
    let findings = &ledger.attempts[0].findings;
    assert_eq!(findings.len(), 2);
    assert!(findings.iter().all(|f| !f.verified()), "{findings:#?}");
    // Logged with the reason in the ledger file.
    let text = read(&s.root, &review::ledger_path(&rec.run_id));
    assert!(text.contains("dropped"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocking_finding_is_repaired_and_not_raised_again() {
    let fixed = "The tool works offline and uploads progress within 5 minutes of reconnecting.";
    let mut calls = vec![
        spec_writer(&vision_draft(OFFLINE)),
        reviewer("gaps", json!([])),
        reviewer("contradiction", json!([])),
        reviewer(
            "ambiguity",
            json!([{
                "severity": "blocking",
                "claim": "When syncing happens is not measurable.",
                "evidence": {"kind": "excerpt", "doc": "vision", "excerpt": "syncs when connected"},
                "fix": "Say how soon after reconnecting progress is uploaded."
            }]),
        ),
        reviewer("testability", json!([])),
        repairer(&vision_draft(fixed).to_string()),
    ];
    calls.extend(clean_review());
    let s = ready_to_draft(calls).await;
    let Outcome::Drafted { .. } = draft(&s).await else {
        panic!("drafted")
    };
    // The repair got the verified finding, with its evidence and fix.
    let repair = requests(&s, "repairer");
    assert_eq!(repair.len(), 1);
    let user = repair[0]
        .messages()
        .last()
        .map(|m| m.1.clone())
        .unwrap_or_default();
    assert!(
        user.contains("When syncing happens is not measurable."),
        "{user}"
    );
    assert!(user.contains("syncs when connected"));
    // The next critique with the same lens did not raise it: accepted.
    let rec = record_of(&s, "docs/vision.md");
    let ledger = ledger_of(&s, &rec.run_id);
    assert_eq!(ledger.status, ReviewStatus::Accepted);
    assert_eq!(ledger.attempts.len(), 2);
    assert!(!ledger.attempts[0].passed && ledger.attempts[1].passed);
    assert!(ledger.attempts[1].findings.is_empty());
    assert!(read(&s.root, "docs/vision.md").contains("within 5 minutes"));
    // G13 now passes for the layer.
    let project = qboot_core::project::Project::load(&s.root).expect("load");
    let g13 = qboot_core::gates::g13(&project, Layer::Vision);
    assert!(g13.passed, "{g13:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn findings_only_escalation_can_be_accepted_with_an_override() {
    let stuck = json!([{
        "severity": "blocking",
        "claim": "When syncing happens is not measurable.",
        "evidence": {"kind": "excerpt", "doc": "vision", "excerpt": "syncs when connected"},
        "fix": "Say how soon after reconnecting progress is uploaded."
    }]);
    let critique = |findings: &Value| {
        vec![
            reviewer("gaps", json!([])),
            reviewer("contradiction", json!([])),
            reviewer("ambiguity", findings.clone()),
            reviewer("testability", json!([])),
        ]
    };
    let mut calls = vec![spec_writer(&vision_draft(OFFLINE))];
    calls.extend(critique(&stuck));
    // The repair changes nothing the reviewer cares about: same signature.
    calls.push(repairer(
        &vision_draft("The tool works offline and syncs when connected again.").to_string(),
    ));
    calls.extend(critique(&stuck));
    let s = ready_to_draft(calls).await;
    let Outcome::Escalated { run_id, .. } = draft(&s).await else {
        panic!("escalated")
    };
    assert_eq!(ledger_of(&s, &run_id).stop, Some(StopReason::SameSignature));
    assert_eq!(state_of(&s), LayerState::Drafting);
    let esc = s.engine.snapshot().escalations;
    assert!(esc.iter().any(|e| e.run_id == run_id && e.can_override));
    let out = resolve(
        &s,
        &run_id,
        EscalationAction::AcceptOverride {
            reason: "Sync timing is settled in architecture.".into(),
        },
    )
    .await
    .expect("override");
    assert!(matches!(out, Outcome::Drafted { .. }));
    let rec = record_of(&s, "docs/vision.md");
    assert_eq!(rec.status, ReviewStatus::Overridden);
    assert_eq!(state_of(&s), LayerState::Review);
    let project = qboot_core::project::Project::load(&s.root).expect("load");
    assert!(qboot_core::gates::g13(&project, Layer::Vision).passed);
}

// ── M9: architecture and contracts ───────────────────────────────────────

fn blocks(heading: &str, text: &str, traces: &[&str]) -> Value {
    json!({"heading": heading, "blocks": [{"type": "text", "text": text, "traces": traces}]})
}

/// One question per category, answered freely.
fn layer_batch(categories: &[&str]) -> ScriptedCall {
    interviewer(
        categories
            .iter()
            .enumerate()
            .map(|(i, c)| q(i as u32 + 1, c, &format!("What is decided about {c}?")))
            .collect(),
    )
}

/// One requirement per answered question `Q-<code>-001..n`.
fn layer_analysis(code: &str, texts: &[&str]) -> ScriptedCall {
    analyst(json!({
        "new_requirements": texts.iter().enumerate().map(|(i, t)| json!({
            "key": format!("tmp:{}", i + 1),
            "text": t,
            "sources": [format!("Q-{code}-{:03}", i + 1)]
        })).collect::<Vec<_>>(),
        "superseded": [],
        "assumptions": [],
        "category_updates": [],
        "contradictions": []
    }))
}

async fn answer_all(e: &Engine, scope: &str, code: &str, n: u32) {
    for i in 1..=n {
        e.run(Command::SetAnswer {
            scope: scope.into(),
            qid: format!("Q-{code}-{i:03}"),
            answer: format!("Decided: answer {i}."),
        })
        .await
        .expect("answer");
    }
}

/// Interview (one round, closed with a reason), playback and draft of a
/// layer, then Approve.
async fn run_layer(
    e: &Engine,
    layer: Layer,
    scope: &str,
    code: &str,
    n: u32,
) -> Vec<qboot_core::gates::GateReport> {
    run(e, Command::StartLayer { layer }).await;
    run(
        e,
        Command::RunRound {
            scope: scope.into(),
        },
    )
    .await;
    answer_all(e, scope, code, n).await;
    run(
        e,
        Command::IngestAnswers {
            scope: scope.into(),
        },
    )
    .await;
    run(
        e,
        Command::CloseInterview {
            layer,
            reason: Some("Enough for the pilot.".into()),
        },
    )
    .await;
    let Outcome::Drawn { .. } = run(e, Command::Playback { layer }).await else {
        panic!("{scope} drawn")
    };
    let Outcome::Drafted { documents, .. } = run(e, Command::Draft { layer }).await else {
        panic!("{scope} drafted")
    };
    assert!(!documents.is_empty());
    let Outcome::ApprovalCheck {
        approved, reports, ..
    } = run(e, Command::Approve { layer }).await
    else {
        panic!("{scope} approval")
    };
    assert!(approved, "{scope}: {reports:#?}");
    reports
}

fn architecture_diagrams() -> Value {
    json!({
        "diagrams": [
            {"name": "containers", "kind": "graph", "title": "pilot-app containers", "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "web", "label": "Web server", "kind": "container", "tags": ["R-ARC-001"]},
                    {"id": "db", "label": "SQLite", "kind": "store", "tags": ["R-ARC-001"]},
                    {"id": "relay", "label": "Mail relay", "kind": "external", "tags": ["R-ARC-002"]}
                ],
                "edges": [
                    {"id": "store", "from": "web", "to": "db", "label": "stores", "tags": ["R-ARC-001"]},
                    {"id": "mail", "from": "web", "to": "relay", "label": "sends", "tags": ["R-ARC-002"]}
                ]
            }},
            {"name": "deployment", "kind": "graph", "title": "pilot-app deployment", "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "host", "label": "Intranet host", "kind": "system", "tags": ["R-ARC-003"]},
                    {"id": "app", "label": "pilot-app", "kind": "container", "tags": ["R-ARC-003"]}
                ],
                "edges": [{"id": "runs", "from": "host", "to": "app", "label": "runs", "tags": ["R-ARC-003"]}]
            }},
            {"name": "invite", "kind": "sequence", "title": "Invite a pilot user", "sequence": {
                "participants": [
                    {"id": "web", "label": "Web server", "tags": ["R-ARC-001"]},
                    {"id": "relay", "label": "Mail relay", "tags": ["R-ARC-002"]}
                ],
                "messages": [
                    {"id": "send", "from": "web", "to": "relay", "label": "send invitation", "kind": "async", "tags": ["R-ARC-002"]}
                ]
            }}
        ],
        "new_questions": [],
        "not_drawn": []
    })
}

fn architecture_draft() -> Value {
    let heads = [
        "Containers",
        "Data stores",
        "Communication",
        "Deployment",
        "Trust boundaries",
        "Failure handling",
        "Observability",
        "Performance targets",
    ];
    let traces = [
        "R-ARC-001",
        "R-ARC-001",
        "R-ARC-002",
        "R-ARC-003",
        "R-ARC-003",
        "R-ARC-001",
        "R-ARC-003",
        "R-ARC-001",
    ];
    json!({
        "documents": [
            {"doc": "architecture", "title": "Architecture — pilot", "sections": heads.iter().zip(traces).map(|(h, t)| blocks(h, &format!("{h} follow the decided design."), &[t])).collect::<Vec<_>>()},
            {"doc": "adr", "adr_key": "tmp:1", "title": "Use SQLite for progress", "sections": [
                blocks("Context", "Progress must survive restarts on one host.", &["R-ARC-001"]),
                blocks("Decision", "Store progress in SQLite next to the web server.", &["R-ARC-001"]),
                blocks("Alternatives", "PostgreSQL was rejected as heavier to run.", &["R-ARC-001"]),
                blocks("Consequences", "One process owns the database file.", &["R-ARC-001"])
            ]}
        ],
        "new_questions": []
    })
}

fn contracts_diagrams() -> Value {
    json!({
        "diagrams": [{"name": "entities", "kind": "er", "title": "Entities", "er": {
            "entities": [
                {"id": "invitation", "label": "Invitation", "tags": ["R-CON-001"],
                 "fields": [{"name": "id", "type": "InvitationId", "key": "pk", "tags": ["R-CON-001"]}]},
                {"id": "user", "label": "PilotUser", "tags": ["R-CON-002"],
                 "fields": [{"name": "id", "type": "UserId", "key": "pk", "tags": ["R-CON-002"]}]}
            ],
            "relations": [{"id": "for", "from": "invitation", "to": "user", "cardinality": "n-1", "tags": ["R-CON-002"]}]
        }}],
        "new_questions": [],
        "not_drawn": []
    })
}

fn contracts_draft() -> Value {
    let code = |text: &str, traces: &[&str]| json!({"type": "code", "language": "rust", "text": text, "traces": traces});
    json!({
        "documents": [
            {"doc": "contract:invitation", "form": "entity", "title": "Invitation", "sections": [
                {"heading": "Fields", "blocks": [code("pub struct Invitation { pub id: InvitationId, pub user: UserId }", &["R-CON-001"])]},
                blocks("Owner", "The invitations module owns invitations.", &["R-CON-001"]),
                blocks("Invariants", "An invitation names exactly one pilot user.", &["R-CON-002"]),
                blocks("Lifecycle", "Invitations are created and then accepted.", &["R-CON-001"]),
                blocks("Errors", "Creating a second invitation for a user fails.", &["R-CON-002"])
            ]},
            {"doc": "glossary", "title": "Glossary", "sections": [
                {"heading": "Terms", "blocks": [{"type": "bullet", "text": "**Invitation** — the message that starts onboarding.", "traces": ["R-CON-001"]}]}
            ]}
        ],
        "new_questions": []
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn architecture_and_contracts_approve_then_go_stale_when_vision_changes() {
    let arch = ["containers", "communication", "deployment"];
    let con = ["entities and fields", "lifecycles"];
    let mut calls = vec![
        playback(settled_context()),
        spec_writer(&vision_draft(OFFLINE)),
    ];
    calls.extend(clean_review());
    calls.extend([
        layer_batch(&arch),
        // First it tries to retire a vision assumption: refused (vision is
        // approved), then the repair drops it.
        {
            let arc = [
                "pilot-app is one web server with one SQLite database.",
                "Mail goes through the company SMTP relay.",
                "The app runs as one container on the intranet host.",
            ];
            let mut v: Value =
                serde_json::from_str(&layer_analysis("ARC", &arc).output).expect("json");
            v["retired"] =
                json!([{"id": "A-VIS-001", "reason": "Content is authored here after all."}]);
            analyst(v)
        },
        repairer(
            &layer_analysis(
                "ARC",
                &[
                    "pilot-app is one web server with one SQLite database.",
                    "Mail goes through the company SMTP relay.",
                    "The app runs as one container on the intranet host.",
                ],
            )
            .output,
        ),
        playback(architecture_diagrams()),
        spec_writer(&architecture_draft()),
    ]);
    calls.extend(clean_review());
    calls.extend([
        layer_batch(&con),
        layer_analysis(
            "CON",
            &[
                "An invitation records its id and the invited user.",
                "Each pilot user has at most one open invitation.",
            ],
        ),
        playback(contracts_diagrams()),
        spec_writer(&contracts_draft()),
    ]);
    // Contracts add the interface consistency lens (spec/15 §2).
    calls.extend(clean_review());
    calls.push(reviewer("interface_consistency", json!([])));
    let s = closed_after_round1(calls).await;
    let e = &s.engine;
    run(
        e,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await;
    run(
        e,
        Command::Draft {
            layer: Layer::Vision,
        },
    )
    .await;
    let Outcome::ApprovalCheck { approved, .. } = run(
        e,
        Command::Approve {
            layer: Layer::Vision,
        },
    )
    .await
    else {
        panic!("vision")
    };
    assert!(approved);

    let reports = run_layer(e, Layer::Architecture, "architecture", "ARC", 3).await;
    assert!(reports.iter().all(|r| r.gate != "D6"));
    let analysis = record_of(&s, "docs/interview/architecture/round-01.md#analysis");
    let first = &ledger_of(&s, &analysis.run_id).attempts[0];
    assert!(
        first
            .digest
            .iter()
            .any(|d| d.starts_with("answer_analysis.retired_inactive")),
        "{:?}",
        first.digest
    );
    // The ADR got the first number and the architecture files are frozen.
    assert!(
        s.root
            .join("docs/adr/ADR-0001-use-sqlite-for-progress.md")
            .is_file()
    );
    let adr = read(&s.root, "docs/adr/ADR-0001-use-sqlite-for-progress.md");
    assert!(adr.contains("# ADR-0001: Use SQLite for progress"), "{adr}");

    let reports = run_layer(e, Layer::Contracts, "contracts", "CON", 2).await;
    // D6 (warn-only): the contract's Rust signature compiles against stubs.
    let d6 = reports
        .iter()
        .find(|r| r.gate == "D6")
        .expect("D6 for a Rust project");
    assert!(d6.passed && d6.items.is_empty(), "{d6:#?}");
    assert!(d6.summary.contains("compiles"), "{}", d6.summary);
    let contract = read(&s.root, "docs/contracts/invitation.md");
    assert!(contract.starts_with("<!-- qboot:doc layer=contracts version=1 form=entity -->"));
    assert!(s.root.join("docs/glossary.md").is_file());
    let lenses: Vec<String> = requests(&s, "reviewer")
        .iter()
        .rev()
        .take(5)
        .map(|r| r.messages().last().map(|m| m.1.clone()).unwrap_or_default())
        .collect();
    assert!(
        lenses
            .iter()
            .any(|u| u.contains("for interface_consistency."))
    );
    let state = |l: Layer| e.snapshot().layer(l).map(|x| x.state);
    for l in [Layer::Vision, Layer::Architecture, Layer::Contracts] {
        assert_eq!(state(l), Some(LayerState::Approved), "{l}");
    }

    // An edit to the approved vision: vision back to review, later layers stale.
    let vision = s.root.join("docs/vision.md");
    let text = fs::read_to_string(&vision).expect("vision");
    fs::write(
        &vision,
        text.replace(
            "No success threshold is set yet.",
            "No success threshold is set yet; we aim for 80%.",
        ),
    )
    .expect("edit");
    let Outcome::Checked { reports, .. } = run(e, Command::Check).await else {
        panic!("check")
    };
    assert!(reports.iter().any(|r| r.gate == "G11" && !r.passed));
    assert_eq!(state(Layer::Vision), Some(LayerState::Review));
    assert_eq!(state(Layer::Architecture), Some(LayerState::Stale));
    assert_eq!(state(Layer::Contracts), Some(LayerState::Stale));
}

/// A repair that no longer fits the context escalates with the draft kept
/// (spec/15 §3.4: escalation never discards work), instead of failing.
#[tokio::test(flavor = "multi_thread")]
async fn a_repair_too_large_for_the_context_escalates_and_keeps_the_draft() {
    let mut calls = vec![
        interviewer(round1()),
        analyst(analysis1()),
        playback(settled_context()),
        spec_writer(&vision_draft(OFFLINE)),
    ];
    calls.extend([
        reviewer("gaps", json!([])),
        reviewer("contradiction", json!([])),
        reviewer(
            "ambiguity",
            json!([{"severity": "blocking", "claim": "When syncing happens is not measurable.",
                "evidence": {"kind": "excerpt", "doc": "vision", "excerpt": "syncs when connected"},
                "fix": "Say how soon after reconnecting progress is uploaded."}]),
        ),
        reviewer("testability", json!([])),
    ]);
    // The author fits this context; the repair (artifact + digest) does not.
    let s = setup_with(calls, 15_000).await;
    let e = &s.engine;
    round(e).await;
    answer_round1(e).await;
    ingest(e).await;
    run(
        e,
        Command::CloseInterview {
            layer: Layer::Vision,
            reason: Some("Enough.".into()),
        },
    )
    .await;
    run(
        e,
        Command::Playback {
            layer: Layer::Vision,
        },
    )
    .await;
    let Outcome::Escalated { run_id, .. } = draft(&s).await else {
        panic!("escalated")
    };
    assert!(requests(&s, "repairer").is_empty(), "no repair was sent");
    let ledger = ledger_of(&s, &run_id);
    assert_eq!(ledger.stop, Some(StopReason::TooLarge));
    assert!(
        ledger.notes.iter().any(|n| n.contains("repair not sent")),
        "{:?}",
        ledger.notes
    );
    assert!(s.root.join(review::pending_path(&run_id)).is_file());
    let esc = e.snapshot().escalations;
    assert!(esc.iter().any(|x| x.run_id == run_id && x.can_override));
}
