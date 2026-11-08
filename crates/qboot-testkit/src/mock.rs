//! Mock OpenAI-compatible model server (spec/13 §3): replays scripted responses
//! in order, asserts each request's role and context slots, simulates latency and
//! chunking, and injects faults.

use std::collections::VecDeque;
use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use bytes::Bytes;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Injected failures (spec/13 §3).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// Output text that is not valid JSON.
    MalformedJson,
    /// Valid JSON that does not match the role's schema.
    SchemaInvalid,
    /// HTTP 500 instead of a response.
    #[serde(rename = "http_500")]
    Http500,
    /// HTTP 429 instead of a response.
    #[serde(rename = "http_429")]
    Http429,
    /// Send headers, then nothing until the client gives up.
    TimeoutFirstToken,
    /// Stream this many bytes of the SSE body, then drop the connection.
    DisconnectAfterBytes(usize),
    /// Wrap the output in `<think>…</think>` inside the content.
    ThinkInline,
    /// Send reasoning as `reasoning_content` deltas before the content.
    ReasoningSeparate,
    /// Omit `usage` from the final chunk.
    NoUsage,
    /// Report a chosen input usage to exercise caller admission, including overflow.
    UsagePromptTokens(u64),
    /// Spend the whole output allowance on separate reasoning: no content,
    /// `finish_reason = "length"` (a thinking model that never answers).
    ReasoningExhausted,
}

fn default_chunk_size() -> usize {
    16
}

#[derive(Clone)]
struct BeforeReply(Arc<dyn Fn() + Send + Sync>);
impl std::fmt::Debug for BeforeReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BeforeReply")
    }
}

/// One expected call and its scripted response.
#[derive(Debug, Clone, Deserialize)]
pub struct ScriptedCall {
    pub role: String,
    /// File (relative to the scenario directory) holding the output text.
    #[serde(default)]
    pub response: String,
    /// Slot headings (`## <name>`) the user message must contain.
    #[serde(default)]
    pub assert_slots: Vec<String>,
    #[serde(default)]
    pub faults: Vec<Fault>,
    /// Delay between streamed chunks.
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default = "default_chunk_size")]
    pub chunk_size: usize,
    /// The output text (loaded from `response`, or set directly in tests).
    #[serde(skip)]
    pub output: String,
    /// In-process test synchronization; never loaded from a scenario file.
    #[serde(skip)]
    before_reply: Option<BeforeReply>,
}

impl ScriptedCall {
    pub fn new(role: &str, output: &str) -> ScriptedCall {
        ScriptedCall {
            role: role.into(),
            response: String::new(),
            assert_slots: Vec::new(),
            faults: Vec::new(),
            latency_ms: 0,
            chunk_size: default_chunk_size(),
            output: output.into(),
            before_reply: None,
        }
    }

    pub fn fault(mut self, fault: Fault) -> ScriptedCall {
        self.faults.push(fault);
        self
    }

    pub fn latency(mut self, ms: u64) -> ScriptedCall {
        self.latency_ms = ms;
        self
    }

    pub fn chunk_size(mut self, n: usize) -> ScriptedCall {
        self.chunk_size = n.max(1);
        self
    }

    pub fn slots(mut self, slots: &[&str]) -> ScriptedCall {
        self.assert_slots = slots.iter().map(|s| s.to_string()).collect();
        self
    }

    /// Run at the actual HTTP request boundary before emitting any reply bytes.
    pub fn before_reply(mut self, action: impl Fn() + Send + Sync + 'static) -> Self {
        self.before_reply = Some(BeforeReply(Arc::new(action)));
        self
    }
}

/// `scenario.toml`: an ordered list of `[[call]]` entries.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Scenario {
    #[serde(default, rename = "call")]
    pub calls: Vec<ScriptedCall>,
}

impl Scenario {
    pub fn new(calls: Vec<ScriptedCall>) -> Scenario {
        Scenario { calls }
    }

