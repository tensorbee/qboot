//! M1 acceptance: every failure path in spec/02 §4–5 against the mock server
//! (spec/13 §3), plus retries, cancellation, events, logs and token counting.

// Test helpers may panic on setup failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use qboot_model::calllog::{CallLog, CallStatus};
use qboot_model::{
    Capabilities, ChatRequest, Client, EventSink, Issue, ModelConfig, ModelError, ModelEvent,
    NoValidation, RetryPolicy, SchemaStore, SemanticValidator, StructuredOutput,
};
use qboot_testkit::mock::{Fault, MockServer, Scenario, ScriptedCall};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

const QUESTIONS: &str =
    include_str!("../../qboot-testkit/fixtures/schemas/question_batch/round-architecture.json");

fn schemas() -> Arc<SchemaStore> {
    Arc::new(SchemaStore::builtin().expect("schemas"))
}

fn fast_policy() -> RetryPolicy {
    RetryPolicy {
        transport_backoff: vec![Duration::from_millis(10), Duration::from_millis(30)],
        rate_limit_backoff: Duration::from_millis(20),
        connect_timeout: Duration::from_millis(500),
        idle_timeout: Duration::from_secs(5),
    }
}

fn client_for(server: &MockServer, caps: Capabilities, logs: Option<&std::path::Path>) -> Client {
    let cfg = ModelConfig {
        base_url: server.base_url(),
        first_token_timeout_s: 1,
        timeout_s: 30,
        ..ModelConfig::default()
    };
    let client = Client::with_policy(cfg, caps, schemas(), fast_policy()).expect("client");
    match logs {
        Some(dir) => client.with_log_dir(dir.to_path_buf()),
        None => client,
    }
}

fn native() -> Capabilities {
    Capabilities::for_profile(qboot_model::ServerProfile::LlamaCpp)
}

fn request() -> ChatRequest {
    ChatRequest {
        role: "interviewer".into(),
        system: "You ask questions.".into(),
        user: "# Context\n## Intake\nA doc approvals app.\n# Task\nAsk.".into(),
        schema: Some("question_batch".into()),
        temperature: 0.5,
        max_tokens: 2000,
    }
}

async fn run(
    client: &Client,
    validator: &dyn SemanticValidator<Value>,
) -> Result<qboot_model::ChatResult<Value>, ModelError> {
    client
        .chat_json(
            request(),
            validator,
            &EventSink::none(),
            CancellationToken::new(),
        )
        .await
}

#[tokio::test]
async fn bounded_calls_charge_the_schema_against_a_lower_configured_model_budget() {
    use qboot_model::CallLimits;
    let server = mock(vec![ScriptedCall::new("interviewer", QUESTIONS)]).await;
    let logs = tempfile::tempdir().unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        context_tokens: 4096,
        budget_ratio: 0.5,
        ..ModelConfig::default()
    };
    let mut req = request();
    req.max_tokens = 1998;
    assert_eq!(cfg.prompt_budget(req.max_tokens), 50);
    assert!(
        qboot_model::tokens::estimate(&req.system).tokens
            + qboot_model::tokens::estimate(&req.user).tokens
            < 50,
        "the ordinary messages fit; the complete native schema must also be admitted"
    );
    let client = Client::with_policy(cfg, native(), schemas(), fast_policy())
        .unwrap()
        .with_log_dir(logs.path().into());
    let result = client
        .chat_json_with_limits::<Value>(
            req,
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: Some("lower-model-budget"),
                input_tokens: Some(6000),
            },
        )
        .await;
    assert!(
        matches!(result, Err(ModelError::InputBudget { budget: 50, .. })),
        "{result:?}"
    );
    assert!(
        server.requests().is_empty(),
        "a larger caller ceiling must not override the configured model budget"
    );
    let path = std::fs::read_dir(logs.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let log: CallLog = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(log.input_limit_tokens, Some(50));
    assert_eq!(log.status, CallStatus::Failed);
}

