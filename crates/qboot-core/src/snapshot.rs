//! Read-only view of a project used by front ends for rendering (spec/01 §3.1).
//!
//! The project loader (`project.rs`) builds them from files.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::ParseError;
use crate::project::{FileEntry, ImpactItem};
use crate::state::Override;

/// A design layer, in workflow order (spec/03 §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Layer {
    Vision,
    Architecture,
    Contracts,
    Backlog,
}

impl Layer {
    pub const ALL: [Layer; 4] = [
        Layer::Vision,
        Layer::Architecture,
        Layer::Contracts,
        Layer::Backlog,
    ];

    /// Three-letter code used in IDs (`R-VIS-001`).
    pub fn code(self) -> &'static str {
        match self {
            Layer::Vision => "VIS",
            Layer::Architecture => "ARC",
            Layer::Contracts => "CON",
            Layer::Backlog => "BLG",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Layer::Vision => "Vision",
            Layer::Architecture => "Architecture",
            Layer::Contracts => "Contracts",
            Layer::Backlog => "Backlog",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

impl fmt::Display for Layer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Layer state (spec/03 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LayerState {
    NotStarted,
    Interviewing,
    Playback,
    Drafting,
    Review,
    Approved,
    Stale,
}

impl LayerState {
    /// The spelling used in `state.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            LayerState::NotStarted => "not_started",
            LayerState::Interviewing => "interviewing",
            LayerState::Playback => "playback",
            LayerState::Drafting => "drafting",
            LayerState::Review => "review",
            LayerState::Approved => "approved",
            LayerState::Stale => "stale",
        }
    }

    /// Human label for UI text.
    pub fn label(self) -> &'static str {
        match self {
            LayerState::NotStarted => "not started",
            other => other.as_str(),
        }
    }

    /// Work has started on the layer but it is not approved.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            LayerState::Interviewing
                | LayerState::Playback
                | LayerState::Drafting
                | LayerState::Review
        )
    }
}

/// Coverage category counts for a layer (spec/04 §7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Coverage {
    pub confirmed: u16,
    pub assumed: u16,
    pub unknown: u16,
}

