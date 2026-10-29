//! Layer state machine (spec/03 §2). Pure: given a state, a trigger and the
//! guard facts, it returns the next state or why the move is refused.

use crate::snapshot::{Layer, LayerState};

/// What asks the layer to move (spec/03 §2 "Trigger").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trigger {
    StartLayer,
    IngestAnswers,
    CloseInterview {
        force: bool,
    },
    Reopen,
    Redraw,
    Draft,
    /// The review loop accepted every layer document (spec/15).
    ReviewAccepted,
    /// The review loop escalated to the user (spec/15 §3.4).
    ReviewEscalated,
    /// Backlog only: leave refinement (`Review(l)`, spec/03 §3a).
    FinishRefinement,
    Redraft,
    Approve,
    /// An artifact of this approved layer changed on disk (G11).
    ArtifactChanged,
    /// An approved upstream layer changed (G11).
    UpstreamChanged,
    Recheck,
}

/// Facts the guards need; computed by the engine from files and gates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Guards {
    /// Every earlier layer is approved and not stale.
    pub previous_approved: bool,
    /// G3 passes for the layer.
    pub g3_passes: bool,
    /// G4 and G7 pass on all of the layer's diagrams.
    pub g4_g7_pass: bool,
    /// The approval gate set passes (spec/06 "Gate sets per transition").
    pub approval_gates_pass: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub reason: String,
}

fn refuse(code: &'static str, reason: impl Into<String>) -> Result<LayerState, Refusal> {
    Err(Refusal {
        code,
        reason: reason.into(),
    })
}

/// The next state for `layer` in `from` on `trigger`.
pub fn transition(
    layer: Layer,
    from: LayerState,
    trigger: Trigger,
    g: Guards,
) -> Result<LayerState, Refusal> {
    use LayerState::*;
    use Trigger::*;
    match (from, trigger) {
        (NotStarted, StartLayer) if g.previous_approved => Ok(Interviewing),
        (NotStarted, StartLayer) => refuse(
            "workflow.previous_not_approved",
            format!("{layer} can start only when every earlier layer is approved and not stale"),
        ),
        (Interviewing, IngestAnswers) => Ok(Interviewing),
        (Interviewing, CloseInterview { force }) if g.g3_passes || force => Ok(Playback),
        (Interviewing, CloseInterview { .. }) => refuse(
            "gate.g3",
            "the interview coverage gate (G3) does not pass; close with a reason to override",
        ),
        (Playback | Drafting | Review, Reopen) => Ok(Interviewing),
        (Playback, Redraw) => Ok(Playback),
        (Playback, Draft) if g.g4_g7_pass => Ok(Drafting),
        (Playback, Draft) => refuse(
            "gate.g4",
            "diagrams still have open questions or do not render (G4, G7)",
        ),
        (Drafting, ReviewAccepted) => Ok(Review),
        (Drafting, ReviewEscalated) => Ok(Drafting),
        (Drafting, FinishRefinement) if layer == Layer::Backlog => Ok(Review),
        (Review, Redraft) => Ok(Drafting),
        (Review, Approve) if g.approval_gates_pass => Ok(Approved),
        (Review, Approve) => refuse("gate.approval", "the approval gates do not pass"),
        (Approved, ArtifactChanged) => Ok(Review),
        (Approved, UpstreamChanged) => Ok(Stale),
        (Stale, Recheck) => Ok(Review),
        (from, trigger) => refuse(
            "workflow.not_allowed",
            format!(
                "{trigger:?} is not possible while {layer} is {}",
                from.label()
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LayerState::*;
    use Trigger::*;

    const STATES: [LayerState; 7] = [
        NotStarted,
        Interviewing,
        Playback,
        Drafting,
        Review,
        Approved,
        Stale,
    ];

    const TRIGGERS: [Trigger; 15] = [
        StartLayer,
        IngestAnswers,
        CloseInterview { force: false },
        CloseInterview { force: true },
        Reopen,
        Redraw,
        Draft,
        ReviewAccepted,
        ReviewEscalated,
        FinishRefinement,
        Redraft,
        Approve,
        ArtifactChanged,
        UpstreamChanged,
        Recheck,
    ];

    const ALL: Guards = Guards {
        previous_approved: true,
        g3_passes: true,
        g4_g7_pass: true,
        approval_gates_pass: true,
    };

    /// Every allowed transition with all guards passing (spec/03 §2 table).
    fn allowed(layer: Layer, from: LayerState, t: Trigger) -> Option<LayerState> {
        Some(match (from, t) {
            (NotStarted, StartLayer) => Interviewing,
            (Interviewing, IngestAnswers) => Interviewing,
            (Interviewing, CloseInterview { .. }) => Playback,
            (Playback | Drafting | Review, Reopen) => Interviewing,
            (Playback, Redraw) => Playback,
            (Playback, Draft) => Drafting,
            (Drafting, ReviewAccepted) => Review,
            (Drafting, ReviewEscalated) => Drafting,
            (Drafting, FinishRefinement) if layer == Layer::Backlog => Review,
            (Review, Redraft) => Drafting,
            (Review, Approve) => Approved,
            (Approved, ArtifactChanged) => Review,
            (Approved, UpstreamChanged) => Stale,
            (Stale, Recheck) => Review,
            _ => return None,
        })
    }

    #[test]
    fn every_state_and_trigger() {
        let mut checked = 0;
        for layer in Layer::ALL {
            for from in STATES {
                for t in TRIGGERS {
                    let got = transition(layer, from, t, ALL);
                    match allowed(layer, from, t) {
                        Some(to) => assert_eq!(got, Ok(to), "{layer} {from:?} {t:?}"),
                        None => assert_eq!(
                            got.map_err(|r| r.code),
                            Err("workflow.not_allowed"),
                            "{layer} {from:?} {t:?} must be forbidden"
                        ),
                    }
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 4 * 7 * 15);
    }

    #[test]
    fn guards_refuse_with_their_gate() {
        let none = Guards::default();
        let code = |from, t| transition(Layer::Architecture, from, t, none).map_err(|r| r.code);
        assert_eq!(
            code(NotStarted, StartLayer),
            Err("workflow.previous_not_approved")
        );
        assert_eq!(
            code(Interviewing, CloseInterview { force: false }),
            Err("gate.g3")
        );
        // Only G3 can be forced (spec/03 §2).
        assert_eq!(
            code(Interviewing, CloseInterview { force: true }),
            Ok(Playback)
        );
        assert_eq!(code(Playback, Draft), Err("gate.g4"));
        assert_eq!(code(Review, Approve), Err("gate.approval"));
        // Guard-free transitions still work with no guard passing.
        assert_eq!(code(Approved, ArtifactChanged), Ok(Review));
        assert_eq!(code(Stale, Recheck), Ok(Review));
    }
}
