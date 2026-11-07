//! `.qboot/state.toml` (spec/03 §8).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;
use crate::formats::stores::Extra;
use crate::snapshot::{Layer, LayerState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Override {
    pub gate: String,
    pub at: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerRecord {
    pub state: LayerState,
    #[serde(default)]
    pub rounds: u32,
    #[serde(default)]
    pub review_attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<String>,
    /// Per-artifact hashes at approval, so a change can be traced to its file
    /// on start (an extension of spec/03 §8; see the M3 report).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub artifact_hashes: BTreeMap<String, String>,
    #[serde(default)]
    pub open_questions: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<Override>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for LayerRecord {
    fn default() -> Self {
        LayerRecord {
            state: LayerState::NotStarted,
            rounds: 0,
            review_attempts: 0,
            approved_at: None,
            approved_hash: None,
            artifacts: Vec::new(),
            artifact_hashes: BTreeMap::new(),
            open_questions: 0,
            overrides: Vec::new(),
            extra: Extra::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge_version: Option<u32>,
    /// Last exact bytes written by the framework; not a review or approval.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub artifact_writes: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub artifact_removals: std::collections::BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalogue_version: Option<u32>,
    #[serde(default = "phase_vision")]
    pub phase: String,
    #[serde(default)]
    pub sprint0_ready: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

fn phase_vision() -> String {
    "vision".into()
}

impl Default for ProjectRecord {
    fn default() -> Self {
        ProjectRecord {
            knowledge_version: None,
            artifact_writes: BTreeMap::new(),
            artifact_removals: Default::default(),
            catalogue_version: None,
            phase: phase_vision(),
            sprint0_ready: false,
            extra: Extra::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateFile {
    #[serde(default = "one")]
    pub schema_version: u32,
    #[serde(default)]
    pub project: ProjectRecord,
    /// Keyed by layer name (`vision`, …).
    #[serde(default)]
    pub layer: BTreeMap<String, LayerRecord>,
    /// Review records keyed by artifact path (spec/15 §7).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub review: BTreeMap<String, crate::review::ReviewRecord>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn one() -> u32 {
    1
}

impl Default for StateFile {
    fn default() -> Self {
        StateFile {
            schema_version: 1,
            project: ProjectRecord::default(),
            layer: BTreeMap::new(),
            review: BTreeMap::new(),
            extra: Extra::new(),
        }
    }
}

pub fn layer_key(layer: Layer) -> &'static str {
    match layer {
        Layer::Vision => "vision",
        Layer::Architecture => "architecture",
        Layer::Contracts => "contracts",
        Layer::Backlog => "backlog",
    }
}

impl StateFile {
    pub fn parse(path: &str, text: &str) -> Result<StateFile, ParseError> {
        let state: StateFile =
            toml::from_str(text).map_err(|e| ParseError::from_toml(path, text, &e))?;
        for key in state.layer.keys() {
            if !Layer::ALL.iter().any(|&l| layer_key(l) == key) {
                let line = text
                    .lines()
                    .position(|l| l.trim().starts_with(&format!("[layer.{key}")))
                    .map_or(1, |i| u32::try_from(i + 1).unwrap_or(u32::MAX));
                return Err(ParseError::new(
                    "store.parse.value",
                    path,
                    line,
                    format!(
                        "unknown layer `{key}`; layers are vision, architecture, contracts, backlog"
                    ),
                ));
            }
        }
        if state.schema_version != 1 {
            return Err(ParseError::new(
                "store.parse.value",
                path,
                1,
                format!(
                    "schema_version {} is not supported (expected 1)",
                    state.schema_version
                ),
            ));
        }
        Ok(state)
    }

    pub fn write(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    pub fn get(&self, layer: Layer) -> LayerRecord {
        self.layer
            .get(layer_key(layer))
            .cloned()
            .unwrap_or_default()
    }

    pub fn get_mut(&mut self, layer: Layer) -> &mut LayerRecord {
        self.layer.entry(layer_key(layer).to_string()).or_default()
    }

    pub fn layer_state(&self, layer: Layer) -> LayerState {
        self.layer
            .get(layer_key(layer))
            .map_or(LayerState::NotStarted, |r| r.state)
    }

    /// `project.phase`: the first layer not approved, or `sprint0_ready`.
    pub fn refresh_phase(&mut self) {
        self.project.phase = Layer::ALL
            .into_iter()
            .find(|&l| self.layer_state(l) != LayerState::Approved)
            .map_or_else(
                || {
                    if self.project.sprint0_ready {
                        "sprint0_ready".to_string()
                    } else {
                        "backlog".to_string()
                    }
                },
                |l| layer_key(l).to_string(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const STATE: &str = r#"schema_version = 1

[project]
phase = "architecture"
sprint0_ready = false

[layer.vision]
state = "approved"
rounds = 4
review_attempts = 2
approved_at = "2026-10-24T10:12:00Z"
approved_hash = "sha256:3b1f"
artifacts = ["docs/vision.md", "docs/diagrams/vision/context.json"]
open_questions = 0

[[layer.vision.overrides]]
gate = "G3"
at = "2026-10-24T09:58:10Z"
reason = "Remaining category 'top risks' to be decided later"

[layer.architecture]
state = "playback"
rounds = 3
open_questions = 2
"#;

    #[test]
    fn parses_the_spec_example_and_round_trips() {
        let s = StateFile::parse(".qboot/state.toml", STATE).expect("parse");
        assert_eq!(s.layer_state(Layer::Vision), LayerState::Approved);
        assert_eq!(s.layer_state(Layer::Architecture), LayerState::Playback);
        assert_eq!(s.layer_state(Layer::Contracts), LayerState::NotStarted);
        assert_eq!(s.get(Layer::Vision).overrides[0].gate, "G3");
        let again = StateFile::parse("x", &s.write()).expect("reparse");
        assert_eq!(again, s);
    }

    #[test]
    fn rejects_unknown_layers_and_states_with_lines() {
        let e = StateFile::parse("s", "[layer.design]\nstate = \"approved\"\n").expect_err("layer");
        assert_eq!((e.line, e.code.as_str()), (1, "store.parse.value"));
        let e = StateFile::parse("s", "[layer.vision]\nstate = \"done\"\n").expect_err("state");
        assert_eq!((e.line, e.code.as_str()), (2, "store.parse.toml"));
    }

    #[test]
    fn phase_is_first_unapproved_layer() {
        let mut s = StateFile::parse("s", STATE).expect("parse");
        s.refresh_phase();
        assert_eq!(s.project.phase, "architecture");
        for l in Layer::ALL {
            s.get_mut(l).state = LayerState::Approved;
        }
        s.refresh_phase();
        assert_eq!(s.project.phase, "backlog");
        s.project.sprint0_ready = true;
        s.refresh_phase();
        assert_eq!(s.project.phase, "sprint0_ready");
    }
}