#[tokio::test]
async fn bounded_reported_usage_must_fit_the_lower_configured_model_budget() {
    use qboot_model::CallLimits;
    let mut call = ScriptedCall::new("interviewer", QUESTIONS);
    call.faults.push(Fault::UsagePromptTokens(2500));
    let server = mock(vec![call]).await;
    let logs = tempfile::tempdir().unwrap();
    let cfg = ModelConfig {
        base_url: server.base_url(),
        context_tokens: 6000,
        budget_ratio: 0.5,
        ..ModelConfig::default()
    };
    let mut req = request();
    req.schema = None;
    req.max_tokens = 1000;
    assert_eq!(cfg.prompt_budget(req.max_tokens), 2000);
    let client = Client::with_policy(cfg, native(), schemas(), fast_policy())
        .unwrap()
        .with_log_dir(logs.path().into());
    let result = client
        .chat_json_with_limits::<Value>(
            req,
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: Some("lower-measured-budget"),
                input_tokens: Some(6000),
            },
        )
        .await;
    assert!(
        matches!(
            result,
            Err(ModelError::InputBudget {
                tokens: 2500,
                budget: 2000
            })
        ),
        "{result:?}"
    );
    assert_eq!(
        server.requests().len(),
        1,
        "reported admission failure cannot trigger an output repair"
    );
    let path = std::fs::read_dir(logs.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let log: CallLog = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(log.input_limit_tokens, Some(2000));
    assert_eq!(log.error_code.as_deref(), Some("model.input_budget"));
    assert!(log.parsed.is_none());
}

#[tokio::test]
async fn bounded_calls_refuse_complete_schema_and_retry_context_before_sending() {
    use qboot_model::CallLimits;
    let server = mock(vec![ScriptedCall::new("interviewer", QUESTIONS)]).await;
    let logs = tempfile::tempdir().unwrap();
    let client = client_for(&server, native(), Some(logs.path()));
    let result = client
        .chat_json_with_limits::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: Some("bounded-unit"),
                input_tokens: Some(50),
            },
        )
        .await;
    assert!(
        matches!(result, Err(ModelError::InputBudget { budget: 50, .. })),
        "{result:?}"
    );
    assert!(
        server.requests().is_empty(),
        "the native schema itself must be charged"
    );
    let path = std::fs::read_dir(logs.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let log: CallLog = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(log.input_limit_tokens, Some(50));
    assert_eq!(log.error_code.as_deref(), Some("model.input_budget"));
    assert!(log.parsed.is_none());
}

#[tokio::test]
async fn bounded_call_cannot_accept_missing_usage_but_legacy_calls_keep_estimates() {
    use qboot_model::CallLimits;
    let mut missing = ScriptedCall::new("interviewer", QUESTIONS);
    missing.faults.push(Fault::NoUsage);
    let server = mock(vec![missing.clone(), missing]).await;
    let client = client_for(&server, native(), None);
    let result = client
        .chat_json_with_limits::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: Some("bounded-unit"),
                input_tokens: Some(6000),
            },
        )
        .await;
    assert!(
        matches!(result, Err(ModelError::InputUsageUnavailable)),
        "{result:?}"
    );
    assert_eq!(
        server.requests().len(),
        1,
        "missing usage cannot trigger an output repair"
    );
    let legacy = run(&client, &NoValidation).await.unwrap();
    assert!(legacy.usage.estimated);
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn bounded_calls_recheck_corrective_retry_messages() {
    use qboot_model::CallLimits;
    let invalid = format!("{{\"unrecognised\":\"{}\"}}", "x".repeat(10000));
    let server = mock(vec![ScriptedCall::new("interviewer", &invalid)]).await;
    let client = client_for(&server, native(), None);
    let result = client
        .chat_json_with_limits::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: None,
                input_tokens: Some(2500),
            },
        )
        .await;
    assert!(
        matches!(result, Err(ModelError::InputBudget { budget: 2500, .. })),
        "{result:?}"
    );
    assert_eq!(
        server.requests().len(),
        1,
        "the enlarged corrective retry must not be sent"
    );
}

