//! Where Doctor's results live (spec/11 §1, spec/02 §8): `.qboot/capabilities.toml`
//! inside a project (M3), `~/.config/qboot/capabilities/<host>-<port>-<model>.toml`
//! outside one.

use std::fs;
use std::path::{Path, PathBuf};

use qboot_model::{Capabilities, ModelConfig};

/// The file name for a server + model outside a project. Characters that are not
/// safe in file names become `_`.
pub fn file_name(cfg: &ModelConfig) -> String {
    let rest = cfg
        .base_url
        .split_once("://")
        .map_or(cfg.base_url.as_str(), |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or(rest);
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (h, p.to_string()),
        _ => (
            authority,
            if cfg.base_url.starts_with("https") {
                "443"
            } else {
                "80"
            }
            .to_string(),
        ),
    };
    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    format!("{}-{}-{}.toml", safe(host), port, safe(&cfg.name))
}

pub fn user_path(config_dir: &Path, cfg: &ModelConfig) -> PathBuf {
    config_dir.join("capabilities").join(file_name(cfg))
}

/// `None` when missing or unreadable; the client then uses profile defaults.
pub fn load(path: &Path) -> Option<Capabilities> {
    let text = fs::read_to_string(path).ok()?;
    toml::from_str(&text).ok()
}

pub fn save(path: &Path, caps: &Capabilities) -> std::io::Result<()> {
    let body = toml::to_string(caps).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(
        &tmp,
        format!("# written by qboot Doctor; read by the model client\n{body}"),
    )?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qboot_model::ServerProfile;

    #[test]
    fn names_by_host_port_model() {
        let cfg = ModelConfig {
            name: "qwen3.8:27b".into(),
            ..ModelConfig::default()
        };
        assert_eq!(file_name(&cfg), "127.0.0.1-11434-qwen3.8_27b.toml");
        let remote = ModelConfig {
            base_url: "https://models.example/v1".into(),
            name: "q/x".into(),
            ..ModelConfig::default()
        };
        assert_eq!(file_name(&remote), "models.example-443-q_x.toml");
    }

    #[test]
    fn round_trips() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = user_path(dir.path(), &ModelConfig::default());
        let mut caps = Capabilities::for_profile(ServerProfile::Ollama);
        caps.context_served = Some(32768);
        caps.tokens_per_second = Some(12.5);
        save(&path, &caps).expect("save");
        assert_eq!(load(&path), Some(caps));
        assert_eq!(load(&dir.path().join("missing.toml")), None);
    }
}
