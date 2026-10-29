//! Doctor (spec/02 §8, spec/09 §5.3) and the model status shown in the header
//! pill (spec/09 §3.4). Front ends call these; they never talk to the server
//! themselves.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use qboot_model::probe::{self, Check, CheckId, CheckStatus, ProbeReport};
use qboot_model::{Capabilities, Client, ModelConfig, RetryPolicy, SchemaStore, ServerProfile};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::capabilities;
use crate::config::SettingValue;

/// A settings change that fixes a failed check with one click.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SettingChange {
    pub key: String,
    pub value: SettingValue,
    /// Button text, e.g. `Use qwen3.8:27b`.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DoctorCheck {
    pub id: CheckId,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
    pub fix: Option<String>,
    pub elapsed_ms: u32,
    pub apply: Option<SettingChange>,
}

impl DoctorCheck {
    fn from_check(c: &Check) -> DoctorCheck {
        DoctorCheck {
            id: c.id,
            title: c.id.title().into(),
            status: c.status,
            detail: c.detail.clone(),
            fix: c.fix.clone(),
            elapsed_ms: u32::try_from(c.elapsed_ms).unwrap_or(u32::MAX),
            apply: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
    pub passed: bool,
    /// Server label, e.g. `Ollama`.
    pub server: String,
    pub server_version: Option<String>,
    pub models: Vec<String>,
    /// Where the results were written; `None` when writing failed.
    pub capabilities_path: Option<String>,
}

/// Run every probe, reporting each check as it starts and finishes, and record
/// the capabilities in `caps_path`.
pub async fn run(
    cfg: &ModelConfig,
    caps_path: &Path,
    schemas: Arc<SchemaStore>,
    policy: RetryPolicy,
    progress: &(dyn Fn(DoctorCheck) + Send + Sync),
    cancel: CancellationToken,
) -> DoctorReport {
    let report = probe::probe(
        cfg,
        schemas,
        policy,
        &|c: &Check| progress(DoctorCheck::from_check(c)),
        cancel.clone(),
    )
    .await;
    let written = if cancel.is_cancelled() {
        None
    } else {
        match capabilities::save(caps_path, &report.capabilities) {
            Ok(()) => Some(caps_path.display().to_string()),
            Err(e) => {
                tracing::warn!("writing {}: {e}", caps_path.display());
                None
            }
        }
    };
    summarise(cfg, &report, written)
}

fn summarise(cfg: &ModelConfig, report: &ProbeReport, written: Option<String>) -> DoctorReport {
    let checks = report
        .checks
        .iter()
        .map(|c| {
            let mut d = DoctorCheck::from_check(c);
            d.apply = one_click_fix(cfg, report, c);
            d
        })
        .collect();
    DoctorReport {
        checks,
        passed: report.passed(),
        server: report.capabilities.server.label().into(),
        server_version: report.server_version.clone(),
        models: report.models.clone(),
        capabilities_path: written,
    }
}

/// The settings change that fixes a failure, when there is exactly one obvious
/// one: pick a listed model, or use the context the server really serves.
fn one_click_fix(cfg: &ModelConfig, report: &ProbeReport, c: &Check) -> Option<SettingChange> {
    if c.status != CheckStatus::Fail {
        return None;
    }
    match c.id {
        CheckId::Model => {
            let pick = report
                .models
                .iter()
                .find(|m| m.to_lowercase().contains("qwen"))
                .or(report.models.first())?;
            Some(SettingChange {
                key: "model.name".into(),
                value: SettingValue::Text(pick.clone()),
                label: format!("Use {pick}"),
            })
        }
        CheckId::Context => {
            let served = report.capabilities.context_served?;
            (served >= 2048 && served < cfg.context_tokens).then(|| SettingChange {
                key: "model.context_tokens".into(),
                value: SettingValue::Number(f64::from(served)),
                label: format!("Use {}", probe::thousands(served)),
            })
        }
        _ => None,
    }
}

// ── header pill ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Health {
    /// Not polled yet.
    Unknown,
    Online,
    Offline,
    /// A model call or Doctor is running.
    Busy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ModelStatus {
    pub health: Health,
    pub name: String,
    pub base_url: String,
    pub context_tokens: u32,
    /// From the last Doctor run, when there is one.
    pub tokens_per_second: Option<f32>,
    /// One line for the tooltip: why it is offline, or where it is.
    pub detail: String,
}

impl ModelStatus {
    pub fn unknown(cfg: &ModelConfig) -> ModelStatus {
        ModelStatus {
            health: Health::Unknown,
            name: cfg.name.clone(),
            base_url: cfg.base_url.clone(),
            context_tokens: cfg.context_tokens,
            tokens_per_second: None,
            detail: "checking…".into(),
        }
    }
}

/// How often the app polls while idle (spec/12 M2).
pub const POLL_INTERVAL: Duration = Duration::from_secs(15);
const POLL_TIMEOUT: Duration = Duration::from_secs(5);

/// `GET {base}/models`: online when the server answers and lists the model.
pub async fn poll(cfg: &ModelConfig, caps_path: Option<&Path>) -> ModelStatus {
    let caps = caps_path.and_then(capabilities::load);
    let mut status = ModelStatus {
        tokens_per_second: caps.as_ref().and_then(|c| c.tokens_per_second),
        ..ModelStatus::unknown(cfg)
    };
    let client = match Client::new(
        cfg.clone(),
        Capabilities::for_profile(ServerProfile::Generic),
        Arc::new(SchemaStore::empty()),
    ) {
        Ok(c) => c,
        Err(e) => {
            status.health = Health::Offline;
            status.detail = e.to_string();
            return status;
        }
    };
    let url = format!("{}/models", cfg.base_url.trim_end_matches('/'));
    match client.get_json(&url, POLL_TIMEOUT).await {
        Ok(v) => {
            let listed = v["data"].as_array().is_some_and(|a| {
                a.iter()
                    .any(|m| m["id"].as_str() == Some(cfg.name.as_str()))
            });
            if listed {
                status.health = Health::Online;
                status.detail = format!("{} at {}", cfg.name, cfg.base_url);
            } else {
                status.health = Health::Offline;
                status.detail = format!("the server does not list \"{}\" — run Doctor", cfg.name);
            }
        }
        Err(_) => {
            status.health = Health::Offline;
            status.detail = format!("no server at {} — run Doctor", cfg.base_url);
        }
    }
    status
}

/// Models the server lists (`GET {base}/models`); empty when unreachable.
pub async fn listed_models(cfg: &ModelConfig) -> Vec<String> {
    let Ok(client) = Client::new(
        cfg.clone(),
        Capabilities::for_profile(ServerProfile::Generic),
        Arc::new(SchemaStore::empty()),
    ) else {
        return Vec::new();
    };
    let url = format!("{}/models", cfg.base_url.trim_end_matches('/'));
    client
        .get_json(&url, POLL_TIMEOUT)
        .await
        .ok()
        .and_then(|v| {
            v["data"].as_array().map(|a| {
                a.iter()
                    .filter_map(|m| m["id"].as_str().map(str::to_string))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// Where Doctor writes for this model outside a project (projects: M3).
pub fn caps_path(config_dir: &Path, cfg: &ModelConfig) -> PathBuf {
    capabilities::user_path(config_dir, cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use qboot_testkit::mock::{MockProfile, MockServer};

    const MODEL: &str = "qwen3.8:27b";
    use std::sync::Mutex;

    fn cfg(server: &MockServer, name: &str, context: u32) -> ModelConfig {
        ModelConfig {
            base_url: server.base_url(),
            name: name.into(),
            context_tokens: context,
            ..ModelConfig::default()
        }
    }

    fn fast() -> RetryPolicy {
        RetryPolicy {
            transport_backoff: vec![],
            rate_limit_backoff: Duration::from_millis(10),
            connect_timeout: Duration::from_secs(2),
            idle_timeout: Duration::from_secs(10),
        }
    }

    async fn doctor(cfg: &ModelConfig, dir: &Path) -> (DoctorReport, Vec<DoctorCheck>) {
        let seen = Mutex::new(Vec::new());
        let schemas = Arc::new(SchemaStore::builtin().expect("schemas"));
        let report = run(
            cfg,
            &caps_path(dir, cfg),
            schemas,
            fast(),
            &|c| seen.lock().expect("lock").push(c),
            CancellationToken::new(),
        )
        .await;
        (report, seen.into_inner().expect("lock"))
    }

    #[tokio::test]
    async fn all_pass_writes_capabilities_and_streams_progress() {
        let server = MockServer::start_profile(MockProfile::ollama(32_768))
            .await
            .expect("mock");
        let dir = tempfile::tempdir().expect("tempdir");
        let c = cfg(&server, MODEL, 8192);
        let (report, seen) = doctor(&c, dir.path()).await;
        assert!(report.passed, "{report:#?}");
        assert_eq!(report.server, "Ollama");
        assert!(seen.iter().any(|c| c.status == CheckStatus::Running));
        assert!(report.checks.iter().all(|c| c.apply.is_none()));
        let saved = capabilities::load(&caps_path(dir.path(), &c)).expect("saved");
        assert_eq!(saved.server, ServerProfile::Ollama);
        assert_eq!(
            report.capabilities_path,
            Some(caps_path(dir.path(), &c).display().to_string())
        );
    }

    #[tokio::test]
    async fn unlisted_model_offers_a_listed_qwen() {
        let server = MockServer::start_profile(MockProfile::ollama(32_768))
            .await
            .expect("mock");
        let dir = tempfile::tempdir().expect("tempdir");
        let (report, _) = doctor(&cfg(&server, "qwen", 8192), dir.path()).await;
        let model = report
            .checks
            .iter()
            .find(|c| c.id == CheckId::Model)
            .expect("model");
        assert_eq!(model.status, CheckStatus::Fail);
        let apply = model.apply.clone().expect("one-click fix");
        assert_eq!(apply.key, "model.name");
        assert_eq!(apply.value, SettingValue::Text(MODEL.into()));
    }

    #[tokio::test]
    async fn context_shortfall_offers_the_served_value() {
        let server = MockServer::start_profile(MockProfile::ollama(32_768))
            .await
            .expect("mock");
        let dir = tempfile::tempdir().expect("tempdir");
        let (report, _) = doctor(&cfg(&server, MODEL, 65_536), dir.path()).await;
        let ctx = report
            .checks
            .iter()
            .find(|c| c.id == CheckId::Context)
            .expect("ctx");
        assert_eq!(ctx.status, CheckStatus::Fail);
        assert_eq!(
            ctx.apply,
            Some(SettingChange {
                key: "model.context_tokens".into(),
                value: SettingValue::Number(32_768.0),
                label: "Use 32,768".into(),
            })
        );
    }

    #[tokio::test]
    async fn poll_reports_online_offline_and_unlisted() {
        let server = MockServer::start_profile(MockProfile::ollama(32_768))
            .await
            .expect("mock");
        let online = poll(&cfg(&server, MODEL, 8192), None).await;
        assert_eq!(online.health, Health::Online);
        let unlisted = poll(&cfg(&server, "nope", 8192), None).await;
        assert_eq!(unlisted.health, Health::Offline);
        assert!(
            unlisted.detail.contains("does not list"),
            "{}",
            unlisted.detail
        );
        let url = server.base_url();
        drop(server);
        let gone = ModelConfig {
            base_url: url,
            ..ModelConfig::default()
        };
        let offline = poll(&gone, None).await;
        assert_eq!(offline.health, Health::Offline);
    }
}