#[tokio::test]
async fn bounded_calls_reject_reported_overflow_or_over_budget_usage_without_retry() {
    use qboot_model::CallLimits;
    for (reported, code) in [
        (6001, "model.input_budget"),
        (u64::from(u32::MAX) + 1, "model.input_usage_unavailable"),
        (0, "model.input_usage_unavailable"),
    ] {
        let mut call = ScriptedCall::new("interviewer", QUESTIONS);
        call.faults.push(Fault::UsagePromptTokens(reported));
        let server = mock(vec![call]).await;
        let logs = tempfile::tempdir().unwrap();
        let client = client_for(&server, native(), Some(logs.path()));
        let result = client
            .chat_json_with_limits::<Value>(
                request(),
                &NoValidation,
                &EventSink::none(),
                CancellationToken::new(),
                CallLimits {
                    scope: Some("bounded-usage"),
                    input_tokens: Some(6000),
                },
            )
            .await;
        let error = result.unwrap_err();
        assert_eq!(error.code(), code);
        assert!(!error.is_output_error());
        assert_eq!(server.requests().len(), 1);
        let path = std::fs::read_dir(logs.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let log: CallLog = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(log.status, CallStatus::Failed);
        assert_eq!(log.error_code.as_deref(), Some(code));
        assert_eq!(log.attempts.len(), 1);
        assert_eq!(log.attempts[0].raw, QUESTIONS);
        assert!(log.parsed.is_none());
    }
}

#[tokio::test]
async fn bounded_calls_preserve_valid_measured_results_and_their_limits() {
    use qboot_model::CallLimits;
    let server = mock(vec![ScriptedCall::new("interviewer", QUESTIONS)]).await;
    let logs = tempfile::tempdir().unwrap();
    let client = client_for(&server, native(), Some(logs.path()));
    let result = client
        .chat_json_with_limits::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: Some("bounded-positive"),
                input_tokens: Some(6000),
            },
        )
        .await
        .unwrap();
    assert!(!result.usage.estimated);
    assert!(result.usage.prompt_tokens > 0 && result.usage.prompt_tokens <= 6000);
    let log: CallLog =
        serde_json::from_slice(&std::fs::read(result.log_path.unwrap()).unwrap()).unwrap();
    assert_eq!(log.input_limit_tokens, Some(6000));
    assert_eq!(log.status, CallStatus::Ok);
    assert!(log.parsed.is_some());
    assert_eq!(server.requests().len(), 1);
}

async fn mock(calls: Vec<ScriptedCall>) -> MockServer {
    MockServer::start(Scenario::new(calls)).await.expect("mock")
}

fn assert_mock_ok(server: &MockServer) {
    assert_eq!(server.failures(), Vec::<String>::new());
    assert_eq!(server.remaining(), 0, "scripted calls left unused");
}

#[tokio::test]
async fn valid_output_first_time() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS).slots(&["Intake"]),
    ])
    .await;
    let logs = tempfile::tempdir().expect("tempdir");
    let client = client_for(&server, native(), Some(logs.path()));
    let result = run(&client, &NoValidation).await.expect("valid");
    assert_eq!(result.attempts, 1);
    assert_eq!(result.value["questions"][0]["key"], "tmp:1");
    assert!(!result.usage.estimated);
    assert_mock_ok(&server);

    // Native structured output: bundled schema in response_format, no $ref.
    let body = &server.requests()[0].body;
    assert_eq!(
        body["response_format"]["json_schema"]["name"],
        "question_batch"
    );
    assert!(!body["response_format"].to_string().contains("$ref"));
    assert_eq!(server.requests()[0].role, "interviewer");

    let log_path = result.log_path.expect("call log written");
    let log: CallLog =
        serde_json::from_str(&std::fs::read_to_string(log_path).expect("read")).expect("parse");
    assert_eq!(log.status, CallStatus::Ok);
    assert_eq!(log.attempts.len(), 1);
    assert_eq!(
        log.attempts[0].request, *body,
        "log holds the request exactly as sent"
    );
    assert!(log.parsed.is_some());
}

#[tokio::test]
async fn inline_think_block_is_reasoning_not_output() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS)
            .fault(Fault::ThinkInline)
            .chunk_size(3),
    ])
    .await;
    let result = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid");
    assert_eq!(result.reasoning, "scripted reasoning");
    assert!(!result.raw.contains("think"));
}

