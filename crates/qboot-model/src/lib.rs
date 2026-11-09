//! OpenAI-compatible client for local model servers (spec/02).
//!
//! Every call is stateless: one system message and one user message assembled
//! from files by the caller. Output is JSON, extracted, schema-validated and
//! semantically validated here; retries are new requests (spec/02 §5).

pub mod calllog;
pub mod capabilities;
pub mod client;
pub mod config;
pub mod error;
pub mod events;
pub mod extract;
pub mod probe;
pub mod schema;
pub mod schema_view;
pub mod sse;
pub mod think;
pub mod tokens;
pub mod validate;

pub use capabilities::{Capabilities, ReasoningMode, StructuredOutput};
pub use client::{
    AttemptBudget, CallId, CallLimits, ChatRequest, ChatResult, Client, RetryPolicy,
    SchemaViewCall, TextChat, Usage,
};
pub use config::{ModelConfig, ServerProfile};
pub use error::ModelError;
pub use events::{EventSink, ModelEvent};
pub use schema::{SchemaError, SchemaStore};
pub use schema_view::SchemaView;
pub use tokens::TokenCount;
pub use validate::{Issue, NoValidation, SemanticValidator};
