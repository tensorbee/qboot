//! The client (spec/02 §2–5, §7, §9): one stateless chat call per attempt,
//! streamed, reasoning split off, output extracted and validated, retried with
//! the errors when invalid, logged in full.

use std::collections::HashMap;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroU8;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::StreamExt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::calllog::{AttemptLog, CallLog, CallStatus};
use crate::capabilities::{Capabilities, ReasoningMode};
use crate::config::ModelConfig;
use crate::error::ModelError;
use crate::events::{EventSink, ModelEvent};
use crate::extract::parse_json;
use crate::schema::SchemaStore;
use crate::schema_view::SchemaView;
use crate::sse::SseParser;
use crate::think::{Segment, ThinkSplitter, fix_orphan_close};
use crate::tokens::{TokenCount, estimate};
use crate::validate::{Issue, SemanticValidator};

/// ULID of one call (all its attempts).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CallId(pub String);

impl CallId {
    pub fn new() -> CallId {
        CallId(ulid::Ulid::generate().to_string())
    }
}

impl Default for CallId {
    fn default() -> Self {
        CallId::new()
    }
}

impl fmt::Display for CallId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    /// The server sent no usage; these are estimates (spec/02 §3).
    pub estimated: bool,
}

/// Explicit per-call ceilings also respect the configured output reservation
/// and prompt budget. Ordinary calls preserve their existing behaviour.
#[derive(Debug, Clone, Copy, Default)]
pub struct CallLimits<'a> {
    pub scope: Option<&'a str>,
    pub input_tokens: Option<u32>,
}

/// Remaining attempts for one component of a bounded logical operation.
/// A caller can lower, but cannot raise, this client's configured ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptBudget {
    pub output_attempts: NonZeroU8,
    pub transport_retries: usize,
}

/// A bounded generation hint. Canonical validation and semantic checks stay intact.
pub struct SchemaViewCall<'a> {
    pub limits: CallLimits<'a>,
    pub attempt_budget: AttemptBudget,
    pub view: Option<SchemaView>,
}
struct CallOptions<'a> {
    limits: CallLimits<'a>,
    attempt_budget: Option<AttemptBudget>,
    schema_view: Option<SchemaView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub role: String,
    pub system: String,
    pub user: String,
    /// Schema name (`question_batch`); `None` for free-form calls.
    pub schema: Option<String>,
    pub temperature: f32,
    pub max_tokens: u32,
}

#[derive(Debug, Clone)]
pub struct ChatResult<T> {
    pub value: T,
    pub raw: String,
    pub reasoning: String,
    pub usage: Usage,
    /// Output attempts used (1 = valid first time).
    pub attempts: u8,
    /// Actual transport backoffs used, separate from completed output attempts.
    pub transport_retries: usize,
    pub call_id: CallId,
    pub log_path: Option<PathBuf>,
}

/// Transport retry and timeout settings (spec/02 §3, §5). Tests shorten them.
#[derive(Debug, Clone, PartialEq)]
pub struct RetryPolicy {
    /// Backoff before each transport retry (connection refused, 5xx, dropped stream).
    pub transport_backoff: Vec<Duration>,
    pub rate_limit_backoff: Duration,
    pub connect_timeout: Duration,
    pub idle_timeout: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            transport_backoff: vec![Duration::from_secs(1), Duration::from_secs(3)],
            rate_limit_backoff: Duration::from_secs(5),
            connect_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(60),
        }
    }
}

/// Characters of the previous invalid output kept in a retry (spec/02 §5).
const RETRY_OUTPUT_CHARS: usize = 4_000;
/// Token events are coalesced to one per this interval (spec/02 §3).
const TOKEN_EVENT_INTERVAL: Duration = Duration::from_millis(33);

pub struct Client {
    http: reqwest::Client,
    cfg: ModelConfig,
    caps: Capabilities,
    schemas: Arc<SchemaStore>,
    log_dir: Option<PathBuf>,
    policy: RetryPolicy,
    token_cache: Mutex<HashMap<u64, u32>>,
}

struct StreamOut {
    content: String,
    reasoning: String,
    /// `length` when the server stopped at `max_tokens`.
    finish_reason: Option<String>,
    reasoning_mode: ReasoningMode,
    usage: Option<Usage>,
    first_token_ms: Option<u64>,
}