#[tokio::test]
async fn separate_reasoning_content_is_captured() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS).fault(Fault::ReasoningSeparate),
    ])
    .await;
    let result = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid");
    assert_eq!(result.reasoning, "scripted reasoning");
}

#[tokio::test]
async fn prose_and_fences_around_json_are_stripped() {
    let wrapped = format!("Sure! Here it is:\n```json\n{QUESTIONS}\n```\nHope that helps.");
    let server = mock(vec![ScriptedCall::new("interviewer", &wrapped)]).await;
    let result = run(&client_for(&server, native(), None), &NoValidation).await;
    assert!(result.is_ok(), "{:?}", result.err());
}

#[tokio::test]
async fn no_json_then_valid_retries_once() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", "I cannot answer that."),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    let result = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid on retry");
    assert_eq!(result.attempts, 2);
    assert_mock_ok(&server);
}

/// M1 acceptance: the retry request contains the error list and the truncated
/// previous output.
#[tokio::test]
async fn malformed_json_retry_carries_errors_and_previous_output() {
    let long_garbage = format!("{{\"questions\": [{}", "x".repeat(6000));
    let server = mock(vec![
        ScriptedCall::new("interviewer", &long_garbage),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid on retry");
    let retry = &server.requests()[1];
    let messages = retry.messages();
    let roles: Vec<&str> = messages.iter().map(|(r, _)| r.as_str()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(
        messages[0],
        server.requests()[0].messages()[0],
        "same system message"
    );
    assert_eq!(
        messages[1],
        server.requests()[0].messages()[1],
        "same user message"
    );
    assert_eq!(
        messages[2].1.chars().count(),
        4000,
        "previous output truncated"
    );
    assert!(
        messages[3]
            .1
            .starts_with("Your previous output was rejected.\nErrors:\n- line 1")
    );
    assert!(
        messages[3]
            .1
            .ends_with("Return the corrected JSON object only.")
    );
}

#[tokio::test]
async fn schema_invalid_retry_lists_paths() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS).fault(Fault::SchemaInvalid),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    let result = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid on retry");
    assert_eq!(result.attempts, 2);
    let correction = &server.requests()[1].messages()[3].1;
    assert!(correction.contains("- /: "), "{correction}");
}

struct MaxQuestions(usize);

impl SemanticValidator<Value> for MaxQuestions {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        let n = value["questions"].as_array().map_or(0, Vec::len);
        if n > self.0 {
            vec![Issue::new(
                "/questions",
                format!("{n} questions; batch size is {}", self.0),
            )]
        } else {
            Vec::new()
        }
    }
}

