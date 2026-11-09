//! Typed errors with stable codes (spec/01 §4).

use std::time::Duration;

use crate::validate::Issue;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(
        "the complete request needs {tokens} input tokens but this task allows {budget}; split the task or its review unit"
    )]
    InputBudget { tokens: u32, budget: u32 },
    #[error(
        "the server did not report a valid input-token count; this bounded task cannot be accepted without measured usage"
    )]
    InputUsageUnavailable,
    #[error("model server unreachable at {url}: {detail}")]
    Unreachable { url: String, detail: String },
    #[error("model server returned HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("no first token within {0:?}")]
    FirstTokenTimeout(Duration),
    #[error("call exceeded {0:?}")]
    Timeout(Duration),
    #[error("no data from the server for {0:?}")]
    IdleTimeout(Duration),
    #[error("stream ended unexpectedly: {0}")]
    Stream(String),
    #[error("call cancelled")]
    Cancelled,
    #[error("no JSON object in the model output")]
    NoJson,
    #[error("invalid JSON at line {line}, column {column}: {message}")]
    JsonParse {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("output does not match schema `{schema}`")]
    SchemaInvalid { schema: String, issues: Vec<Issue> },
    #[error("output failed semantic checks")]
    SemanticInvalid { issues: Vec<Issue> },
    #[error(
        "the model hit its {max_tokens}-token output limit before completing a usable answer; reasoning used much of that allowance. Try a smaller question batch, a supported lower reasoning setting in [model.extra_body], or a larger role output allowance"
    )]
    ReasoningExhausted { max_tokens: u32 },
    #[error(
        "[model.extra_body] cannot replace qboot request field `{0}`; remove it so the bound prompt, model, schema and output limits remain intact"
    )]
    ReservedField(String),
    #[error("generation view `{view}` requires canonical schema `{expected}`, received {actual:?}")]
    SchemaViewMismatch {
        view: &'static str,
        expected: &'static str,
        actual: Option<String>,
    },
    #[error("unknown schema `{0}`")]
    UnknownSchema(String),
    #[error("model output still invalid after {attempts} attempts: {last}")]
    Exhausted { attempts: u8, last: Box<ModelError> },
}

impl ModelError {
    /// Stable code for logs, IPC and the UI.
    pub fn code(&self) -> &'static str {
        match self {
            ModelError::InputBudget { .. } => "model.input_budget",
            ModelError::InputUsageUnavailable => "model.input_usage_unavailable",
            ModelError::Unreachable { .. } => "model.unreachable",
            ModelError::Http { .. } => "model.http",
            ModelError::FirstTokenTimeout(_) => "model.timeout_first_token",
            ModelError::Timeout(_) => "model.timeout",
            ModelError::IdleTimeout(_) => "model.timeout_idle",
            ModelError::Stream(_) => "model.stream",
            ModelError::Cancelled => "model.cancelled",
            ModelError::NoJson => "model.no_json",
            ModelError::JsonParse { .. } => "model.json_parse",
            ModelError::SchemaInvalid { .. } => "model.schema_invalid",
            ModelError::SemanticInvalid { .. } => "model.semantic_invalid",
            ModelError::ReasoningExhausted { .. } => "model.reasoning_exhausted",
            ModelError::ReservedField(_) => "model.reserved_field",
            ModelError::UnknownSchema(_) => "model.schema_unknown",
            ModelError::SchemaViewMismatch { .. } => "model.schema_view_mismatch",
            ModelError::Exhausted { .. } => "model.exhausted",
        }
    }

    /// Output problems that a corrective retry can fix (spec/02 §4–5).
    pub fn is_output_error(&self) -> bool {
        matches!(
            self,
            ModelError::NoJson
                | ModelError::JsonParse { .. }
                | ModelError::SchemaInvalid { .. }
                | ModelError::SemanticInvalid { .. }
        )
    }

    /// Lines for the retry message: `<path>: <message>`.
    pub fn retry_lines(&self) -> Vec<String> {
        match self {
            ModelError::SchemaInvalid { issues, .. } | ModelError::SemanticInvalid { issues } => {
                issues.iter().map(Issue::line).collect()
            }
            ModelError::JsonParse {
                line,
                column,
                message,
            } => vec![format!("line {line}, column {column}: {message}")],
            ModelError::NoJson => vec!["/: no JSON object found".into()],
            other => vec![other.to_string()],
        }
    }
}