/// A plain (non-JSON) chat result, used by the capability probe.
#[derive(Debug, Clone, PartialEq)]
pub struct TextChat {
    pub content: String,
    pub reasoning: String,
    /// Where reasoning arrived: a separate field, inline `<think>`, or none.
    pub reasoning_mode: ReasoningMode,
    pub usage: Option<Usage>,
    pub first_token_ms: Option<u64>,
    pub total_ms: u64,
}

impl Client {
    pub fn new(
        cfg: ModelConfig,
        caps: Capabilities,
        schemas: Arc<SchemaStore>,
    ) -> Result<Client, ModelError> {
        Client::with_policy(cfg, caps, schemas, RetryPolicy::default())
    }

    pub fn with_policy(
        cfg: ModelConfig,
        caps: Capabilities,
        schemas: Arc<SchemaStore>,
        policy: RetryPolicy,
    ) -> Result<Client, ModelError> {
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
            if cfg.extra_body.contains_key(field) {
                return Err(ModelError::ReservedField(field.into()));
            }
        }
        let http = reqwest::Client::builder()
            .connect_timeout(policy.connect_timeout)
            .build()
            .map_err(|e| ModelError::Unreachable {
                url: cfg.base_url.clone(),
                detail: e.to_string(),
            })?;
        Ok(Client {
            http,
            cfg,
            caps,
            schemas,
            log_dir: None,
            policy,
            token_cache: Mutex::new(HashMap::new()),
        })
    }

    /// Write a call log per call into `dir` (`.qboot/log/calls/`).
    pub fn with_log_dir(mut self, dir: PathBuf) -> Client {
        self.log_dir = Some(dir);
        self
    }

    pub fn config(&self) -> &ModelConfig {
        &self.cfg
    }

    pub fn attempt_budget(&self) -> AttemptBudget {
        AttemptBudget {
            output_attempts: NonZeroU8::new(self.cfg.max_retries.saturating_add(1))
                .unwrap_or(NonZeroU8::MIN),
            transport_retries: self.policy.transport_backoff.len(),
        }
    }

    pub async fn chat_json_with_attempt_budget<T: DeserializeOwned>(
        &self,
        req: ChatRequest,
        validator: &dyn SemanticValidator<T>,
        events: &EventSink,
        cancel: CancellationToken,
        limits: CallLimits<'_>,
        attempt_budget: AttemptBudget,
    ) -> Result<ChatResult<T>, ModelError> {
        self.chat_json_with_options(
            req,
            validator,
            events,
            cancel,
            CallOptions {
                limits,
                attempt_budget: Some(attempt_budget),
                schema_view: None,
            },
        )
        .await
    }

    /// Use a compatible generation view without changing canonical admission.
    pub async fn chat_json_with_schema_view<T: DeserializeOwned>(
        &self,
        req: ChatRequest,
        validator: &dyn SemanticValidator<T>,
        events: &EventSink,
        cancel: CancellationToken,
        call: SchemaViewCall<'_>,
    ) -> Result<ChatResult<T>, ModelError> {
        self.chat_json_with_options(
            req,
            validator,
            events,
            cancel,
            CallOptions {
                limits: call.limits,
                attempt_budget: Some(call.attempt_budget),
                schema_view: call.view,
            },
        )
        .await
    }

    /// One validated JSON call, with corrective retries (spec/02 §4–5).
    pub async fn chat_json<T: DeserializeOwned>(
        &self,
        req: ChatRequest,
        validator: &dyn SemanticValidator<T>,
        events: &EventSink,
        cancel: CancellationToken,
    ) -> Result<ChatResult<T>, ModelError> {
        self.chat_json_scoped(req, validator, events, cancel, None)
            .await
    }

    /// The workflow scope is audit metadata only; it is never sent to the model.
    pub async fn chat_json_scoped<T: DeserializeOwned>(
        &self,
        req: ChatRequest,
        validator: &dyn SemanticValidator<T>,
        events: &EventSink,
        cancel: CancellationToken,
        scope: Option<&str>,
    ) -> Result<ChatResult<T>, ModelError> {
        self.chat_json_with_limits(
            req,
            validator,
            events,
            cancel,
            CallLimits {
                scope,
                input_tokens: None,
            },
        )
        .await
    }

    pub async fn chat_json_with_limits<T: DeserializeOwned>(
        &self,
        req: ChatRequest,
        validator: &dyn SemanticValidator<T>,
        events: &EventSink,
        cancel: CancellationToken,
        limits: CallLimits<'_>,
    ) -> Result<ChatResult<T>, ModelError> {
        self.chat_json_with_options(
            req,
            validator,
            events,
            cancel,
            CallOptions {
                limits,
                attempt_budget: None,
                schema_view: None,
            },
        )
        .await
    }

    async fn chat_json_with_options<T: DeserializeOwned>(
        &self,
        req: ChatRequest,
        validator: &dyn SemanticValidator<T>,
        events: &EventSink,
        cancel: CancellationToken,
        options: CallOptions<'_>,
    ) -> Result<ChatResult<T>, ModelError> {
        let CallOptions {
            limits,
            attempt_budget,
            schema_view,
        } = options;
        let attempt_budget = attempt_budget.map(|budget| {
            let configured = self.attempt_budget();
            AttemptBudget {
                output_attempts: budget.output_attempts.min(configured.output_attempts),
                transport_retries: budget.transport_retries.min(configured.transport_retries),
            }
        });
        if let Some(name) = &req.schema
            && self.schemas.bundled(name).is_none()
        {
            return Err(ModelError::UnknownSchema(name.clone()));
        }
        if let Some(view) = schema_view {
            if req.schema.as_deref() != Some(view.canonical()) {
                return Err(ModelError::SchemaViewMismatch {
                    view: view.schema(),
                    expected: view.canonical(),
                    actual: req.schema.clone(),
                });
            }
            if self.schemas.bundled(view.schema()).is_none() {
                return Err(ModelError::UnknownSchema(view.schema().into()));
            }
        }
        let call_id = CallId::new();
        let started = Instant::now();
        let input_limit = limits
            .input_tokens
            .map(|limit| limit.min(self.cfg.prompt_budget(req.max_tokens)));
        let mut log = CallLog {
            call_id: call_id.0.clone(),
            scope: limits.scope.map(str::to_string),
            input_limit_tokens: input_limit,
            attempt_budget,
            role: req.role.clone(),
            schema: req.schema.clone(),
            schema_view,
            model: self.cfg.name.clone(),
            base_url: self.cfg.base_url.clone(),
            started_at: now_rfc3339(),
            status: CallStatus::Failed,
            error_code: None,
            attempts: Vec::new(),
            parsed: None,
            total_ms: 0,
        };
        let user = self.user_message(&req, schema_view);
        let est_prompt = estimate(&req.system).tokens + estimate(&user).tokens;
        events.send(ModelEvent::Started {
            call_id: call_id.clone(),
            role: req.role.clone(),
            est_prompt_tokens: est_prompt,
        });

        let base = vec![
            json!({"role": "system", "content": req.system}),
            json!({"role": "user", "content": user}),
        ];
        let mut messages = base.clone();
        let mut output_attempt: u8 = 0;
        let mut transport_try = 0usize;

        loop {
            let body = self.body(&req, &messages, schema_view);
            let attempt_started = Instant::now();
            let attempt_no = log.attempts.len() as u8 + 1;
            if let Some(budget) = input_limit {
                // Include native schema, all messages and corrective retry
                // messages. No context is silently dropped to make it fit.
                let tokens = estimate(&body.to_string()).tokens;
                if tokens > budget {
                    let error = ModelError::InputBudget { tokens, budget };
                    log.attempts.push(attempt_log(
                        attempt_no,
                        body,
                        None,
                        Some(&error),
                        attempt_started,
                    ));
                    return Err(self.fail(log, started, error));
                }
            }
            let result = self
                .stream_once(&body, &req.role, &call_id, events, &cancel, started)
                .await;
            let out = match result {
                Ok(out) => out,
                Err(e) => {
                    log.attempts.push(attempt_log(
                        attempt_no,
                        body,
                        None,
                        Some(&e),
                        attempt_started,
                    ));
                    let backoff = if attempt_budget
                        .is_none_or(|budget| transport_try < budget.transport_retries)
                    {
                        self.transport_backoff(&e, transport_try)
                    } else {
                        None
                    };
                    if let Some(wait) = backoff {
                        transport_try += 1;
                        events.send(ModelEvent::Retry {
                            call_id: call_id.clone(),
                            attempt: attempt_no + 1,
                            reason: format!("{}: {e}", e.code()),
                        });
                        tokio::select! {
                            () = cancel.cancelled() => {
                                return Err(self.fail(log, started, ModelError::Cancelled));
                            }
                            () = tokio::time::sleep(wait) => continue,
                        }
                    }
                    return Err(self.fail(log, started, e));
                }
            };
            output_attempt += 1;

            if let Some(budget) = input_limit {
                let error = match out.usage {
                    Some(usage) if usage.prompt_tokens > budget => Some(ModelError::InputBudget {
                        tokens: usage.prompt_tokens,
                        budget,
                    }),
                    Some(usage) if usage.prompt_tokens > 0 && !usage.estimated => None,
                    _ => Some(ModelError::InputUsageUnavailable),
                };
                if let Some(error) = error {
                    log.attempts.push(attempt_log(
                        attempt_no,
                        body,
                        Some((&out, out.usage)),
                        Some(&error),
                        attempt_started,
                    ));
                    return Err(self.fail(log, started, error));
                }
            }

            let checked = self
                .check::<T>(&req, &out.content, validator)
                .map_err(|e| reasoning_exhausted(&out, req.max_tokens).unwrap_or(e));
            match checked {
                Ok((value, parsed)) => {
                    let usage = out.usage.unwrap_or(Usage {
                        prompt_tokens: est_prompt,
                        completion_tokens: estimate(&out.content).tokens
                            + estimate(&out.reasoning).tokens,
                        estimated: true,
                    });
                    log.attempts.push(attempt_log(
                        attempt_no,
                        body,
                        Some((&out, Some(usage))),
                        None,
                        attempt_started,
                    ));
                    log.parsed = Some(parsed);
                    log.status = CallStatus::Ok;
                    log.total_ms = started.elapsed().as_millis() as u64;
                    let log_path = self.write_log(&log);
                    events.send(ModelEvent::Finished {
                        call_id: call_id.clone(),
                        usage,
                        elapsed: started.elapsed(),
                    });
                    return Ok(ChatResult {
                        value,
                        raw: out.content,
                        reasoning: out.reasoning,
                        usage,
                        attempts: output_attempt,
                        transport_retries: transport_try,
                        call_id,
                        log_path,
                    });
                }
                Err(e) => {
                    log.attempts.push(attempt_log(
                        attempt_no,
                        body,
                        Some((&out, out.usage)),
                        Some(&e),
                        attempt_started,
                    ));
                    // A retry gets the same allowance and would think it away again.
                    if matches!(e, ModelError::ReasoningExhausted { .. }) {
                        return Err(self.fail(log, started, e));
                    }
                    if attempt_budget.map_or(output_attempt > self.cfg.max_retries, |budget| {
                        output_attempt >= budget.output_attempts.get()
                    }) {
                        let exhausted = ModelError::Exhausted {
                            attempts: output_attempt,
                            last: Box::new(e),
                        };
                        return Err(self.fail(log, started, exhausted));
                    }
                    let lines = e.retry_lines();
                    events.send(ModelEvent::Retry {
                        call_id: call_id.clone(),
                        attempt: output_attempt + 1,
                        reason: format!(
                            "{}: {}",
                            e.code(),
                            lines.first().cloned().unwrap_or_default()
                        ),
                    });
                    // A new stateless request: the original messages, the invalid
                    // output (truncated) and the errors (spec/02 §5).
                    messages = base.clone();
                    messages.push(json!({
                        "role": "assistant",
                        "content": truncate_chars(&out.content, RETRY_OUTPUT_CHARS)
                    }));
                    messages.push(json!({"role": "user", "content": retry_message(&lines)}));
                }
            }
        }
    }

    /// The user message, with the schema appended in prompt-only mode (spec/02 §2).
    fn user_message(&self, req: &ChatRequest, schema_view: Option<SchemaView>) -> String {
        match &req.schema {
            Some(name) if !self.caps.native_for(name) => {
                let schema = self
                    .schemas
                    .bundled(schema_view.map(SchemaView::schema).unwrap_or(name.as_str()))
                    .map(|s| serde_json::to_string_pretty(s).unwrap_or_default())
                    .unwrap_or_default();
                format!(
                    "{}\n\n## Output format\nOutput a single JSON object that matches this JSON Schema, and nothing else.\n\n```json\n{schema}\n```\n",
                    req.user
                )
            }
            _ => req.user.clone(),
        }
    }

    fn body(
        &self,
        req: &ChatRequest,
        messages: &[Value],
        schema_view: Option<SchemaView>,
    ) -> Value {
        let mut body = json!({
            "model": self.cfg.name,
            "messages": messages,
            "temperature": self.cfg.temperature.get(&req.role).copied().unwrap_or(req.temperature),
            "top_p": self.cfg.top_p,
            "max_tokens": req.max_tokens,
            "stream": true,
            "stream_options": {"include_usage": true},
        });
        if let Some(name) = &req.schema
            && self.caps.native_for(name)
            && let Some(schema) = self
                .schemas
                .server(schema_view.map(SchemaView::schema).unwrap_or(name.as_str()))
        {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": schema_view.map(SchemaView::schema).unwrap_or(name.as_str()), "strict": true, "schema": schema}
            });
        }
        if let Value::Object(map) = &mut body {
            for (k, v) in &self.cfg.extra_body {
                map.insert(k.clone(), v.clone());
            }
        }
        body
    }

    fn transport_backoff(&self, e: &ModelError, tried: usize) -> Option<Duration> {
        match e {
            ModelError::Http { status: 429, .. } => (tried < self.policy.transport_backoff.len())
                .then_some(self.policy.rate_limit_backoff),
            ModelError::Unreachable { .. } | ModelError::Stream(_) => {
                self.policy.transport_backoff.get(tried).copied()
            }
            ModelError::Http { status, .. } if *status >= 500 => {
                self.policy.transport_backoff.get(tried).copied()
            }
            _ => None,
        }
    }

    /// Extract, parse, validate against the schema, deserialise, check semantics.
    fn check<T: DeserializeOwned>(
        &self,
        req: &ChatRequest,
        content: &str,
        validator: &dyn SemanticValidator<T>,
    ) -> Result<(T, Value), ModelError> {
        let parsed = parse_json(content)?;
        if let Some(name) = &req.schema {
            let issues = self
                .schemas
                .validate(name, &parsed)
                .ok_or_else(|| ModelError::UnknownSchema(name.clone()))?;
            if !issues.is_empty() {
                return Err(ModelError::SchemaInvalid {
                    schema: name.clone(),
                    issues,
                });
            }
        }
        let value: T =
            serde_json::from_value(parsed.clone()).map_err(|e| ModelError::SchemaInvalid {
                schema: req.schema.clone().unwrap_or_default(),
                issues: vec![Issue::new("", e.to_string())],
            })?;
        let issues = validator.validate(&value);
        if !issues.is_empty() {
            return Err(ModelError::SemanticInvalid { issues });
        }
        Ok((value, parsed))
    }

    /// One streamed HTTP request (spec/02 §3).
    async fn stream_once(
        &self,
        body: &Value,
        role: &str,
        call_id: &CallId,
        events: &EventSink,
        cancel: &CancellationToken,
        call_started: Instant,
    ) -> Result<StreamOut, ModelError> {
        let url = format!(
            "{}/chat/completions",
            self.cfg.base_url.trim_end_matches('/')
        );
        let mut request = self
            .http
            .post(&url)
            .header("X-Qboot-Role", role)
            .header("X-Qboot-Call-Id", call_id.to_string())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(crate::schema::wire_json(body));
        if !self.cfg.api_key_env.is_empty()
            && let Ok(token) = std::env::var(&self.cfg.api_key_env)
        {
            request = request.bearer_auth(token);
        }

        let sent = Instant::now();
        let first_token_timeout = Duration::from_secs(self.cfg.first_token_timeout_s);
        let total_timeout = Duration::from_secs(self.cfg.timeout_s);
        let response = tokio::select! {
            () = cancel.cancelled() => return Err(ModelError::Cancelled),
            r = tokio::time::timeout(first_token_timeout, request.send()) => match r {
                Err(_) => return Err(ModelError::FirstTokenTimeout(first_token_timeout)),
                Ok(Err(e)) => return Err(ModelError::Unreachable { url, detail: e.to_string() }),
                Ok(Ok(resp)) => resp,
            },
        };
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(ModelError::Http {
                status: status.as_u16(),
                body: truncate_chars(&text, 500),
            });
        }

        let mut stream = response.bytes_stream();
        let mut sse = SseParser::default();
        let mut splitter = ThinkSplitter::default();
        let mut coalesce = Coalescer::new(call_id.clone());
        let mut out = StreamOut {
            content: String::new(),
            reasoning: String::new(),
            reasoning_mode: ReasoningMode::None,
            usage: None,
            first_token_ms: None,
            finish_reason: None,
        };
        let mut finished = false;

        while !finished {
            let remaining = total_timeout.saturating_sub(call_started.elapsed());
            let wait = match out.first_token_ms {
                None => first_token_timeout.saturating_sub(sent.elapsed()),
                Some(_) => self.policy.idle_timeout,
            }
            .min(remaining);
            let next = tokio::select! {
                // Dropping `stream` on return closes the connection.
                () = cancel.cancelled() => return Err(ModelError::Cancelled),
                r = tokio::time::timeout(wait, stream.next()) => r,
            };
            let bytes = match next {
                Err(_) if remaining <= wait => return Err(ModelError::Timeout(total_timeout)),
                Err(_) if out.first_token_ms.is_none() => {
                    return Err(ModelError::FirstTokenTimeout(first_token_timeout));
                }
                Err(_) => return Err(ModelError::IdleTimeout(self.policy.idle_timeout)),
                Ok(None) => break,
                Ok(Some(Err(e))) => return Err(ModelError::Stream(e.to_string())),
                Ok(Some(Ok(bytes))) => bytes,
            };
            for data in sse.feed(&bytes) {
                if data.trim() == "[DONE]" {
                    finished = true;
                    break;
                }
                let chunk: Value = serde_json::from_str(&data)
                    .map_err(|e| ModelError::Stream(format!("bad chunk: {e}")))?;
                if let Some(err) = chunk.get("error") {
                    return Err(ModelError::Stream(err.to_string()));
                }
                if let Some(u) = chunk.get("usage").filter(|u| !u.is_null()) {
                    out.usage = reported_usage(u);
                }
                let choice = &chunk["choices"][0];
                let delta = &choice["delta"];
                let separate = delta["reasoning_content"]
                    .as_str()
                    .or_else(|| delta["reasoning"].as_str())
                    .unwrap_or("");
                let mut segments = Vec::new();
                if !separate.is_empty() {
                    out.reasoning_mode = ReasoningMode::Separate;
                    segments.push(Segment {
                        text: separate.to_string(),
                        reasoning: true,
                    });
                }
                if let Some(text) = delta["content"].as_str() {
                    let inline = splitter.push(text);
                    if inline.iter().any(|s| s.reasoning)
                        && out.reasoning_mode == ReasoningMode::None
                    {
                        out.reasoning_mode = ReasoningMode::Inline;
                    }
                    segments.extend(inline);
                }
                for seg in segments {
                    if out.first_token_ms.is_none() && !seg.text.is_empty() {
                        out.first_token_ms = Some(sent.elapsed().as_millis() as u64);
                    }
                    if seg.reasoning {
                        out.reasoning.push_str(&seg.text);
                    } else {
                        out.content.push_str(&seg.text);
                    }
                    coalesce.push(events, seg);
                }
                if let Some(reason) = choice["finish_reason"].as_str() {
                    out.finish_reason = Some(reason.to_string());
                }
                if choice["finish_reason"].is_string() && out.usage.is_some() {
                    finished = true;
                }
            }
        }
        if let Some(data) = sse.finish()
            && data.trim() == "[DONE]"
        {
            finished = true;
        }
        if !finished && out.content.is_empty() && out.reasoning.is_empty() {
            return Err(ModelError::Stream("stream ended before any output".into()));
        }
        if !finished {
            return Err(ModelError::Stream("stream ended before [DONE]".into()));
        }
        for seg in splitter.finish() {
            if seg.reasoning {
                out.reasoning.push_str(&seg.text);
            } else {
                out.content.push_str(&seg.text);
            }
            coalesce.push(events, seg);
        }
        coalesce.flush(events);
        let before = out.reasoning.len();
        fix_orphan_close(&mut out.content, &mut out.reasoning);
        if out.reasoning.len() > before && out.reasoning_mode == ReasoningMode::None {
            out.reasoning_mode = ReasoningMode::Inline;
        }
        Ok(out)
    }

    /// One plain streamed call without validation or retries (capability probe).
    pub async fn chat_text(
        &self,
        role: &str,
        system: &str,
        user: &str,
        max_tokens: u32,
        response_format: Option<Value>,
        cancel: &CancellationToken,
    ) -> Result<TextChat, ModelError> {
        let mut body = json!({
            "model": self.cfg.name,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "temperature": 0.0,
            "max_tokens": max_tokens,
            "stream": true,
            "stream_options": {"include_usage": true},
        });
        if let Some(rf) = response_format {
            body["response_format"] = rf;
        }
        if let Value::Object(map) = &mut body {
            for (k, v) in &self.cfg.extra_body {
                map.insert(k.clone(), v.clone());
            }
        }
        let started = Instant::now();
        let out = self
            .stream_once(
                &body,
                role,
                &CallId::new(),
                &EventSink::none(),
                cancel,
                started,
            )
            .await?;
        Ok(TextChat {
            content: out.content,
            reasoning: out.reasoning,
            reasoning_mode: out.reasoning_mode,
            usage: out.usage,
            first_token_ms: out.first_token_ms,
            total_ms: started.elapsed().as_millis() as u64,
        })
    }

    /// GET a JSON document (probe and status polling).
    pub async fn get_json(&self, url: &str, timeout: Duration) -> Result<Value, ModelError> {
        let resp = tokio::time::timeout(timeout, self.http.get(url).send())
            .await
            .map_err(|_| ModelError::Timeout(timeout))?
            .map_err(|e| ModelError::Unreachable {
                url: url.to_string(),
                detail: e.to_string(),
            })?;
        let status = resp.status();
        if !status.is_success() {
            return Err(ModelError::Http {
                status: status.as_u16(),
                body: String::new(),
            });
        }
        resp.json::<Value>()
            .await
            .map_err(|e| ModelError::Stream(e.to_string()))
    }

    /// POST JSON and read JSON back (probe: `/tokenize`, `/api/show`).
    pub async fn post_json(
        &self,
        url: &str,
        body: &Value,
        timeout: Duration,
    ) -> Result<Value, ModelError> {
        let resp = tokio::time::timeout(timeout, self.http.post(url).json(body).send())
            .await
            .map_err(|_| ModelError::Timeout(timeout))?
            .map_err(|e| ModelError::Unreachable {
                url: url.to_string(),
                detail: e.to_string(),
            })?;
        let status = resp.status();
        if !status.is_success() {
            return Err(ModelError::Http {
                status: status.as_u16(),
                body: String::new(),
            });
        }
        resp.json::<Value>()
            .await
            .map_err(|e| ModelError::Stream(e.to_string()))
    }

    fn fail(&self, mut log: CallLog, started: Instant, e: ModelError) -> ModelError {
        log.status = if matches!(e, ModelError::Cancelled) {
            CallStatus::Cancelled
        } else {
            CallStatus::Failed
        };
        log.error_code = Some(e.code().to_string());
        log.total_ms = started.elapsed().as_millis() as u64;
        self.write_log(&log);
        e
    }

    fn write_log(&self, log: &CallLog) -> Option<PathBuf> {
        let dir = self.log_dir.as_ref()?;
        match log.write(dir) {
            Ok(path) => Some(path),
            Err(e) => {
                tracing::warn!("writing call log: {e}");
                None
            }
        }
    }

    /// Exact count via `/tokenize` when the server has it, else an estimate
    /// (spec/02 §7). Exact counts are cached by content hash.
    pub async fn count_tokens(&self, text: &str) -> TokenCount {
        if !self.caps.tokenize {
            return estimate(text);
        }
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        let key = h.finish();
        if let Some(&n) = self
            .token_cache
            .lock()
            .ok()
            .and_then(|c| c.get(&key).copied())
            .as_ref()
        {
            return TokenCount {
                tokens: n,
                exact: true,
            };
        }
        let url = format!("{}/tokenize", self.cfg.root_url());
        let result = self
            .http
            .post(&url)
            .json(&json!({"content": text}))
            .send()
            .await;
        let tokens = match result {
            Ok(resp) if resp.status().is_success() => resp
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v["tokens"].as_array().map(|a| a.len() as u32)),
            _ => None,
        };
        match tokens {
            Some(n) => {
                if let Ok(mut c) = self.token_cache.lock() {
                    c.insert(key, n);
                }
                TokenCount {
                    tokens: n,
                    exact: true,
                }
            }
            None => estimate(text),
        }
    }
}