#[tokio::test]
async fn component_output_budgets_only_lower_the_configured_ceiling() {
    use qboot_model::{AttemptBudget, CallLimits};
    for (requested, expected) in [(1, 1), (255, 3)] {
        let server = mock(vec![ScriptedCall::new("interviewer", QUESTIONS); 3]).await;
        let logs = tempfile::tempdir().unwrap();
        let client = client_for(&server, native(), Some(logs.path()));
        let err = client
            .chat_json_with_attempt_budget::<Value>(
                request(),
                &MaxQuestions(1),
                &EventSink::none(),
                CancellationToken::new(),
                CallLimits::default(),
                AttemptBudget {
                    output_attempts: std::num::NonZeroU8::new(requested).unwrap(),
                    transport_retries: usize::MAX,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, ModelError::Exhausted { attempts, .. } if attempts == expected));
        assert_eq!(server.requests().len(), usize::from(expected));
        assert_eq!(server.remaining(), 3 - usize::from(expected));
        assert!(server.failures().is_empty());
        let log_path = std::fs::read_dir(logs.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let log: CallLog =
            serde_json::from_str(&std::fs::read_to_string(log_path).unwrap()).unwrap();
        let effective = log.attempt_budget.unwrap();
        assert_eq!(effective.output_attempts.get(), expected);
        assert_eq!(effective.transport_retries, 2);
    }
}

#[tokio::test]
async fn component_transport_budgets_do_not_restart_for_the_next_call() {
    use qboot_model::CallLimits;
    let server = mock(vec![
        ScriptedCall::new("interviewer", "").fault(Fault::Http500),
        ScriptedCall::new("interviewer", QUESTIONS),
        ScriptedCall::new("interviewer", "").fault(Fault::Http500),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    let logs = tempfile::tempdir().unwrap();
    let client = client_for(&server, native(), Some(logs.path()));
    let mut budget = client.attempt_budget();
    budget.transport_retries = 1;
    let first = client
        .chat_json_with_attempt_budget::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits::default(),
            budget,
        )
        .await
        .unwrap();
    assert_eq!(first.attempts, 1);
    assert_eq!(first.transport_retries, 1);
    budget.output_attempts =
        std::num::NonZeroU8::new(budget.output_attempts.get() - first.attempts).unwrap();
    budget.transport_retries -= first.transport_retries;
    let second = client
        .chat_json_with_attempt_budget::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits::default(),
            budget,
        )
        .await
        .unwrap_err();
    assert!(matches!(second, ModelError::Http { status: 500, .. }));
    assert_eq!(server.requests().len(), 3);
    assert_eq!(server.remaining(), 1);
    assert!(server.failures().is_empty());
    let records: Vec<CallLog> = std::fs::read_dir(logs.path())
        .unwrap()
        .map(|entry| {
            serde_json::from_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap()).unwrap()
        })
        .collect();
    assert_eq!(records.len(), 2);
    assert_ne!(records[0].call_id, records[1].call_id);
    assert!(records.iter().any(|log| log.status == CallStatus::Failed));
    assert!(
        records.iter().any(|log| log.status == CallStatus::Ok
            && log.attempt_budget.unwrap().transport_retries == 1)
    );
    assert!(records.iter().any(|log| log.status == CallStatus::Failed
        && log.attempt_budget.unwrap().transport_retries == 0));
}

#[tokio::test]
async fn semantic_errors_retry_then_exhaust() {
    // max_retries = 2: three attempts, all too many questions.
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS),
        ScriptedCall::new("interviewer", QUESTIONS),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    let logs = tempfile::tempdir().expect("tempdir");
    let client = client_for(&server, native(), Some(logs.path()));
    let err = run(&client, &MaxQuestions(1)).await.expect_err("exhausted");
    assert_eq!(err.code(), "model.exhausted");
    match &err {
        ModelError::Exhausted { attempts, last } => {
            assert_eq!(*attempts, 3);
            assert_eq!(last.code(), "model.semantic_invalid");
        }
        other => panic!("unexpected {other:?}"),
    }
    let correction = &server.requests()[1].messages()[3].1;
    assert!(correction.contains("- /questions: 2 questions; batch size is 1"));
    assert_mock_ok(&server);

    let log_file = std::fs::read_dir(logs.path())
        .expect("logs")
        .next()
        .expect("one log")
        .expect("entry")
        .path();
    let log: CallLog =
        serde_json::from_str(&std::fs::read_to_string(log_file).expect("read")).expect("parse");
    assert_eq!(log.status, CallStatus::Failed);
    assert_eq!(log.error_code.as_deref(), Some("model.exhausted"));
    assert_eq!(
        log.attempts.len(),
        3,
        "raw outputs of every attempt are kept"
    );
    assert!(log.attempts.iter().all(|a| !a.raw.is_empty()));
}

#[tokio::test]
async fn http_500_retries_with_backoff() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", "").fault(Fault::Http500),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    let result = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid after 500");
    assert_eq!(
        result.attempts, 1,
        "transport retries are not output attempts"
    );
    assert_mock_ok(&server);
}

#[tokio::test]
async fn repeated_500_fails_after_two_backoffs() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", "").fault(Fault::Http500),
        ScriptedCall::new("interviewer", "").fault(Fault::Http500),
        ScriptedCall::new("interviewer", "").fault(Fault::Http500),
    ])
    .await;
    let err = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect_err("fails");
    assert!(matches!(err, ModelError::Http { status: 500, .. }));
    assert_mock_ok(&server);
}

#[tokio::test]
async fn rate_limit_429_backs_off() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", "").fault(Fault::Http429),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid after 429");
    assert_mock_ok(&server);
}

