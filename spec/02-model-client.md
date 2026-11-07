# 02 — Model client (`qboot-model`)

## 1. How qboot talks to the model

The model runs in a separate local server process that the user starts. qboot is an
HTTP client of that server's OpenAI-compatible Chat Completions endpoint. qboot never
loads model weights.

Supported server profiles (`[model].server` in `qboot.toml`; default `auto`: Doctor
detects the server, decision D4):

| Profile | Typical base URL | Structured output | Token count endpoint | Served context |
| --- | --- | --- | --- | --- |
| `ollama` (default) | `http://127.0.0.1:11434/v1` | `response_format` with `json_schema` (verified 2026-10-26) | none; estimate | `GET {root}/api/ps` → `context_length` of the loaded model |
| `llama-cpp` | `http://127.0.0.1:8080/v1` | `response_format` with `json_schema` | `POST /tokenize` (server root, not `/v1`) | recall test (§8 step 5) |
| `mlx` | `http://127.0.0.1:8080/v1` | assume none; prompt-only | none; estimate | not verifiable |
| `generic` | any | probe decides | none; estimate | not verifiable |

Detection (`auto`): `GET {root}/api/version` answers → Ollama; `GET {root}/props` answers
with `default_generation_settings` → llama.cpp; otherwise generic.

Capability claims in this table are defaults only. Doctor probes the real
server and records what actually works in `.qboot/capabilities.toml`; the client uses
the recorded capabilities, never the table.

## 2. Request

```json
POST {base_url}/chat/completions
Authorization: Bearer <token>            (only if configured)
{
  "model": "<[model].name>",
  "messages": [
    {"role": "system", "content": "<role prompt from .qboot/prompts/<role>.md>"},
    {"role": "user",   "content": "<assembled context, see §6>"}
  ],
  "temperature": <per role>,
  "top_p": <[model].top_p, default 0.9>,
  "max_tokens": <per role, default 4096>,
  "stream": true,
  "response_format": {"type": "json_schema",
                      "json_schema": {"name": "<schema name>", "strict": true, "schema": {...}}}
}
```

- `response_format` is sent only if `capabilities.structured_output = "native"`.
  Otherwise the schema is appended to the user message under a heading
  `## Output format` with the instruction to output a single JSON object and nothing
  else (`prompt-only` mode).
- Extra server-specific fields come from `[model.extra_body]` (a TOML table merged
  into the JSON body). This is how the user passes e.g. chat-template switches for
  Qwen thinking mode. qboot itself does not hard-code any. Extras cannot replace
  framework request fields `model`, `messages`, `max_tokens`,
  `max_completion_tokens`, `response_format`, `stream`, `stream_options` or `n`.
  Reject these configurations before a request; otherwise the assembled prompt,
  schema, model identity and declared output allowance could be bypassed.
- Every request has a `call_id` (ULID) and a `role` used for logging.

## 3. Streaming

- Parse SSE `data:` lines; stop at `data: [DONE]`. Concatenate `choices[0].delta.content`.
- Some servers stream reasoning separately (`delta.reasoning_content`). Treat it as
  reasoning text.
- Inline reasoning: text between `<think>` and `</think>` in content is reasoning.
  Handle tags split across chunks (streaming state machine). Reasoning is emitted as
  `ModelToken { in_reasoning: true }`, logged, and never parsed as output.
- Emit `ModelToken` events at most every 33 ms (coalesce) to keep the UI smooth.
- Read `usage` from the final chunk if present; otherwise compute tokens/second from
  an estimate (§7).
- Timeouts: connect 5 s; first token `[model].first_token_timeout_s` (default 120);
  total `[model].timeout_s` (default 600). Idle gap between chunks > 60 s → timeout.
- Cancellation: a `CancellationToken` aborts the request immediately; the call log is
  written with `status = "cancelled"`.

## 4. Output extraction and validation