fn reported_usage(value: &Value) -> Option<Usage> {
    Some(Usage {
        prompt_tokens: u32::try_from(value["prompt_tokens"].as_u64()?).ok()?,
        completion_tokens: u32::try_from(value["completion_tokens"].as_u64()?).ok()?,
        estimated: false,
    })
}

/// Emits token events at most every 33 ms per mode.
struct Coalescer {
    call_id: CallId,
    last: Instant,
    buf: String,
    reasoning: bool,
}

impl Coalescer {
    fn new(call_id: CallId) -> Coalescer {
        Coalescer {
            call_id,
            last: Instant::now(),
            buf: String::new(),
            reasoning: false,
        }
    }

    fn push(&mut self, events: &EventSink, seg: Segment) {
        if !self.buf.is_empty() && seg.reasoning != self.reasoning {
            self.flush(events);
        }
        self.reasoning = seg.reasoning;
        self.buf.push_str(&seg.text);
        if self.last.elapsed() >= TOKEN_EVENT_INTERVAL {
            self.flush(events);
        }
    }

    fn flush(&mut self, events: &EventSink) {
        if self.buf.is_empty() {
            return;
        }
        events.send(ModelEvent::Token {
            call_id: self.call_id.clone(),
            text: std::mem::take(&mut self.buf),
            in_reasoning: self.reasoning,
        });
        self.last = Instant::now();
    }
}