#[tokio::test]
async fn client_errors_do_not_retry() {
    // An unknown schema never reaches the server.
    let server = mock(vec![]).await;
    let client = client_for(&server, native(), None);
    let mut req = request();
    req.schema = Some("nope".into());
    let err = client
        .chat_json::<Value>(
            req,
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
        )
        .await
        .expect_err("unknown schema");
    assert_eq!(err.code(), "model.schema_unknown");
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn unreachable_server_after_retries() {
    let server = mock(vec![]).await;
    let mut cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    drop(server); // nothing listens on that port any more
    cfg.first_token_timeout_s = 1;
    let client = Client::with_policy(cfg, native(), schemas(), fast_policy()).expect("client");
    let err = run(&client, &NoValidation).await.expect_err("unreachable");
    assert_eq!(err.code(), "model.unreachable");
}

#[tokio::test]
async fn first_token_timeout() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS).fault(Fault::TimeoutFirstToken),
    ])
    .await;
    let started = Instant::now();
    let err = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect_err("timeout");
    assert_eq!(err.code(), "model.timeout_first_token");
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn mid_stream_disconnect_retries_on_a_new_request() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS).fault(Fault::DisconnectAfterBytes(300)),
        ScriptedCall::new("interviewer", QUESTIONS),
    ])
    .await;
    let result = run(&client_for(&server, native(), None), &NoValidation)
        .await
        .expect("valid after disconnect");
    assert_eq!(result.attempts, 1);
    assert_mock_ok(&server);
}

/// M1 acceptance: cancellation closes the HTTP stream within 100 ms.
#[tokio::test]
async fn cancellation_closes_the_stream_quickly() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS)
            .chunk_size(4)
            .latency(50),
    ])
    .await;
    let logs = tempfile::tempdir().expect("tempdir");
    let client = client_for(&server, native(), Some(logs.path()));
    let cancel = CancellationToken::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let events = EventSink::channel(tx);
    let call = {
        let cancel = cancel.clone();
        async move {
            client
                .chat_json::<Value>(request(), &NoValidation, &events, cancel)
                .await
        }
    };
    let handle = tokio::spawn(call);
    // Wait for the first streamed token, then cancel.
    loop {
        match rx.recv().await {
            Some(ModelEvent::Token { .. }) => break,
            Some(_) => continue,
            None => panic!("no tokens before the call ended"),
        }
    }
    let cancelled_at = Instant::now();
    cancel.cancel();
    let err = handle.await.expect("join").expect_err("cancelled");
    assert_eq!(err.code(), "model.cancelled");
    assert!(
        cancelled_at.elapsed() < Duration::from_millis(100),
        "call returned late"
    );
    // The server notices the closed connection at its next write (≤ 50 ms later).
    let deadline = Instant::now() + Duration::from_millis(500);
    while server.closed().is_empty() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let closed = *server
        .closed()
        .first()
        .expect("server saw the stream close");
    assert!(
        closed.duration_since(cancelled_at) < Duration::from_millis(100),
        "stream closed {:?} after cancel",
        closed.duration_since(cancelled_at)
    );
    let log_file = std::fs::read_dir(logs.path())
        .expect("logs")
        .next()
        .expect("log")
        .expect("entry")
        .path();
    let log: CallLog =
        serde_json::from_str(&std::fs::read_to_string(log_file).expect("read")).expect("parse");
    assert_eq!(log.status, CallStatus::Cancelled);
}

#[tokio::test]
async fn prompt_only_mode_appends_the_schema() {
    let server = mock(vec![ScriptedCall::new("interviewer", QUESTIONS)]).await;
    let caps = Capabilities {
        structured_output: StructuredOutput::PromptOnly,
        ..native()
    };
    run(&client_for(&server, caps, None), &NoValidation)
        .await
        .expect("valid");
    let req = &server.requests()[0];
    assert!(req.body.get("response_format").is_none());
    let user = &req.messages()[1].1;
    assert!(user.contains("## Output format"));
    assert!(user.contains("\"questions\""), "bundled schema included");
    assert!(!user.contains("$ref"));
}

