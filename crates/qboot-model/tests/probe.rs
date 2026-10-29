//! M2 acceptance: each mock server profile produces the right capabilities
//! (spec/02 §8, spec/12 M2).

// Test helpers may panic on setup failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use qboot_model::probe::{CheckId, CheckStatus, ProbeReport, probe};
use qboot_model::{
    ModelConfig, ReasoningMode, RetryPolicy, SchemaStore, ServerProfile, StructuredOutput,
};
use qboot_testkit::mock::{MockProfile, MockServer};
use tokio_util::sync::CancellationToken;

fn policy() -> RetryPolicy {
    RetryPolicy {
        transport_backoff: vec![],
        rate_limit_backoff: Duration::from_millis(10),
        connect_timeout: Duration::from_millis(500),
        idle_timeout: Duration::from_secs(5),
    }
}

async fn run(server: &MockServer, cfg: ModelConfig) -> (ProbeReport, Vec<(CheckId, CheckStatus)>) {
    let cfg = ModelConfig {
        base_url: server.base_url(),
        ..cfg
    };
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = {
        let seen = seen.clone();
        move |c: &qboot_model::probe::Check| seen.lock().unwrap().push((c.id, c.status))
    };
    let schemas = Arc::new(SchemaStore::builtin().expect("schemas"));
    let report = probe(&cfg, schemas, policy(), &sink, CancellationToken::new()).await;
    let seen = seen.lock().unwrap().clone();
    (report, seen)
}

fn status(report: &ProbeReport, id: CheckId) -> CheckStatus {
    report
        .checks
        .iter()
        .find(|c| c.id == id)
        .expect("check")
        .status
}

fn ollama_cfg() -> ModelConfig {
    ModelConfig {
        name: "qwen3.8:27b".into(),
        context_tokens: 32_768,
        ..ModelConfig::default()
    }
}

#[tokio::test]
async fn ollama_native_with_separate_reasoning_and_served_context() {
    let server = MockServer::start_profile(MockProfile::ollama(32_768))
        .await
        .expect("mock");
    let (report, seen) = run(&server, ollama_cfg()).await;
    assert!(report.passed(), "{:#?}", report.checks);
    let caps = &report.capabilities;
    assert_eq!(caps.server, ServerProfile::Ollama);
    assert_eq!(caps.structured_output, StructuredOutput::Native);
    assert_eq!(caps.reasoning, ReasoningMode::Separate);
    assert!(!caps.tokenize);
    assert_eq!(caps.context_served, Some(32_768));
    assert!(caps.context_verified);
    assert!(caps.model_listed);
    assert!(caps.first_token_ms.is_some());
    assert_eq!(report.server_version.as_deref(), Some("0.40.11-mock"));
    // Every check is reported running, then finished, in order.
    let finished: Vec<CheckId> = seen
        .iter()
        .filter(|(_, s)| *s != CheckStatus::Running)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(finished, CheckId::ALL);
    assert!(seen.iter().any(|(_, s)| *s == CheckStatus::Running));
}

#[tokio::test]
async fn ollama_serving_less_context_than_configured_fails_with_fix() {
    let server = MockServer::start_profile(MockProfile::ollama(8_192))
        .await
        .expect("mock");
    let (report, _) = run(&server, ollama_cfg()).await;
    let check = report
        .checks
        .iter()
        .find(|c| c.id == CheckId::Context)
        .expect("context");
    assert_eq!(check.status, CheckStatus::Fail);
    assert!(check.detail.contains("8,192"), "{}", check.detail);
    let fix = check.fix.as_deref().unwrap_or_default();
    assert!(
        fix.contains("8192") && fix.contains("OLLAMA_CONTEXT_LENGTH=32768"),
        "{fix}"
    );
    assert!(!report.capabilities.context_verified);
}

#[tokio::test]
async fn llama_cpp_inline_reasoning_tokenize_and_recall() {
    let server = MockServer::start_profile(MockProfile::llama_cpp())
        .await
        .expect("mock");
    let cfg = ModelConfig {
        name: "qwen".into(),
        context_tokens: 4_096,
        ..ModelConfig::default()
    };
    let (report, _) = run(&server, cfg).await;
    assert!(report.passed(), "{:#?}", report.checks);
    let caps = &report.capabilities;
    assert_eq!(caps.server, ServerProfile::LlamaCpp);
    assert_eq!(caps.reasoning, ReasoningMode::Inline);
    assert!(caps.tokenize);
    assert!(caps.context_verified);
    assert_eq!(caps.context_served, None);
}