1. Strip reasoning (§3).
2. Trim. If the text starts with a fenced block (```` ```json ````), take its body.
3. Else take the substring from the first `{` to the matching final `}` (brace
   matching that respects JSON strings). If none, error `model.no_json`.
4. Parse with `serde_json`. Error → `model.json_parse` with line/column.
5. Validate against the role's schema (`jsonschema`). Error → `model.schema_invalid`
   with up to 10 instance paths and messages.
6. Run the role's semantic validator (Rust code, per role; e.g. IDs referenced exist,
   batch size ≤ configured, wireframe lines ≤ 78 columns). Error → `model.semantic_invalid`.

## 5. Retries (gate G1)

- On any error in §4, retry up to `[model].max_retries` (default 2).
- A retry is a **new** stateless request: same messages plus one extra user message:

  ```
  Your previous output was rejected.
  Errors:
  - <path>: <message>
  ...
  Return the corrected JSON object only.
  ```

  The previous invalid output is included in an assistant message before it, truncated
  to 4,000 characters.
- Transport errors (connection refused, 5xx) retry with backoff 1 s, 3 s; 4xx do not
  retry (except 429: backoff 5 s).
- After the last retry, the call fails with `model.exhausted`; the raw outputs are kept
  in the call log, and the app offers "View raw output" and "Retry".

## 6. Context assembly (gate G2)

The `ContextAssembler` (in `qboot-core`) builds the user message from **slots**. Each
role declares its slots in the prompt file front matter (`spec/08-prompts/README.md`).

```
# Context
## <slot title>            (one section per slot, in declared order)
<slot content>
...
# Task
<role task text with parameters filled>
```

Rules:

- Slot content comes only from files (or values derived from files, like a coverage
  summary). No in-memory conversation.
- Each slot has `priority` (1 = must keep) and an optional `truncate` strategy
  (`tail`, `head`, `summary-line-per-item`). Never truncate priority-1 slots.
- Budget = `floor(context_tokens × budget_ratio) − max_tokens`. If the assembled
  prompt (system + user) exceeds the budget after truncating optional slots, the call
  is refused before sending, with `context.over_budget` naming each slot and its
  token size, largest first.
- The assembled prompt is saved in the call log exactly as sent.

## 7. Token estimation

- If capability `tokenize = true` (llama.cpp), count with `POST {root}/tokenize`
  (cache by content hash).
- Else estimate: `ceil(chars / 3.2)` for prose, `ceil(chars / 2.6)` for JSON/code
  blocks. Show estimates in the UI with a `~` prefix.

## 8. Capability probe (`doctor`)

Run in order, each with a 30 s timeout, results to `.qboot/capabilities.toml`:

0. Detect the server profile (§1) when `server = "auto"`; when a profile is configured
   and the server looks like another one, warn.
1. `GET {base}/models` → server reachable, model name listed (warn if not listed).
2. Tiny chat call → latency to first token, tokens/s.
3. Structured output: send `response_format` with a 2-field schema; pass if the
   response parses and validates. Record `structured_output = native | prompt-only`.
4. Reasoning: detect `<think>` or `reasoning_content` in the tiny call. Record
   `reasoning = inline | separate | none`.
5. Context. Ollama: after step 2 the model is loaded; read `context_length` for it from
   `GET {root}/api/ps` (the context Ollama actually serves, which can differ from its
   configuration). Pass if it is ≥ `[model].context_tokens`; fail otherwise with the
   fix (lower `context_tokens` to the served value, or restart Ollama with a larger
   `OLLAMA_CONTEXT_LENGTH`). llama.cpp: if `tokenize` works, build a prompt of
   `0.8 × context_tokens` tokens containing a random 8-character code at the very
   start; ask the model to repeat the code. Pass if it does. Other servers: record
   `context_verified = false` and warn that some runners silently truncate.
6. `tokenize` endpoint availability.

```toml
# .qboot/capabilities.toml (written by doctor; read by the client)
probed_at = "2026-10-26T09:14:02Z"
server = "ollama"                 # detected profile
model_listed = true
structured_output = "native"
reasoning = "inline"
tokenize = true
context_tokens_configured = 32768
context_served = 32768            # Ollama /api/ps; absent when not readable
context_verified = true
first_token_ms = 640
tokens_per_second = 38.5
```

## 9. Client API

```rust
pub struct ChatRequest { pub role: Role, pub system: String, pub user: String,
                         pub schema: Option<SchemaRef>, pub temperature: f32,
                         pub max_tokens: u32 }
pub struct ChatResult<T> { pub value: T, pub raw: String, pub reasoning: String,
                           pub usage: Usage, pub attempts: u8, pub call_id: CallId }

impl Client {
    pub async fn chat_json<T: DeserializeOwned>(&self, req: ChatRequest,
        validator: &dyn SemanticValidator<T>, events: &EventSink,
        cancel: CancellationToken) -> Result<ChatResult<T>, ModelError>;
    pub async fn probe(&self, cfg: &ModelConfig) -> Result<Capabilities, ModelError>;
    pub async fn count_tokens(&self, text: &str) -> TokenCount; // exact or estimate
}
```
