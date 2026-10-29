//! `[model]` settings (spec/11 §2). Loading and precedence arrive in M2; this is
//! the shape the client needs, with the spec defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ServerProfile {
    /// Doctor detects the server (decision D4).
    #[default]
    Auto,
    Ollama,
    LlamaCpp,
    Mlx,
    Generic,
}

impl ServerProfile {
    pub const ALL: [ServerProfile; 5] = [
        ServerProfile::Auto,
        ServerProfile::Ollama,
        ServerProfile::LlamaCpp,
        ServerProfile::Mlx,
        ServerProfile::Generic,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ServerProfile::Auto => "auto",
            ServerProfile::Ollama => "ollama",
            ServerProfile::LlamaCpp => "llama-cpp",
            ServerProfile::Mlx => "mlx",
            ServerProfile::Generic => "generic",
        }
    }

    pub fn parse(s: &str) -> Option<ServerProfile> {
        ServerProfile::ALL.into_iter().find(|p| p.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            ServerProfile::Auto => "Detect automatically",
            ServerProfile::Ollama => "Ollama",
            ServerProfile::LlamaCpp => "llama.cpp server",
            ServerProfile::Mlx => "MLX server",
            ServerProfile::Generic => "Other OpenAI-compatible server",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelConfig {
    pub server: ServerProfile,
    pub base_url: String,
    pub name: String,
    /// Name of an environment variable holding a bearer token; empty = none.
    pub api_key_env: String,
    pub context_tokens: u32,
    pub budget_ratio: f32,
    pub top_p: f32,
    pub timeout_s: u64,
    pub first_token_timeout_s: u64,
    pub max_retries: u8,
    /// Per-role temperature overrides.
    pub temperature: BTreeMap<String, f32>,
    /// Merged into every request body (e.g. chat-template switches).
    pub extra_body: serde_json::Map<String, serde_json::Value>,
}

impl Default for ModelConfig {
    fn default() -> Self {
        ModelConfig {
            server: ServerProfile::Auto,
            base_url: "http://127.0.0.1:11434/v1".into(),
            name: "qwen".into(),
            api_key_env: String::new(),
            context_tokens: 32_768,
            budget_ratio: 0.6,
            top_p: 0.9,
            timeout_s: 600,
            first_token_timeout_s: 120,
            max_retries: 2,
            temperature: BTreeMap::new(),
            extra_body: serde_json::Map::new(),
        }
    }
}

impl ModelConfig {
    /// The server root (base URL without a trailing `/v1`), for `/tokenize`.
    pub fn root_url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        base.strip_suffix("/v1").unwrap_or(base).to_string()
    }

    /// `floor(context_tokens × budget_ratio) − max_tokens` (spec/02 §6).
    pub fn prompt_budget(&self, max_tokens: u32) -> u32 {
        let total = (self.context_tokens as f32 * self.budget_ratio).floor() as u32;
        total.saturating_sub(max_tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_round_trip() {
        for p in ServerProfile::ALL {
            assert_eq!(ServerProfile::parse(p.as_str()), Some(p));
        }
        assert_eq!(ServerProfile::default(), ServerProfile::Auto);
    }

    #[test]
    fn root_url_strips_v1() {
        let mut c = ModelConfig::default();
        assert_eq!(c.root_url(), "http://127.0.0.1:11434");
        c.base_url = "http://h:1/v1/".into();
        assert_eq!(c.root_url(), "http://h:1");
        c.base_url = "http://h:1/api".into();
        assert_eq!(c.root_url(), "http://h:1/api");
    }

    #[test]
    fn budget_matches_spec() {
        let c = ModelConfig::default();
        // floor(32768 × 0.6) − 4096
        assert_eq!(c.prompt_budget(4096), 19_660 - 4096);
    }
}