#[tokio::test]
async fn extra_body_and_role_temperature_are_sent() {
    let server = mock(vec![ScriptedCall::new("interviewer", QUESTIONS)]).await;
    let mut cfg = ModelConfig {
        base_url: server.base_url(),
        ..ModelConfig::default()
    };
    cfg.temperature.insert("interviewer".into(), 0.7);
    cfg.extra_body.insert(
        "chat_template_kwargs".into(),
        serde_json::json!({"enable_thinking": false}),
    );
    let client = Client::with_policy(cfg, native(), schemas(), fast_policy()).expect("client");
    run(&client, &NoValidation).await.expect("valid");
    let body = &server.requests()[0].body;
    assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
    let temperature = body["temperature"].as_f64().unwrap_or_default();
    assert!((temperature - 0.7).abs() < 1e-6);
}

#[tokio::test]
async fn token_events_are_coalesced_and_usage_estimated_when_missing() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS)
            .chunk_size(1)
            .fault(Fault::NoUsage),
    ])
    .await;
    let client = client_for(&server, native(), None);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let result = client
        .chat_json::<Value>(
            request(),
            &NoValidation,
            &EventSink::channel(tx),
            CancellationToken::new(),
        )
        .await
        .expect("valid");
    assert!(result.usage.estimated);
    let mut tokens = 0;
    let mut text = String::new();
    let mut finished = false;
    while let Ok(event) = rx.try_recv() {
        match event {
            ModelEvent::Token {
                text: t,
                in_reasoning,
                ..
            } => {
                assert!(!in_reasoning);
                tokens += 1;
                text.push_str(&t);
            }
            ModelEvent::Finished { .. } => finished = true,
            _ => {}
        }
    }
    assert!(finished);
    assert_eq!(text, QUESTIONS, "every streamed character arrives once");
    assert!(
        tokens < QUESTIONS.chars().count() / 2,
        "{tokens} token events for {} chunks",
        QUESTIONS.chars().count()
    );
}

#[tokio::test]
async fn token_count_uses_tokenize_when_available() {
    let server = mock(vec![]).await;
    let exact = client_for(&server, native(), None)
        .count_tokens("abcdefgh")
        .await;
    assert!(exact.exact);
    assert_eq!(exact.tokens, 2, "mock counts one token per 4 chars");

    let caps = Capabilities {
        tokenize: false,
        ..native()
    };
    let estimate = client_for(&server, caps, None)
        .count_tokens("abcdefgh")
        .await;
    assert!(!estimate.exact);
    assert_eq!(estimate.tokens, 3);
}

/// A thinking model that spends the whole allowance reasoning fails at once with
/// a clear error; a retry with the same limit would only think again.
#[tokio::test]
async fn reasoning_that_uses_up_the_allowance_is_not_retried() {
    let server = mock(vec![
        ScriptedCall::new("interviewer", QUESTIONS).fault(Fault::ReasoningExhausted),
    ])
    .await;
    let dir = tempfile::tempdir().expect("tempdir");
    let err = run(
        &client_for(&server, native(), Some(dir.path())),
        &NoValidation,
    )
    .await
    .expect_err("no answer");
    assert_eq!(err.code(), "model.reasoning_exhausted");
    assert!(err.to_string().contains("[model.extra_body]"), "{err}");
    assert_mock_ok(&server);
    assert_eq!(server.requests().len(), 1, "not retried");
    let log = std::fs::read_dir(dir.path())
        .expect("logs")
        .flatten()
        .next()
        .expect("a call log");
    let text = std::fs::read_to_string(log.path()).expect("read");
    assert!(text.contains("model.reasoning_exhausted"));
    assert!(text.contains("Let me weigh each answer again."));
}

#[test]
fn server_extras_cannot_replace_the_bound_prompt_model_schema_or_output_limits() {
    for field in [
        "model",
        "messages",
        "max_tokens",
        "max_completion_tokens",
        "response_format",
        "stream",
        "stream_options",
        "n",
    ] {
        let mut cfg = ModelConfig::default();
        cfg.extra_body
            .insert(field.into(), serde_json::json!("override"));
        match Client::with_policy(cfg, native(), schemas(), fast_policy()) {
            Ok(_) => panic!("server extras replaced the framework field {field}"),
            Err(error) => assert_eq!(error.code(), "model.reserved_field"),
        }
    }
}