    /// Load `<dir>/scenario.toml` and the response files it names.
    pub fn load(dir: &Path) -> Result<Scenario> {
        let path = dir.join("scenario.toml");
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let mut scenario: Scenario =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        for call in &mut scenario.calls {
            if !call.response.is_empty() {
                let file = dir.join(&call.response);
                call.output = fs::read_to_string(&file)
                    .with_context(|| format!("reading {}", file.display()))?;
            }
        }
        Ok(scenario)
    }
}

/// Which server the mock imitates when no scripted call is queued: it then
/// answers probe requests itself (spec/12 M2: one profile per capability case).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockKind {
    /// `/api/version` and `/api/ps` with this served context length.
    Ollama { served_context: u32 },
    /// `/props`, and `/tokenize` when `tokenize` is set.
    LlamaCpp,
    /// Only the OpenAI endpoints.
    Generic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockReasoning {
    None,
    Inline,
    Separate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockProfile {
    pub kind: MockKind,
    /// `false`: requests with `response_format` get HTTP 400.
    pub structured_output: bool,
    pub reasoning: MockReasoning,
    pub tokenize: bool,
    /// Prompt tokens (1 per 4 chars) beyond which the start of the prompt is lost.
    pub truncate_at_tokens: Option<u32>,
    pub models: Vec<String>,
}

impl MockProfile {
    pub fn ollama(served_context: u32) -> MockProfile {
        MockProfile {
            kind: MockKind::Ollama { served_context },
            structured_output: true,
            reasoning: MockReasoning::Separate,
            tokenize: false,
            truncate_at_tokens: None,
            models: vec!["qwen3.8:27b".into()],
        }
    }

    pub fn llama_cpp() -> MockProfile {
        MockProfile {
            kind: MockKind::LlamaCpp,
            structured_output: true,
            reasoning: MockReasoning::Inline,
            tokenize: true,
            truncate_at_tokens: None,
            models: vec!["qwen".into()],
        }
    }

    pub fn generic() -> MockProfile {
        MockProfile {
            kind: MockKind::Generic,
            structured_output: true,
            reasoning: MockReasoning::None,
            tokenize: false,
            truncate_at_tokens: None,
            models: vec!["qwen".into()],
        }
    }
}

/// A request the mock received.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub role: String,
    pub call_id: String,
    pub body: Value,
}

