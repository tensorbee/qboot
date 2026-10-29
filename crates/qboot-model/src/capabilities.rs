//! What the server actually supports (spec/02 §1, §8). Doctor (M2) probes and
//! records these in `.qboot/capabilities.toml`; until then, profile defaults.

use serde::{Deserialize, Serialize};

use crate::config::ServerProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StructuredOutput {
    /// `response_format` with a JSON schema.
    Native,
    /// Schema appended to the user message.
    PromptOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasoningMode {
    Inline,
    Separate,
    None,
}

/// What the server can do, as recorded by Doctor in `capabilities.toml`
/// (spec/02 §8). The client uses these, never the profile table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    /// The detected (or configured) server profile.
    #[serde(default)]
    pub server: ServerProfile,
    pub structured_output: StructuredOutput,
    pub reasoning: ReasoningMode,
    pub tokenize: bool,
    /// Schemas the server rejected; always sent prompt-only (spec/05 README).
    #[serde(default)]
    pub schema_overrides: Vec<String>,
    #[serde(default)]
    pub probed_at: Option<String>,
    #[serde(default)]
    pub model_listed: bool,
    #[serde(default)]
    pub context_tokens_configured: u32,
    /// The context the server actually serves, when it can be read (Ollama).
    #[serde(default)]
    pub context_served: Option<u32>,
    #[serde(default)]
    pub context_verified: bool,
    #[serde(default)]
    pub first_token_ms: Option<u64>,
    #[serde(default)]
    pub tokens_per_second: Option<f32>,
}

impl Capabilities {
    /// Defaults per profile (spec/02 §1). Claims only; Doctor replaces them.
    pub fn for_profile(profile: ServerProfile) -> Capabilities {
        let (structured_output, tokenize) = match profile {
            ServerProfile::LlamaCpp => (StructuredOutput::Native, true),
            ServerProfile::Ollama | ServerProfile::Auto => (StructuredOutput::Native, false),
            ServerProfile::Mlx | ServerProfile::Generic => (StructuredOutput::PromptOnly, false),
        };
        let reasoning = match profile {
            ServerProfile::Ollama | ServerProfile::Auto => ReasoningMode::Separate,
            _ => ReasoningMode::Inline,
        };
        Capabilities {
            server: profile,
            structured_output,
            reasoning,
            tokenize,
            schema_overrides: Vec::new(),
            probed_at: None,
            model_listed: false,
            context_tokens_configured: 0,
            context_served: None,
            context_verified: false,
            first_token_ms: None,
            tokens_per_second: None,
        }
    }

    pub fn native_for(&self, schema: &str) -> bool {
        self.structured_output == StructuredOutput::Native
            && !self.schema_overrides.iter().any(|s| s == schema)
    }
}