impl Coverage {
    pub fn total(self) -> u16 {
        self.confirmed + self.assumed + self.unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LayerSnapshot {
    pub layer: Layer,
    pub state: LayerState,
    pub rounds: u32,
    pub coverage: Coverage,
    /// RFC 3339 timestamp of the last approval.
    pub approved_at: Option<String>,
    /// In `review` after an approval: the artifacts that changed (G11).
    pub changed: Vec<String>,
    /// In `stale`: lines citing something that changed upstream (G11).
    pub impact: Vec<ImpactItem>,
    /// Gate overrides, shown permanently (spec/03 §2).
    pub overrides: Vec<Override>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OpenQuestion {
    pub scope: String,
    /// Canonical wording plus its actual answer block; None when legacy data cannot be paired.
    pub card: Option<crate::interview::QuestionCard>,
    pub id: String,
    pub layer: Layer,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ActivityKind {
    GatePassed,
    GateFailed,
    Approved,
    ExternalEdit,
    RoundCompleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ActivityEntry {
    /// RFC 3339 timestamp.
    pub at: String,
    pub kind: ActivityKind,
    pub text: String,
}

/// The single recommended action for the project's current state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NextStep {
    pub layer: Layer,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectSnapshot {
    /// Navigation eligibility only; source reads still perform their live guards.
    #[serde(default)]
    pub document_tracking_enabled: bool,
    #[serde(default)]
    pub sprint0: Option<crate::sprint0::Sprint0View>,
    #[serde(default)]
    pub backlog: Option<crate::planning::BacklogView>,
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub root: PathBuf,
    /// One entry per layer, in `Layer::ALL` order.
    pub layers: Vec<LayerSnapshot>,
    pub sprint0_ready: bool,
    pub open_questions: Vec<OpenQuestion>,
    /// Most recent first.
    pub activity: Vec<ActivityEntry>,
    /// Increases with every change; front ends drop older snapshots.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub version: u64,
    pub files: Vec<FileEntry>,
    /// Files that do not parse, with file:line.
    pub problems: Vec<ParseError>,
    /// The interview of the layer being interviewed, if any.
    pub interview: Option<crate::interview::InterviewView>,
    /// Review status per artifact (spec/15 §7), for review badges.
    pub reviews: Vec<ReviewBadge>,
    /// Review runs waiting for the human (spec/15 §3.4).
    pub escalations: Vec<crate::review::Escalation>,
    /// The project's prompts (Settings › Prompts).
    pub prompts: Vec<crate::prompts::PromptStatus>,
    /// The diagrams of the layer in playback, if any (spec/09 §5.7).
    pub playback: Option<crate::playback::PlaybackView>,
    /// The layer in drafting or review, if any (spec/09 §5.8).
    pub drafting: Option<crate::drafting::DraftingView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReviewBadge {
    pub artifact: String,
    pub status: crate::review::ReviewStatus,
    pub run_id: String,
    pub reason: Option<String>,
}

impl ProjectSnapshot {
    pub fn layer(&self, layer: Layer) -> Option<&LayerSnapshot> {
        self.layers.iter().find(|l| l.layer == layer)
    }

    /// The first layer that is not approved (spec/03 §8 `project.phase`).
    pub fn current_layer(&self) -> Option<Layer> {
        Layer::ALL.into_iter().find(|&l| {
            self.layer(l)
                .is_none_or(|s| s.state != LayerState::Approved)
        })
    }

    pub fn open_questions_for(&self, layer: Layer) -> impl Iterator<Item = &OpenQuestion> {
        self.open_questions.iter().filter(move |q| q.layer == layer)
    }

    pub fn next_step(&self) -> Option<NextStep> {
        let layer = self.current_layer()?;
        let snap = self.layer(layer)?;
        let open = self.open_questions_for(layer).count();
        let text = match snap.state {
            LayerState::NotStarted => format!("Start the {layer} interview"),
            LayerState::Interviewing if open > 0 => format!(
                "Answer {open} question{} in {layer} · Round {}",
                if open == 1 { "" } else { "s" },
                snap.rounds
            ),
            LayerState::Interviewing => format!("Run the next {layer} interview round"),
            LayerState::Playback => format!("Review the {layer} diagrams"),
            LayerState::Drafting if layer == Layer::Backlog => "Refine the backlog stories".into(),
            LayerState::Drafting => format!("Review the {layer} draft"),
            LayerState::Review => format!("Approve {layer}"),
            LayerState::Stale => format!("Recheck {layer} after upstream changes"),
            LayerState::Approved => return None,
        };
        Some(NextStep { layer, text })
    }
}

/// What front ends render: the snapshot plus values derived from it, so no
/// front end re-implements workflow rules (spec/01 §3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectView {
    pub project: ProjectSnapshot,
    pub current_layer: Option<Layer>,
    pub next_step: Option<NextStep>,
}

impl From<ProjectSnapshot> for ProjectView {
    fn from(project: ProjectSnapshot) -> ProjectView {
        ProjectView {
            current_layer: project.current_layer(),
            next_step: project.next_step(),
            project,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(states: [LayerState; 4]) -> ProjectSnapshot {
        ProjectSnapshot {
            document_tracking_enabled: false,
            sprint0: None,
            backlog: None,
            name: "p".into(),
            root: PathBuf::from("/p"),
            layers: Layer::ALL
                .iter()
                .zip(states)
                .map(|(&layer, state)| LayerSnapshot {
                    layer,
                    state,
                    rounds: 3,
                    coverage: Coverage::default(),
                    approved_at: None,
                    changed: vec![],
                    impact: vec![],
                    overrides: vec![],
                })
                .collect(),
            sprint0_ready: false,
            open_questions: vec![OpenQuestion {
                scope: "architecture".into(),
                card: None,
                id: "Q-ARC-014".into(),
                layer: Layer::Architecture,
                text: "?".into(),
            }],
            activity: vec![],
            version: 1,
            files: vec![],
            problems: vec![],
            interview: None,
            reviews: vec![],
            escalations: vec![],
            prompts: vec![],
            playback: None,
            drafting: None,
        }
    }

    #[test]
    fn current_layer_is_first_not_approved() {
        use LayerState::*;
        let s = snap([Approved, Interviewing, NotStarted, NotStarted]);
        assert_eq!(s.current_layer(), Some(Layer::Architecture));
        let s = snap([Approved; 4]);
        assert_eq!(s.current_layer(), None);
    }

    #[test]
    fn serialises_with_camel_case_fields_and_snake_case_enums() {
        use LayerState::*;
        let view = ProjectView::from(snap([Approved, Interviewing, NotStarted, NotStarted]));
        let json = serde_json::to_value(&view).expect("json");
        assert_eq!(json["currentLayer"], "architecture");
        assert_eq!(json["project"]["layers"][2]["state"], "not_started");
        assert_eq!(json["project"]["sprint0Ready"], false);
        let back: ProjectView = serde_json::from_value(json).expect("round trip");
        assert_eq!(back, view);
    }

    #[test]
    fn next_step_counts_open_questions() {
        use LayerState::*;
        let s = snap([Approved, Interviewing, NotStarted, NotStarted]);
        assert_eq!(
            s.next_step().map(|n| n.text),
            Some("Answer 1 question in Architecture · Round 3".to_string())
        );
    }
}