fn attempt_log(
    attempt: u8,
    request: Value,
    out: Option<(&StreamOut, Option<Usage>)>,
    error: Option<&ModelError>,
    started: Instant,
) -> AttemptLog {
    let issues = match error {
        Some(ModelError::SchemaInvalid { issues, .. } | ModelError::SemanticInvalid { issues }) => {
            issues.clone()
        }
        _ => Vec::new(),
    };
    AttemptLog {
        attempt,
        request,
        raw: out.map(|(o, _)| o.content.clone()).unwrap_or_default(),
        reasoning: out.map(|(o, _)| o.reasoning.clone()).unwrap_or_default(),
        error_code: error.map(|e| e.code().to_string()),
        error: error.map(ToString::to_string),
        issues,
        first_token_ms: out.and_then(|(o, _)| o.first_token_ms),
        total_ms: started.elapsed().as_millis() as u64,
        usage: out.and_then(|(_, u)| u),
    }
}

/// The output stopped at `max_tokens` with no usable answer, and reasoning took
/// most of the allowance: retrying with the same limit cannot help.
fn reasoning_exhausted(out: &StreamOut, max_tokens: u32) -> Option<ModelError> {
    let stopped_at_limit = out.finish_reason.as_deref() == Some("length")
        || out.usage.is_some_and(|u| u.completion_tokens >= max_tokens);
    let reasoning = estimate(&out.reasoning).tokens;
    let answer = estimate(&out.content).tokens;
    (stopped_at_limit && reasoning > 0 && reasoning >= answer)
        .then_some(ModelError::ReasoningExhausted { max_tokens })
}

/// The corrective user message (spec/02 §5).
pub fn retry_message(lines: &[String]) -> String {
    let mut text = String::from("Your previous output was rejected.\nErrors:\n");
    for line in lines {
        text.push_str("- ");
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("Return the corrected JSON object only.");
    text
}

fn truncate_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

fn now_rfc3339() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_message_format() {
        assert_eq!(
            retry_message(&["/questions/2/options: too many items".into()]),
            "Your previous output was rejected.\nErrors:\n- /questions/2/options: too many items\nReturn the corrected JSON object only."
        );
    }

    #[test]
    fn truncates_by_chars() {
        assert_eq!(truncate_chars("héllo", 2), "hé");
        assert_eq!(truncate_chars("hi", 10), "hi");
    }
}