impl Recorded {
    pub fn messages(&self) -> Vec<(String, String)> {
        self.body["messages"]
            .as_array()
            .map(|m| {
                m.iter()
                    .map(|x| {
                        (
                            x["role"].as_str().unwrap_or("").to_string(),
                            x["content"].as_str().unwrap_or("").to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Default)]
struct Inner {
    queue: VecDeque<ScriptedCall>,
    /// Set once a chat has been served (Ollama lists loaded models in /api/ps).
    loaded: bool,
    requests: Vec<Recorded>,
    failures: Vec<String>,
    /// When a streaming response noticed the client had gone away.
    closed: Vec<Instant>,
}

#[derive(Clone)]
struct Shared {
    inner: Arc<Mutex<Inner>>,
    model: String,
    profile: Option<MockProfile>,
}

impl Shared {
    fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        let mut guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        f(&mut guard)
    }
}

pub struct MockServer {
    pub addr: SocketAddr,
    shared: Shared,
    task: JoinHandle<()>,
}

impl MockServer {
    pub async fn start(scenario: Scenario) -> Result<MockServer> {
        MockServer::start_on("127.0.0.1:0", scenario, "qwen").await
    }

    pub async fn start_on(bind: &str, scenario: Scenario, model: &str) -> Result<MockServer> {
        MockServer::launch(bind, scenario, model, None).await
    }

    /// A server that imitates `profile` and answers probe requests itself.
    pub async fn start_profile(profile: MockProfile) -> Result<MockServer> {
        let model = profile
            .models
            .first()
            .cloned()
            .unwrap_or_else(|| "qwen".into());
        MockServer::launch("127.0.0.1:0", Scenario::default(), &model, Some(profile)).await
    }

    async fn launch(
        bind: &str,
        scenario: Scenario,
        model: &str,
        profile: Option<MockProfile>,
    ) -> Result<MockServer> {
        let shared = Shared {
            inner: Arc::new(Mutex::new(Inner {
                queue: scenario.calls.into(),
                ..Inner::default()
            })),
            model: model.to_string(),
            profile: profile.clone(),
        };
        let mut app = Router::new()
            .route("/v1/chat/completions", post(chat))
            .route("/v1/models", get(models));
        match profile.as_ref().map(|p| (p.kind, p.tokenize)) {
            None => app = app.route("/tokenize", post(tokenize)),
            Some((MockKind::Ollama { .. }, _)) => {
                app = app
                    .route("/api/version", get(ollama_version))
                    .route("/api/ps", get(ollama_ps));
            }
            Some((MockKind::LlamaCpp, tok)) => {
                app = app.route("/props", get(llama_props));
                if tok {
                    app = app.route("/tokenize", post(tokenize));
                }
            }
            Some((MockKind::Generic, _)) => {}
        }
        let app = app.with_state(shared.clone());
        let listener = TcpListener::bind(bind).await?;
        let addr = listener.local_addr()?;
        let task = tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                eprintln!("mock-model: {e}");
            }
        });
        Ok(MockServer { addr, shared, task })
    }

    /// `http://127.0.0.1:<port>/v1`
    pub fn base_url(&self) -> String {
        format!("http://{}/v1", self.addr)
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.shared.with(|i| i.requests.clone())
    }

    /// Assertion failures (wrong role, missing slots, unexpected calls).
    pub fn failures(&self) -> Vec<String> {
        self.shared.with(|i| i.failures.clone())
    }

    pub fn remaining(&self) -> usize {
        self.shared.with(|i| i.queue.len())
    }

    /// Times at which a streaming response saw the client disconnect.
    pub fn closed(&self) -> Vec<Instant> {
        self.shared.with(|i| i.closed.clone())
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn models(State(s): State<Shared>) -> impl IntoResponse {
    let ids = s
        .profile
        .as_ref()
        .map_or_else(|| vec![s.model.clone()], |p| p.models.clone());
    let data: Vec<Value> = ids
        .iter()
        .map(|id| json!({"id": id, "object": "model"}))
        .collect();
    axum::Json(json!({"object": "list", "data": data}))
}

async fn ollama_version() -> impl IntoResponse {
    axum::Json(json!({"version": "0.40.11-mock"}))
}

async fn ollama_ps(State(s): State<Shared>) -> impl IntoResponse {
    let loaded = s.with(|i| i.loaded);
    let served = match s.profile.as_ref().map(|p| p.kind) {
        Some(MockKind::Ollama { served_context }) => served_context,
        _ => 0,
    };
    let models: Vec<Value> = if loaded {
        vec![json!({"name": s.model, "model": s.model, "context_length": served})]
    } else {
        Vec::new()
    };
    axum::Json(json!({"models": models}))
}

async fn llama_props() -> impl IntoResponse {
    axum::Json(json!({"default_generation_settings": {"n_ctx": 32768}}))
}

/// Answer a probe request according to the profile.
fn profile_reply(profile: &MockProfile, body: &Value) -> Result<String, String> {
    if body.get("response_format").is_some() && !profile.structured_output {
        return Err("response_format is not supported".into());
    }
    let user = body["messages"]
        .as_array()
        .and_then(|m| m.iter().find(|x| x["role"] == "user"))
        .and_then(|x| x["content"].as_str())
        .unwrap_or("");
    let answer = if let Some(rest) = user.split("The secret code is ").nth(1) {
        let code: String = rest.chars().take(8).collect();
        let tokens = user.chars().count().div_ceil(4) as u32;
        match profile.truncate_at_tokens {
            Some(limit) if tokens > limit => "I do not know the code.".to_string(),
            _ => code,
        }
    } else if body.get("response_format").is_some() {
        "{\"answer\": \"ok\", \"count\": 2}".to_string()
    } else {
        "OK".to_string()
    };
    Ok(answer)
}

/// One fake token per 4 characters, so counts are deterministic.
async fn tokenize(axum::Json(body): axum::Json<Value>) -> impl IntoResponse {
    let n = body["content"]
        .as_str()
        .map_or(0, |t| t.chars().count().div_ceil(4));
    axum::Json(json!({"tokens": vec![0; n]}))
}

async fn chat(
    State(s): State<Shared>,
    headers: HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> Response {
    let role = headers
        .get("x-qboot-role")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let call_id = headers
        .get("x-qboot-call-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let next = s.with(|i| {
        i.requests.push(Recorded {
            role: role.clone(),
            call_id,
            body: body.clone(),
        });
        i.queue.pop_front()
    });
    let Some(call) = next else {
        if let Some(profile) = &s.profile {
            s.with(|i| i.loaded = true);
            return match profile_reply(profile, &body) {
                Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
                Ok(answer) => {
                    let mut call = ScriptedCall::new(&role, &answer);
                    let content = match profile.reasoning {
                        MockReasoning::Inline => {
                            format!("<think>checking the request</think>{answer}")
                        }
                        MockReasoning::Separate => {
                            call.faults.push(Fault::ReasoningSeparate);
                            answer
                        }
                        MockReasoning::None => answer,
                    };
                    stream_response(&s, call, &body, content)
                }
            };
        }
        s.with(|i| {
            i.failures.push(format!(
                "unexpected call for role `{role}`: scenario exhausted"
            ))
        });
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "mock: no scripted call left",
        )
            .into_response();
    };
    if call.role != role {
        s.with(|i| {
            i.failures
                .push(format!("expected role `{}`, got `{role}`", call.role))
        });
    }
    let user = body["messages"]
        .as_array()
        .and_then(|m| m.iter().find(|x| x["role"] == "user"))
        .and_then(|x| x["content"].as_str())
        .unwrap_or("");
    for slot in &call.assert_slots {
        if !user.contains(&format!("## {slot}")) {
            s.with(|i| {
                i.failures
                    .push(format!("{}: missing slot heading `## {slot}`", call.role))
            });
        }
    }

    if let Some(action) = &call.before_reply {
        (action.0)();
    }
    if call.faults.contains(&Fault::Http500) {
        return (StatusCode::INTERNAL_SERVER_ERROR, "mock: injected 500").into_response();
    }
    if call.faults.contains(&Fault::Http429) {
        return (StatusCode::TOO_MANY_REQUESTS, "mock: injected 429").into_response();
    }

    let output = if call.faults.contains(&Fault::MalformedJson) {
        let half = call.output.chars().count() / 2;
        format!("{},", call.output.chars().take(half).collect::<String>())
    } else if call.faults.contains(&Fault::SchemaInvalid) {
        "{\"unexpected\": true}".to_string()
    } else {
        call.output.clone()
    };
    let content = if call.faults.contains(&Fault::ThinkInline) {
        format!("<think>scripted reasoning</think>{output}")
    } else {
        output
    };

    stream_response(&s, call, &body, content)
}

/// Send `content` as the scripted call says: streamed SSE, or one JSON body.
fn stream_response(s: &Shared, call: ScriptedCall, body: &Value, content: String) -> Response {
    if body["stream"].as_bool() != Some(true) {
        let message = json!({"role": "assistant", "content": content});
        return axum::Json(json!({
            "id": "mock", "object": "chat.completion", "model": s.model,
            "choices": [{"index": 0, "message": message, "finish_reason": "stop"}],
            "usage": usage(body, &content)
        }))
        .into_response();
    }

    let events = sse_events(&call, body, &content, &s.model);
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(4);
    let body_stream = futures::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    let shared = s.clone();
    tokio::spawn(async move {
        if call.faults.contains(&Fault::TimeoutFirstToken) {
            // Keep the response open, sending nothing, until the client leaves.
            tx.closed().await;
            shared.with(|i| i.closed.push(Instant::now()));
            return;
        }
        let limit = call.faults.iter().find_map(|f| match f {
            Fault::DisconnectAfterBytes(n) => Some(*n),
            _ => None,
        });
        let mut sent = 0usize;
        for event in events {
            let mut bytes = Bytes::from(event);
            if let Some(n) = limit {
                if sent + bytes.len() > n {
                    bytes = bytes.slice(..n.saturating_sub(sent));
                    let _ = tx.send(Ok(bytes)).await;
                    // Ending the body early drops the connection mid-stream.
                    let _ = tx
                        .send(Err(std::io::Error::other("mock: disconnect")))
                        .await;
                    return;
                }
                sent += bytes.len();
            }
            if tx.send(Ok(bytes)).await.is_err() {
                shared.with(|i| i.closed.push(Instant::now()));
                return;
            }
            if call.latency_ms > 0 {
                tokio::select! {
                    () = tx.closed() => {
                        shared.with(|i| i.closed.push(Instant::now()));
                        return;
                    }
                    () = tokio::time::sleep(Duration::from_millis(call.latency_ms)) => {}
                }
            }
        }
    });
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .body(Body::from_stream(body_stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn usage(body: &Value, content: &str) -> Value {
    let prompt: usize = body["messages"]
        .as_array()
        .map(|m| {
            m.iter()
                .filter_map(|x| x["content"].as_str())
                .map(str::len)
                .sum()
        })
        .unwrap_or(0);
    json!({"prompt_tokens": prompt.div_ceil(4), "completion_tokens": content.len().div_ceil(4)})
}

fn sse_events(call: &ScriptedCall, body: &Value, content: &str, model: &str) -> Vec<String> {
    let chunk = |delta: Value, finish: Value, usage_v: Option<Value>| {
        let mut c = json!({
            "id": "mock", "object": "chat.completion.chunk", "model": model,
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]
        });
        if let Some(u) = usage_v {
            c["usage"] = u;
        }
        format!("data: {c}\n\n")
    };
    let mut events = vec![chunk(
        json!({"role": "assistant", "content": ""}),
        Value::Null,
        None,
    )];
    if call.faults.contains(&Fault::ReasoningSeparate) {
        for part in ["scripted ", "reasoning"] {
            events.push(chunk(json!({"reasoning_content": part}), Value::Null, None));
        }
    }
    if call.faults.contains(&Fault::ReasoningExhausted) {
        for _ in 0..8 {
            events.push(chunk(
                json!({"reasoning_content": "Let me weigh each answer again. "}),
                Value::Null,
                None,
            ));
        }
        let max = body["max_tokens"].as_u64().unwrap_or(4096);
        events.push(chunk(
            json!({}),
            json!("length"),
            Some(json!({"prompt_tokens": usage(body, "")["prompt_tokens"], "completion_tokens": max})),
        ));
        events.push("data: [DONE]\n\n".to_string());
        return events;
    }
    let chars: Vec<char> = content.chars().collect();
    for piece in chars.chunks(call.chunk_size.max(1)) {
        let text: String = piece.iter().collect();
        events.push(chunk(json!({"content": text}), Value::Null, None));
    }
    let final_usage = (!call.faults.contains(&Fault::NoUsage)).then(|| {
        let mut value = usage(body, content);
        if let Some(tokens) = call.faults.iter().find_map(|f| {
            if let Fault::UsagePromptTokens(n) = f {
                Some(*n)
            } else {
                None
            }
        }) {
            value["prompt_tokens"] = json!(tokens);
        }
        value
    });
    events.push(chunk(json!({}), json!("stop"), final_usage));
    events.push("data: [DONE]\n\n".to_string());
    events
}