#[tokio::test]
async fn prompt_only_when_the_server_rejects_schemas() {
    let profile = MockProfile {
        structured_output: false,
        ..MockProfile::generic()
    };
    let server = MockServer::start_profile(profile).await.expect("mock");
    let cfg = ModelConfig {
        name: "qwen".into(),
        ..ModelConfig::default()
    };
    let (report, _) = run(&server, cfg).await;
    assert_eq!(
        report.capabilities.structured_output,
        StructuredOutput::PromptOnly
    );
    assert_eq!(
        status(&report, CheckId::StructuredOutput),
        CheckStatus::Warn
    );
    assert_eq!(report.capabilities.server, ServerProfile::Generic);
}

#[tokio::test]
async fn no_reasoning() {
    let server = MockServer::start_profile(MockProfile::generic())
        .await
        .expect("mock");
    let cfg = ModelConfig {
        name: "qwen".into(),
        ..ModelConfig::default()
    };
    let (report, _) = run(&server, cfg).await;
    assert_eq!(report.capabilities.reasoning, ReasoningMode::None);
    assert_eq!(
        status(&report, CheckId::Context),
        CheckStatus::Warn,
        "generic: not verifiable"
    );
}

#[tokio::test]
async fn truncating_context_fails_the_recall_test() {
    let profile = MockProfile {
        truncate_at_tokens: Some(1_000),
        ..MockProfile::llama_cpp()
    };
    let server = MockServer::start_profile(profile).await.expect("mock");
    let cfg = ModelConfig {
        name: "qwen".into(),
        context_tokens: 4_096,
        ..ModelConfig::default()
    };
    let (report, _) = run(&server, cfg).await;
    let check = report
        .checks
        .iter()
        .find(|c| c.id == CheckId::Context)
        .expect("context");
    assert_eq!(check.status, CheckStatus::Fail);
    assert_eq!(
        check.fix.as_deref(),
        Some("Start llama-server with -c 4096")
    );
    assert!(!report.capabilities.context_verified);
}

#[tokio::test]
async fn unlisted_model_suggests_one_and_skips_model_checks() {
    let server = MockServer::start_profile(MockProfile::ollama(32_768))
        .await
        .expect("mock");
    let cfg = ModelConfig {
        name: "qwen".into(),
        ..ModelConfig::default()
    };
    let (report, _) = run(&server, cfg).await;
    let model = report
        .checks
        .iter()
        .find(|c| c.id == CheckId::Model)
        .expect("model");
    assert_eq!(model.status, CheckStatus::Fail);
    assert!(
        model
            .fix
            .as_deref()
            .unwrap_or_default()
            .contains("qwen3.8:27b")
    );
    assert_eq!(status(&report, CheckId::Response), CheckStatus::Skipped);
    assert_eq!(report.models, vec!["qwen3.8:27b"]);
}

#[tokio::test]
async fn unreachable_server_fails_first_and_skips_the_rest() {
    let server = MockServer::start_profile(MockProfile::ollama(32_768))
        .await
        .expect("mock");
    let url = server.base_url();
    drop(server);
    let cfg = ModelConfig {
        base_url: url,
        ..ollama_cfg()
    };
    let schemas = Arc::new(SchemaStore::builtin().expect("schemas"));
    let report = probe(&cfg, schemas, policy(), &|_| {}, CancellationToken::new()).await;
    assert_eq!(status(&report, CheckId::Reachable), CheckStatus::Fail);
    assert!(
        report.checks[0]
            .fix
            .as_deref()
            .unwrap_or_default()
            .contains("ollama serve")
    );
    assert_eq!(report.checks.len(), CheckId::ALL.len());
    assert!(
        report.checks[1..]
            .iter()
            .all(|c| c.status == CheckStatus::Skipped)
    );
}

#[tokio::test]
async fn configured_profile_that_does_not_match_warns() {
    let server = MockServer::start_profile(MockProfile::ollama(32_768))
        .await
        .expect("mock");
    let cfg = ModelConfig {
        server: ServerProfile::LlamaCpp,
        ..ollama_cfg()
    };
    let (report, _) = run(&server, cfg).await;
    assert_eq!(status(&report, CheckId::Reachable), CheckStatus::Warn);
}
