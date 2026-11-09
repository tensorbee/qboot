//! Generation hints cannot replace canonical validation or caller limits.
#![allow(clippy::unwrap_used)]
use qboot_model::calllog::CallLog;
use qboot_model::{
    AttemptBudget, CallLimits, Capabilities, ChatRequest, Client, EventSink, ModelConfig,
    ModelError, NoValidation, SchemaStore, SchemaView, SchemaViewCall, ServerProfile,
    StructuredOutput,
};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{num::NonZeroU8, sync::Arc};
use tokio_util::sync::CancellationToken;
fn request() -> ChatRequest {
    ChatRequest {
        role: "assurance-critic-corrector".into(),
        schema: Some("feature_critic_correction".into()),
        system: "Correct only the selected field.".into(),
        user: "Complete original sources Ω and candidate stay exact.".into(),
        temperature: 0.2,
        max_tokens: 1500,
    }
}
fn options(view: Option<SchemaView>) -> SchemaViewCall<'static> {
    SchemaViewCall {
        limits: CallLimits {
            scope: Some("view-control"),
            input_tokens: Some(6000),
        },
        attempt_budget: AttemptBudget {
            output_attempts: NonZeroU8::MIN,
            transport_retries: 0,
        },
        view,
    }
}
fn client(
    server: &MockServer,
    caps: Capabilities,
    store: SchemaStore,
    logs: &std::path::Path,
) -> Client {
    Client::new(
        ModelConfig {
            base_url: server.base_url(),
            max_retries: 0,
            ..Default::default()
        },
        caps,
        Arc::new(store),
    )
    .unwrap()
    .with_log_dir(logs.into())
}
fn native() -> Capabilities {
    Capabilities::for_profile(ServerProfile::LlamaCpp)
}
#[tokio::test]
async fn native_views_are_per_call_and_canonical_validation_remains_authoritative() {
    let refusal = json!({"cannot_correct":"No permitted ID is absent."});
    let replacement = json!({"replacement":{"kind":"missing_id","id":"R-CON-002"}});
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new("assurance-critic-corrector", &refusal.to_string()),
        ScriptedCall::new("assurance-critic-corrector", &replacement.to_string()),
        ScriptedCall::new("assurance-critic-corrector", &replacement.to_string()),
    ]))
    .await
    .unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = client(
        &server,
        native(),
        SchemaStore::builtin().unwrap(),
        logs.path(),
    );
    let first = client
        .chat_json_with_schema_view::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await
        .unwrap();
    let first_log: CallLog =
        serde_json::from_slice(&std::fs::read(first.log_path.unwrap()).unwrap()).unwrap();
    assert_eq!(
        first_log.schema.as_deref(),
        Some("feature_critic_correction")
    );
    assert_eq!(first_log.schema_view, Some(SchemaView::CriticRefusal));
    assert_eq!(
        server.requests()[0].body["response_format"]["json_schema"]["schema"]["required"],
        json!(["cannot_correct"])
    );
    let ordinary = client
        .chat_json_with_attempt_budget::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(None).limits,
            options(None).attempt_budget,
        )
        .await
        .unwrap();
    let ordinary_log: CallLog =
        serde_json::from_slice(&std::fs::read(ordinary.log_path.unwrap()).unwrap()).unwrap();
    assert_eq!(ordinary_log.schema_view, None);
    assert_eq!(
        server.requests()[1].body["response_format"]["json_schema"]["name"],
        "feature_critic_correction"
    );
    // The mock deliberately ignores its grammar: base-valid still goes to the
    // caller's semantic admission, as existing correction tests require.
    let ignored = client
        .chat_json_with_schema_view::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await
        .unwrap();
    assert_eq!(ignored.value, replacement);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
}
#[tokio::test]
async fn prompt_only_views_keep_sources_and_show_the_selected_generation_schema() {
    let server = MockServer::start(Scenario::new(vec![ScriptedCall::new(
        "assurance-critic-corrector",
        r#"{"cannot_correct":"No eligible ID."}"#,
    )]))
    .await
    .unwrap();
    let logs = tempfile::tempdir().unwrap();
    let caps = Capabilities {
        structured_output: StructuredOutput::PromptOnly,
        ..native()
    };
    let client = client(&server, caps, SchemaStore::builtin().unwrap(), logs.path());
    let req = request();
    let original = req.user.clone();
    client
        .chat_json_with_schema_view::<Value>(
            req,
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await
        .unwrap();
    let body = &server.requests()[0].body;
    assert!(body.get("response_format").is_none());
    let user = body["messages"][1]["content"].as_str().unwrap();
    assert!(user.starts_with(&original));
    let schema = user.split_once("## Output format").unwrap().1;
    assert!(schema.contains("cannot_correct"));
    assert!(!schema.contains("\"replacement\""));
}
#[tokio::test]
async fn mismatched_and_unavailable_views_refuse_before_http() {
    let server = MockServer::start(Scenario::new(vec![])).await.unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = client(
        &server,
        native(),
        SchemaStore::builtin().unwrap(),
        logs.path(),
    );
    let mut wrong = request();
    wrong.schema = Some("question_batch".into());
    let result = client
        .chat_json_with_schema_view::<Value>(
            wrong,
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await;
    assert!(matches!(result, Err(ModelError::SchemaViewMismatch { .. })));
    assert!(server.requests().is_empty());
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("feature_critic_correction.schema.json"),
        include_str!("../../../assets/schemas/feature_critic_correction.schema.json"),
    )
    .unwrap();
    let client = Client::new(
        ModelConfig {
            base_url: server.base_url(),
            ..Default::default()
        },
        native(),
        Arc::new(SchemaStore::from_dir(dir.path()).unwrap()),
    )
    .unwrap();
    let result = client
        .chat_json_with_schema_view::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await;
    assert!(matches!(result, Err(ModelError::UnknownSchema(_))));
    assert!(server.requests().is_empty());
}
#[tokio::test]
async fn a_loose_custom_generation_view_cannot_relax_the_base_schema() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("feature_critic_correction.schema.json"),
        include_str!("../../../assets/schemas/feature_critic_correction.schema.json"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("feature_critic_refusal.schema.json"),
        r#"{"type":"object"}"#,
    )
    .unwrap();
    let server = MockServer::start(Scenario::new(vec![ScriptedCall::new(
        "assurance-critic-corrector",
        r#"{"cannot_correct":17}"#,
    )]))
    .await
    .unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = client(
        &server,
        native(),
        SchemaStore::from_dir(dir.path()).unwrap(),
        logs.path(),
    );
    let result = client
        .chat_json_with_schema_view::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await;
    assert!(matches!(
        result,
        Err(ModelError::Exhausted { attempts: 1, .. })
    ));
    assert_eq!(server.requests().len(), 1);
}
#[tokio::test]
async fn views_preserve_lower_input_and_output_ceilings() {
    let server = MockServer::start(Scenario::new(vec![ScriptedCall::new(
        "assurance-critic-corrector",
        r#"{"cannot_correct":17}"#,
    )]))
    .await
    .unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = client(
        &server,
        native(),
        SchemaStore::builtin().unwrap(),
        logs.path(),
    );
    let mut call = options(Some(SchemaView::CriticRefusal));
    call.attempt_budget.output_attempts = NonZeroU8::new(5).unwrap();
    let result = client
        .chat_json_with_schema_view::<Value>(
            request(),
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            call,
        )
        .await;
    assert!(matches!(
        result,
        Err(ModelError::Exhausted { attempts: 1, .. })
    ));
    assert_eq!(server.requests().len(), 1);
    let server = MockServer::start(Scenario::new(vec![])).await.unwrap();
    let client = Client::new(
        ModelConfig {
            base_url: server.base_url(),
            context_tokens: 4096,
            budget_ratio: 0.5,
            ..Default::default()
        },
        native(),
        Arc::new(SchemaStore::builtin().unwrap()),
    )
    .unwrap();
    let mut req = request();
    req.max_tokens = 1998;
    let result = client
        .chat_json_with_schema_view::<Value>(
            req,
            &NoValidation,
            &EventSink::none(),
            CancellationToken::new(),
            options(Some(SchemaView::CriticRefusal)),
        )
        .await;
    assert!(matches!(
        result,
        Err(ModelError::InputBudget { budget: 50, .. })
    ));
    assert!(server.requests().is_empty());
}
