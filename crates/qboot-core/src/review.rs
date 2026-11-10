//! The review loop's records (spec/15 §3, §7): the attempt ledger, stop rules,
//! failure digests from semantic checks, and what is written for each run.
//! The engine drives the loop; this module holds its data and rules.

use std::path::Path;

use serde::{Deserialize, Serialize};

use qboot_model::{ChatRequest, Client, EventSink, NoValidation};
use tokio_util::sync::CancellationToken;

use crate::context::{Params, ReviewSlots};
use crate::error::CoreError;
use crate::evidence::{EvidenceContext, Verdict};
use crate::hash::sha256_hex;
use crate::prompts::Prompt;
use crate::runner::digest::{Diagnostic, Digest};
use crate::validators::SemanticIssue;

pub mod applicability_meaning;
pub(crate) mod critic_refinement;
mod feature_admission;
mod feature_critic;
pub use critic_refinement::{CriticFieldCorrection, CriticRefinement};
pub use feature_critic::FeatureCritic;
pub mod question_assessment;

pub(crate) fn feature_kind(kind: &str) -> bool {
    matches!(
        kind,
        "feature_design"
            | "feature_tasks"
            | "feature_assurance"
            | "feature_assurance_classification"
            | "feature_skill_applicability"
            | "feature_guard_applicability"
            | "feature_question_unit"
    )
}

fn feature_questions(kind: &str) -> bool {
    matches!(
        kind,
        "feature_design"
            | "feature_assurance"
            | "feature_assurance_classification"
            | "feature_skill_applicability"
            | "feature_guard_applicability"
    )
}

pub const REVIEW_DIR: &str = ".qboot/review";
pub const REPORT_DIR: &str = "docs/reports/reviews";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ReviewState {
    Author,
    Precheck,
    Verify,
    Critique,
    Repair,
    Accept,
    Escalate,
}

/// Why a loop stopped and asked the human (spec/15 §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StopReason {
    /// `[review].max_attempts` reached.
    MaxAttempts,
    /// The same failure signature in two consecutive attempts.
    SameSignature,
    /// An attempt produced an artifact identical to an earlier one.
    Cycle,
    /// The number of failing checks did not go down over 2 attempts.
    NoProgress,
    /// The model failed (output still invalid after its own retries).
    ModelFailure,
    /// An independent applicability assessment could not establish meaning.
    MeaningUncertain,
    /// The fixed project namespace cannot allocate this output.
    IdCapacity,
    /// The artifact no longer fits a repair or review call's context budget.
    TooLarge,
    FrozenInput,
    TestDispute,
    Counterexample,
    /// Execution cannot decide ambiguous behaviour on the operator's behalf.
    OperatorDecision,
}

impl StopReason {
    pub fn text(self) -> &'static str {
        match self {
            StopReason::MaxAttempts => "the attempt limit was reached",
            StopReason::SameSignature => "the same failure happened twice in a row",
            StopReason::Cycle => "a repair returned an artifact it had already produced",
            StopReason::NoProgress => "the number of failing checks stopped going down",
            StopReason::ModelFailure => "the model did not return valid output",
            StopReason::MeaningUncertain => "the meaning of an applicability decision needs review",
            StopReason::IdCapacity => "the supported ID range has no room for this output",
            StopReason::TooLarge => {
                "the artifact is too large for a repair or review within the context budget"
            }
            StopReason::FrozenInput => "an artifact changed a frozen input",
            StopReason::TestDispute => "a frozen test was disputed",
            StopReason::Counterexample => "a counterexample needs the test auditor",
            StopReason::OperatorDecision => {
                "an operator decision is required before this work can continue"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ReviewStatus {
    Accepted,
    NeedsHuman,
    Overridden,
    Discarded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AttemptRecord {
    pub n: u32,
    /// `interviewer`, `repairer`, `user` (a fix made by hand).
    pub role: String,
    pub call_id: String,
    pub artifact_hash: String,
    /// What this attempt changed, one line.
    pub summary: String,
    pub failing_checks: u32,
    pub signature: Option<String>,
    pub passed: bool,
    /// The digest lines when it failed.
    pub digest: Vec<String>,
    /// Lenses run on this attempt (spec/15 §5.2), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lenses: Vec<String>,
    /// Every finding the reviewer raised, verified or dropped (spec/15 §5.1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingRecord>,
    /// Complete option assessments, including passing responses, bound to this attempt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub question_assessments: Vec<question_assessment::AssessmentRecord>,
    /// Admitted whole-feature critic responses, including passing calls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feature_critics: Vec<FeatureCritic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meaning_assessments: Vec<applicability_meaning::Record>,
}

/// A finding's severity (`review_findings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "FindingSeverity"))]
pub enum Severity {
    Blocking,
    Major,
    Minor,
}

/// One reviewer finding and whether its evidence checked out (spec/15 §5.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FindingRecord {
    pub lens: String,
    pub call_id: String,
    /// This finding belongs to a compound critic; the initial wire reply stays separate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refinement_call_ids: Vec<String>,
    pub severity: Severity,
    pub claim: String,
    /// `excerpt`, `contradiction`, `missing_id`, `counterexample`, `check`.
    pub evidence_kind: String,
    /// The evidence as people read it: `"retries 3 times" vs R-ARC-012`.
    pub evidence: String,
    /// The words the evidence quotes, to find the finding in the artifact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub excerpt: Option<String>,
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub counterexample_json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub question: Option<String>,
    /// Full framing for current model output; old string-only ledgers stay readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub question_prompt: Option<crate::operator_question::OperatorQuestion>,
}

impl FindingRecord {
    pub fn verified(&self) -> bool {
        self.verdict == Verdict::Verified
    }

    /// A verified blocking finding that needs a decision rather than a fix:
    /// it becomes an open question instead of driving a repair.
    pub fn asks(&self) -> bool {
        self.verified()
            && self.severity == Severity::Blocking
            && (self.question.is_some() || self.question_prompt.is_some())
    }

    // Feature planning must stop for an actual unanswered operator decision,
    // without changing the admitted reviewer's severity or legacy review rules.
    fn needs_operator(&self, kind: &str) -> bool {
        self.asks()
            || (feature_kind(kind)
                && self.verified()
                && (self.question.is_some() || self.question_prompt.is_some()))
    }

    /// Sends the loop to Repair (spec/15 §5.1: only verified blocking findings).
    pub fn blocks(&self) -> bool {
        self.verified() && self.severity == Severity::Blocking && !self.asks()
    }

    /// As a check failure for the digest and the failure signature.
    pub fn issue(&self) -> SemanticIssue {
        SemanticIssue {
            code: format!("critique.{}", self.lens),
            path: self.evidence.clone(),
            message: match &self.fix {
                Some(fix) => format!("{} Fix: {fix}", self.claim),
                None => self.claim.clone(),
            },
        }
    }
}

/// An acceptance/publication guard, also for retained pre-contract ledgers.
pub(crate) fn awaiting_operator_decision(ledger: &Ledger) -> bool {
    ledger
        .attempts
        .last()
        .is_some_and(|a| a.findings.iter().any(|f| f.needs_operator(&ledger.kind)))
}

/// `.qboot/review/<run_id>.toml` (spec/15 §7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Ledger {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_authority: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub publication_inputs: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub written_outputs: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_outputs: Vec<String>,
    pub run_id: String,
    /// The artifact's path in the project (its review record key).
    pub artifact: String,
    /// `question_batch`, `answer_analysis`.
    pub kind: String,
    pub author_role: String,
    pub scope: String,
    pub started_at: String,
    pub max_attempts: u32,
    pub attempts: Vec<AttemptRecord>,
    pub status: ReviewStatus,
    pub stop: Option<StopReason>,
    /// User notes from "Retry with a note".
    #[serde(default)]
    pub notes: Vec<String>,
    pub finished_at: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub frozen_hashes: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_inputs: Option<crate::execution::StageInputs>,
    /// Exact accepted write outputs (content and executable bits), not a fresh
    /// observation to be adopted by a suspended implementation review.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub frozen_outputs: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub metadata_inputs: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_ids: Option<crate::ids::Ids>,
}

/// `state.toml` `[review."<artifact>"]` (spec/15 §7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReviewRecord {
    pub status: ReviewStatus,
    pub run_id: String,
    pub at: String,
    /// Why it was accepted with an override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

pub fn ledger_path(run_id: &str) -> String {
    format!("{REVIEW_DIR}/{run_id}.toml")
}

/// The artifact of an escalated run, kept for "Fix it myself" and retries.
pub fn pending_path(run_id: &str) -> String {
    format!("{REVIEW_DIR}/{run_id}.artifact.json")
}

pub fn new_run_id(kind: &str) -> String {
    let stamp: String = crate::engine::now_rfc3339()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let salt = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    format!("{stamp}-{kind}-{:04x}", salt % 0xffff)
}

fn review_story(scope: &str) -> Option<&str> {
    crate::planning::scope_story(scope).or_else(|| {
        scope
            .strip_prefix("feature-design:")
            .or_else(|| scope.strip_prefix("feature-tasks:"))
            .or_else(|| scope.strip_prefix("feature-assurance:"))
            .or_else(|| scope.strip_prefix("feature-assurance-classification:"))
            .filter(|id| crate::planning::numbered(id, "STORY-"))
    })
}

/// A digest from semantic issues: one diagnostic per issue, located by the
/// artifact path and JSON pointer (so the signature tells issues apart).
pub fn digest_from(step: &str, artifact: &str, issues: &[SemanticIssue]) -> Digest {
    Digest {
        step: step.into(),
        diagnostics: issues
            .iter()
            .map(|i| Diagnostic {
                file: format!("{artifact}#{}", i.path),
                line: 0,
                col: 0,
                code: i.code.clone(),
                message: i.message.clone(),
            })
            .collect(),
        failing_tests: Vec::new(),
        head: Vec::new(),
        tail: Vec::new(),
    }
}

/// For the repairer: `code path message`, one per line.
pub fn digest_text(issues: &[SemanticIssue]) -> String {
    if issues.is_empty() {
        return "(none)".into();
    }
    issues
        .iter()
        .map(|i| {
            format!(
                "- {} at {}: {}",
                i.code,
                if i.path.is_empty() { "/" } else { &i.path },
                i.message
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One line per earlier attempt: what changed and the failure signature
/// (spec/15 §3.2). Never the attempts' text.
pub fn ledger_text(attempts: &[AttemptRecord]) -> String {
    if attempts.is_empty() {
        return "(none)".into();
    }
    attempts
        .iter()
        .map(|a| {
            let sig = a.signature.as_deref().map_or_else(String::new, |s| {
                format!(
                    " · sig {}",
                    &s.trim_start_matches("sha256:")[..8.min(s.len())]
                )
            });
            format!(
                "{}. {} ({}): {} · {} failing{sig}",
                a.n,
                a.role,
                if a.passed { "passed" } else { "failed" },
                a.summary,
                a.failing_checks
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn artifact_hash(value: &serde_json::Value) -> String {
    sha256_hex(crate::hash::canonical_json(value).as_bytes())
}

/// The stop rule that applies after the latest (failed) attempt, if any.
pub fn stop_rule(attempts: &[AttemptRecord], max_attempts: u32) -> Option<StopReason> {
    let last = attempts.last()?;
    if last.passed {
        return None;
    }
    let n = attempts.len();
    if attempts[..n - 1]
        .iter()
        .any(|a| a.artifact_hash == last.artifact_hash)
    {
        return Some(StopReason::Cycle);
    }
    if n >= 2 {
        let prev = &attempts[n - 2];
        if prev.signature.is_some() && prev.signature == last.signature {
            return Some(StopReason::SameSignature);
        }
    }
    if n >= 3 && last.failing_checks >= attempts[n - 3].failing_checks {
        return Some(StopReason::NoProgress);
    }
    if u32::try_from(n).unwrap_or(u32::MAX) >= max_attempts {
        return Some(StopReason::MaxAttempts);
    }
    None
}

/// The human-readable report (spec/15 §7).
pub fn report_markdown(ledger: &Ledger) -> String {
    let result = match ledger.status {
        ReviewStatus::Accepted => "accepted",
        ReviewStatus::NeedsHuman => "needs human",
        ReviewStatus::Overridden => "overridden",
        ReviewStatus::Discarded => "discarded",
    };
    let n = ledger.attempts.len();
    let mut out = format!(
        "{}# Review · {} · {}\n\nRun: {}\nArtifact: {}\nAuthor: {}\nResult: {result}\nSummary: {} {} {result} after {n} attempt{}\n",
        crate::formats::views::HEADER,
        ledger.kind,
        ledger.scope,
        ledger.run_id,
        ledger.artifact,
        ledger.author_role,
        ledger.kind.replace('_', " "),
        report_slug(&ledger.artifact),
        if n == 1 { "" } else { "s" },
    );
    if let Some(stop) = ledger.stop {
        out.push_str(&format!("Stopped: {}\n", stop.text()));
    }
    out.push_str("\nChecks: precheck (schema and semantic checks). Critique arrives with later milestones.\n\n## Attempts\n\n");
    for a in &ledger.attempts {
        out.push_str(&format!(
            "### {}. {} — {}\n\n{}\n\n",
            a.n,
            a.role,
            if a.passed { "passed" } else { "failed" },
            a.summary
        ));
        for d in &a.digest {
            out.push_str(&format!("- {d}\n"));
        }
        if !a.digest.is_empty() {
            out.push('\n');
        }
    }
    for note in &ledger.notes {
        out.push_str(&format!("Note from the user: {note}\n"));
    }
    out
}

/// `round-01.md` → `round-01`; `round-01.md#analysis` → `round-01-analysis`.
pub fn report_slug(artifact: &str) -> String {
    let name = artifact.rsplit('/').next().unwrap_or("artifact");
    let (file, part) = name.split_once('#').unwrap_or((name, ""));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    if part.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}-{part}")
    }
}

pub fn report_path(ledger: &Ledger) -> String {
    if ledger.scope == crate::sprint0::proposal::SCOPE {
        return format!("{REPORT_DIR}/{}-sprint0-proposal.md", ledger.run_id);
    }
    let stamp: String = ledger
        .started_at
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    format!(
        "{REPORT_DIR}/{}-{}-{}.md",
        &stamp[..8.min(stamp.len())],
        &stamp[8.min(stamp.len())..14.min(stamp.len())],
        report_slug(&ledger.artifact)
    )
}

pub fn load_ledger(root: &Path, run_id: &str) -> Result<Ledger, CoreError> {
    let text = crate::fsio::read_project_text(root, &ledger_path(run_id))?
        .ok_or_else(|| CoreError::Refused("review ledger is missing".into()))?;
    toml::from_str(&text)
        .map_err(|e| crate::error::ParseError::from_toml(&ledger_path(run_id), &text, &e).into())
}

/// An escalated run for the escalation card (spec/09 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Escalation {
    pub run_id: String,
    pub artifact: String,
    pub kind: String,
    pub scope: String,
    pub stop: Option<StopReason>,
    pub stop_text: String,
    pub attempts: Vec<AttemptRecord>,
    /// The last attempt's digest.
    pub digest: Vec<String>,
    pub notes: Vec<String>,
    /// The artifact to edit for "Fix it myself".
    pub pending_file: String,
    /// "Fix it myself" was chosen; the loop resumes when the file changes.
    pub fixing: bool,
    /// Overrides are only for review findings, never for failing
    /// deterministic checks (spec/15 §3.4).
    pub can_override: bool,
    pub report: String,
}

/// The attempt failed only on verified review findings: every deterministic
/// check passed, so the user may accept it with an override (spec/15 §3.4).
pub fn critique_only(a: &AttemptRecord) -> bool {
    !a.passed
        && a.findings.iter().any(FindingRecord::blocks)
        && a.digest.iter().all(|d| d.starts_with("critique."))
}

/// Runs whose record says `needs_human` and whose ledger loads.
pub fn escalations(project: &crate::project::Project) -> Vec<Escalation> {
    project
        .state
        .review
        .iter()
        .filter(|(_, r)| r.status == ReviewStatus::NeedsHuman)
        .filter_map(|(_, r)| load_ledger(&project.root, &r.run_id).ok())
        .map(|l| Escalation {
            run_id: l.run_id.clone(),
            artifact: l.artifact.clone(),
            kind: l.kind.clone(),
            scope: l.scope.clone(),
            stop: l.stop,
            stop_text: l.stop.map_or_else(String::new, |s| s.text().to_string()),
            digest: l
                .attempts
                .last()
                .map(|a| a.digest.clone())
                .unwrap_or_default(),
            notes: l.notes.clone(),
            pending_file: pending_path(&l.run_id),
            fixing: false,
            can_override: !matches!(
                l.kind.as_str(),
                "code_change" | "test_dispute" | "question_framing"
            ) && l.attempts.last().is_some_and(critique_only),
            report: report_path(&l),
            attempts: l.attempts,
        })
        .collect()
}

/// One lens's result on the last critique.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LensResult {
    pub lens: String,
    /// Verified findings.
    pub verified: u32,
    pub blocking: u32,
    /// Findings whose evidence did not check out.
    pub dropped: u32,
}

/// The review panel of an artifact view (spec/09 §5.13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReviewPanel {
    pub run_id: String,
    pub artifact: String,
    pub status: ReviewStatus,
    pub attempt: u32,
    pub max_attempts: u32,
    pub stop: Option<StopReason>,
    /// The state the run ended in, for the state chain.
    pub ended_in: ReviewState,
    pub lenses: Vec<LensResult>,
    /// Findings of the last critique: verified (blocking first), then dropped.
    pub findings: Vec<FindingRecord>,
    /// One line per attempt (spec/15 §3.2).
    pub ledger: Vec<String>,
    /// The deterministic checks failed on the last attempt.
    pub deterministic_failure: bool,
}

/// The review panel for `artifact`, from its last run's ledger.
pub fn panel(project: &crate::project::Project, artifact: &str) -> Option<ReviewPanel> {
    let rec = project.state.review.get(artifact)?;
    let ledger = load_ledger(&project.root, &rec.run_id).ok()?;
    let last = ledger.attempts.last();
    let critiqued = ledger.attempts.iter().rev().find(|a| !a.lenses.is_empty());
    let mut findings: Vec<FindingRecord> =
        critiqued.map(|a| a.findings.clone()).unwrap_or_default();
    findings.sort_by_key(|f| (!f.verified(), f.severity));
    let lenses = critiqued
        .map(|a| {
            a.lenses
                .iter()
                .map(|l| {
                    let of = a.findings.iter().filter(|f| &f.lens == l);
                    let count = |p: &dyn Fn(&FindingRecord) -> bool| {
                        u32::try_from(of.clone().filter(|f| p(f)).count()).unwrap_or(0)
                    };
                    LensResult {
                        lens: l.clone(),
                        verified: count(&|f| f.verified()),
                        blocking: count(&|f| f.verified() && f.severity == Severity::Blocking),
                        dropped: count(&|f| !f.verified()),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let deterministic_failure = last.is_some_and(|a| !a.passed && a.findings.is_empty());
    let ended_in = match (ledger.status, last) {
        (ReviewStatus::Accepted | ReviewStatus::Overridden, _) => ReviewState::Accept,
        (_, Some(a)) if !a.lenses.is_empty() => ReviewState::Critique,
        (_, Some(a))
            if a.digest
                .iter()
                .any(|d| d.starts_with("g7.") || d.contains(" verify")) =>
        {
            ReviewState::Verify
        }
        _ => ReviewState::Precheck,
    };
    Some(ReviewPanel {
        run_id: ledger.run_id.clone(),
        artifact: ledger.artifact.clone(),
        status: rec.status,
        attempt: u32::try_from(ledger.attempts.len()).unwrap_or(0),
        max_attempts: ledger.max_attempts,
        stop: ledger.stop,
        ended_in,
        lenses,
        findings,
        ledger: ledger_text(&ledger.attempts)
            .lines()
            .filter(|l| *l != "(none)")
            .map(str::to_string)
            .collect(),
        deterministic_failure,
    })
}

// ── the loop (spec/15 §3) ─────────────────────────────────────────────────

/// Progress of a running loop, for the model activity panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Progress {
    pub run_id: String,
    pub artifact: String,
    pub state: ReviewState,
    pub attempt: u32,
    pub max_attempts: u32,
    /// Failing checks of the last finished attempt.
    pub failing: u32,
    /// The lens of the running critique call (spec/09 §5.13 title).
    pub lens: Option<String>,
}

/// Retain an actual reviewed attempt when a final framework allocation guard
/// refuses publication. No new model attempt or accepted result is invented.
pub(crate) fn capacity_failed(ledger: &mut Ledger, issues: &[SemanticIssue]) {
    let digest = digest_from("id_capacity", &ledger.artifact, issues);
    if let Some(last) = ledger.attempts.last_mut() {
        let old = last
            .digest
            .iter()
            .filter(|line| line.starts_with("ids.") || line.starts_with("task_cards.ids_exhausted"))
            .count();
        last.digest.retain(|line| {
            !line.starts_with("ids.") && !line.starts_with("task_cards.ids_exhausted")
        });
        last.failing_checks = last
            .failing_checks
            .saturating_sub(u32::try_from(old).unwrap_or(u32::MAX))
            .saturating_add(u32::try_from(issues.len()).unwrap_or(u32::MAX));
        last.digest.extend(issues.iter().map(|i| {
            format!(
                "{} {}: {}",
                i.code,
                if i.path.is_empty() { "/" } else { &i.path },
                i.message
            )
        }));
        last.signature = Some(digest.signature());
        last.passed = false;
    }
    ledger.status = ReviewStatus::NeedsHuman;
    ledger.stop = Some(StopReason::IdCapacity);
    ledger.finished_at = Some(crate::engine::now_rfc3339());
}

pub type Check<'a> = Box<dyn Fn(&serde_json::Value) -> Vec<SemanticIssue> + Send + Sync + 'a>;

/// Everything one loop needs. The checks are closures over the project state
/// the artifact will be applied to.
pub struct Spec<'a> {
    pub project: &'a crate::project::Project,
    /// Captured before prompt assembly; a resumed run retains its original witness.
    pub frozen_inputs: Option<crate::execution::StageInputs>,
    pub metadata_inputs: std::collections::BTreeMap<String, String>,
    pub run_id: String,
    /// Schema name (`question_batch`); also the repairer's `@artifact` schema.
    pub kind: &'static str,
    /// Human name for the repairer task (`question batch`).
    pub kind_text: &'static str,
    /// Review record key (the file the artifact becomes).
    pub artifact: String,
    pub author_role: String,
    pub scope: String,
    pub project_name: String,
    pub max_attempts: u32,
    /// The author call, already assembled.
    pub author: ChatRequest,
    /// The repairer prompt and its budget; inputs are the author's priority-1 slots.
    pub repairer: Prompt,
    pub repair_temperature: f32,
    /// The author's prompt budget (for the activity panel).
    pub budget: u32,
    pub repair_budget: u32,
    /// Complete transport request and reported input usage, including retries.
    pub input_limit: Option<u32>,
    pub inputs: String,
    /// Precheck: the semantic validator.
    /// Optional review-author admission; invalid projections retry before admission.
    pub author_admission: Option<Box<dyn qboot_model::SemanticValidator<serde_json::Value> + 'a>>,
    pub precheck: Check<'a>,
    /// Verify: a deterministic check of the applied artifact (empty = pass).
    pub verify: Check<'a>,
    /// Critique after Precheck and Verify pass (spec/15 §5); `None` = no lenses.
    pub critique: Option<Critique<'a>>,
    /// Resume an escalated run: its ledger and current artifact (no Author call).
    pub resume: Option<(Ledger, serde_json::Value)>,
    /// The resumed artifact was edited by hand (a new attempt to check).
    pub resume_by_user: bool,
    /// Repair a resumed artifact for these problems first (a finding the user
    /// chose to repair, spec/09 §5.8 `F`).
    pub repair_first: Vec<SemanticIssue>,
    /// Code-only evidence runs in a scratch workspace; document evidence stays pure.
    pub code_evidence: Option<CodeEvidence<'a>>,
}

pub type CodeEvidence<'a> =
    Box<dyn Fn(&serde_json::Value, &serde_json::Value) -> Verdict + Send + Sync + 'a>;

/// How an artifact reads as documents (`review:artifact`, spec/08).
pub type Render<'a> = Box<dyn Fn(&serde_json::Value) -> Vec<RenderedDoc> + Send + Sync + 'a>;

/// The reviewer calls for one artifact kind (spec/15 §5).
pub struct Critique<'a> {
    pub reviewer: Prompt,
    /// Exact structured feature source slot, for logical (not serialization) quotes.
    /// Legacy plain-text review does not infer or unescape structured sources.
    pub literal_inputs: Option<serde_json::Value>,
    /// Explicit question-only candidate view for a nested projection/prose unit.
    pub literal_artifact: Option<serde_json::Value>,
    pub meaning: Option<applicability_meaning::Config<'a>>,
    /// A separate projection producer; None preserves combined legacy assessment.
    pub question_projector: Option<Prompt>,
    /// Optional complete instructions for a separately scoped question unit.
    pub question_reviewer: Option<Prompt>,
    /// Explicit packet mode requests a narrow semantic task in existing lenses.
    pub question_review: bool,
    pub lenses: Vec<String>,
    pub temperature: f32,
    pub budget: u32,
    /// `vision documents`, for the reviewer's task line.
    pub artifact_kind: String,
    /// Evidence kinds valid for this artifact (spec/15 §5.1 "Valid for").
    pub evidence_kinds: &'static [&'static str],
    /// The artifact as documents of sections (`review:artifact`, spec/08).
    pub render: Render<'a>,
    /// IDs that exist and are active, for evidence checks.
    pub active_ids: std::collections::BTreeSet<String>,
    /// What `missing_id` may name; `None` = every ID in the inputs. A layer's
    /// documents and diagrams owe citations only to that layer's own
    /// requirements and assumptions (G13a), not to earlier layers'.
    pub in_scope: Option<std::collections::BTreeSet<String>>,
}

/// One document of an artifact as the reviewer reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedDoc {
    pub name: String,
    /// Text before the first section (a title), never shuffled.
    pub head: String,
    pub sections: Vec<String>,
}

impl RenderedDoc {
    pub fn text(&self) -> String {
        std::iter::once(self.head.as_str())
            .chain(self.sections.iter().map(String::as_str))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// `review:artifact` for one lens call: documents and their sections in a
/// seeded order (spec/15 §5.4).
pub fn shuffled_text(docs: &[RenderedDoc], seed: u64) -> String {
    let mut docs = docs.to_vec();
    shuffle(&mut docs, seed);
    for (i, d) in docs.iter_mut().enumerate() {
        shuffle(
            &mut d.sections,
            seed.rotate_left(u32::try_from(i).unwrap_or(0) + 1),
        );
    }
    docs.iter()
        .map(RenderedDoc::text)
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// What a finding's evidence is checked against: the artifact as rendered,
/// the inputs it must honour and the IDs it cites.
pub fn evidence_context(
    docs: &[RenderedDoc],
    inputs: &str,
    active_ids: &std::collections::BTreeSet<String>,
) -> EvidenceContext {
    let ids = |text: &str| -> std::collections::BTreeSet<String> {
        crate::formats::trace::id_references(text)
            .into_iter()
            .map(|(id, _)| id)
            .chain(
                crate::formats::trace::trace_tags(text)
                    .into_iter()
                    .flat_map(|tag| tag.ids),
            )
            .collect()
    };
    let texts: Vec<(String, String)> = docs.iter().map(|d| (d.name.clone(), d.text())).collect();
    EvidenceContext {
        source_literals: Vec::new(),
        cited: texts.iter().flat_map(|(_, t)| ids(t)).collect(),
        docs: texts,
        active_ids: active_ids.clone(),
        in_scope: ids(inputs),
        inputs: inputs.to_string(),
        failing_checks: Vec::new(),
    }
}

pub(crate) fn contextual_evidence(
    docs: &[RenderedDoc],
    inputs: &str,
    active_ids: &std::collections::BTreeSet<String>,
    in_scope: Option<&std::collections::BTreeSet<String>>,
    scope: &str,
) -> EvidenceContext {
    let mut context = evidence_context(docs, inputs, active_ids);
    if let Some(in_scope) = in_scope {
        context.in_scope = in_scope.clone();
    }
    if let Some(story) = review_story(scope) {
        for (_, text) in &context.docs {
            for token in text.split(|c: char| !c.is_ascii_alphanumeric()) {
                if token
                    .strip_prefix("AC")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                {
                    let id = format!("{story}/{token}");
                    if context.active_ids.contains(&id) {
                        context.cited.insert(id);
                    }
                }
            }
        }
    }
    context
}

/// Add exact JSON string values without decoding arbitrary document text.
/// Feature renderers have one named document per whole-candidate/question unit.
/// Each value remains a separate lookup surface, preventing cross-field quotes.
pub(crate) fn augment_literal_evidence(
    context: &mut EvidenceContext,
    artifact: &serde_json::Value,
    inputs: Option<&serde_json::Value>,
    question_path: Option<&str>,
) {
    fn strings(value: &serde_json::Value) -> Vec<String> {
        let mut result = Vec::new();
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            match value {
                serde_json::Value::String(text) => result.push(text.clone()),
                serde_json::Value::Array(rows) => pending.extend(rows.iter().rev()),
                serde_json::Value::Object(fields) => pending.extend(fields.values().rev()),
                _ => {}
            }
        }
        result
    }
    let names: std::collections::BTreeSet<_> =
        context.docs.iter().map(|(name, _)| name.clone()).collect();
    if names.len() == 1 {
        let selected = match question_path {
            Some(path) => artifact.pointer(path),
            None => Some(artifact),
        };
        if let Some(selected) = selected {
            for name in names {
                context.docs.extend(
                    strings(selected)
                        .into_iter()
                        .map(|text| (name.clone(), text)),
                );
            }
        }
    }
    if let Some(inputs) = inputs {
        context.source_literals = strings(inputs);
    }
}

pub(crate) fn question_documents(
    artifact: &serde_json::Value,
    path: &str,
) -> Result<Vec<RenderedDoc>, CoreError> {
    let question = artifact
        .pointer(path)
        .ok_or_else(|| CoreError::Refused("selected review question disappeared".into()))?;
    Ok(vec![RenderedDoc {
        name: format!("operator question {path}"),
        head: format!("# Proposed operator question {path}; unanswered"),
        sections: vec![question.to_string()],
    }])
}

/// Evidence kinds valid per artifact (spec/15 §5.1 "Valid for"); `check` is
/// valid for any artifact.
pub const DOCUMENT_EVIDENCE: &[&str] = &["excerpt", "contradiction", "missing_id", "check"];
/// Proposed task plans have no executed checks; missing clauses use literal sources.
pub const LITERAL_EVIDENCE: &[&str] = &["excerpt", "contradiction"];

fn critic_schema(kind: &str) -> &'static str {
    match kind {
        "feature_tasks" => "feature_task_findings",
        "feature_assurance_classification" | "feature_question_unit" => {
            "feature_assurance_findings"
        }
        "feature_skill_applicability" => "feature_skill_findings",
        "feature_guard_applicability" => "feature_guard_findings",
        _ => "review_findings",
    }
}
pub const DIAGRAM_EVIDENCE: &[&str] = &["contradiction", "missing_id", "check"];
pub const ANALYSIS_EVIDENCE: &[&str] = &["contradiction", "check"];

/// What each lens asks (spec/15 §5.2), for `{{lens_instructions}}`.
pub fn lens_instructions(lens: &str) -> &'static str {
    match lens {
        "faithfulness" => {
            "Does the artifact say anything the inputs do not support, or omit something they require?"
        }
        "contradiction" => "Do two statements, or a statement and an input, conflict?",
        "gaps" => "What would an implementer need that is not stated?",
        "ambiguity" => "Which statements have no measurable meaning?",
        "scope" => {
            "Is each story a thin vertical slice within the approved design, with explicit dependencies and a viable walking skeleton?"
        }
        "completeness" => {
            "Can an implementer perform each task using its listed context, exact contracts and assigned tests without guessing missing behaviour?"
        }
        "testability" => "Which statements or ACs could no test check?",
        "edge_cases" => "Which inputs, states or failures are not handled?",
        "spec_conformance" => "Does the code do what the contract and AC say?",
        "interface_consistency" => "Do contract signatures, ER fields and sequence messages agree?",
        "prose" => {
            "Is the language clear, direct and appropriate for this document's audience? Use consistent project terminology. Cite concrete passages with vague, misleading, repetitive or unnecessarily complex prose and suggest a correction. Preserve identifiers, quotations, numbers, negation, obligations and exceptions. Distinguish proposed, implemented, verified and approved claims. Style preferences are minor/advisory; unsupported completion claims, changed meaning and ambiguous contractual behaviour can block. Do not invent project facts or universal punctuation bans. For operator questions, check plain English, one decision, useful distinct choices, an explained recommendation and the ability to write a different answer. A recommendation must preserve approved intent and must not silently resolve an ambiguity."
        }
        _ => "",
    }
}

fn stage_lens_instructions(kind: &str, lens: &str) -> &'static str {
    if kind == "feature_guard_applicability" {
        match lens {
            "faithfulness" => {
                "Does relevance follow original sources, the whole task and the declared guard purpose, subjects and triggers?"
            }
            "gaps" => {
                "Is a relevant declared requirement, qualification or owner decision missing? Fixture/proof qualification is a later gate."
            }
            "scope" => {
                "Invent no policy, sources or paths. Relevance cannot waive duties or grant coverage, fixture meaning, promotion, proof, approval or execution."
            }
            "testability" => {
                "Can relevance, traces and exact source references be checked? A declaration or labelled fixture is not execution evidence."
            }
            "prose" => {
                "Use clear complete plain English. Preserve meaning, numbers, negation and exceptions; style stays advisory."
            }
            _ => lens_instructions(lens),
        }
    } else if kind == "feature_skill_applicability" {
        match lens {
            "faithfulness" => {
                "Does relevance follow all original sources and the whole task, preserving literal clauses and qualifications?"
            }
            "gaps" => {
                "Is a relevant duty, qualification or owner decision missing? This unit cannot establish complete registry coverage."
            }
            "scope" => {
                "Invent no policy, sources or paths; grant no coverage, promotion, proof, approval or execution."
            }
            "testability" => {
                "Can relevance and source references be checked? Require no execution evidence from this proposal."
            }
            "prose" => {
                "Use clear complete plain English. Preserve meaning, numbers, negation and exceptions; style stays advisory."
            }
            _ => lens_instructions(lens),
        }
    } else if kind == "feature_assurance_classification" {
        match lens {
            "faithfulness" => {
                "Do domains and reasons follow cited behaviour, using the defined domain meanings and preserving source obligations?"
            }
            "gaps" => {
                "Any missing task/path, domain, requirement trace or owner question? Fixed schema rules are not owner decisions."
            }
            "scope" => {
                "Check every planned task/path; domains follow cited behaviour, not registry coverage. Add no writes, policy decisions, skill/guard coverage, proof, approval or execution."
            }
            "testability" => {
                "Can classification reasons and citations be checked? Require no implementation, executed tests, guard coverage or proof from this draft."
            }
            "prose" => {
                "Check clear, complete plain English and consistent terms. Preserve cited meaning, numbers, negation and exceptions. Flag false coverage/approval claims; style is advisory."
            }
            _ => lens_instructions(lens),
        }
    } else if kind == "feature_tasks" && lens == "prose" {
        "Review task prose for the implementer: clear, complete plain English and consistent project terms. Preserve signatures, test identities, citations, numbers, negation, duties and exceptions. Flag misleading completion/approval claims or changed contract meaning. Style preferences stay advisory; no invented facts or blanket punctuation rules."
    } else {
        lens_instructions(lens)
    }
}

/// The lens is the one that was asked for (spec/05 README `review_findings`).
struct LensCheck(String);

impl qboot_model::SemanticValidator<serde_json::Value> for LensCheck {
    fn validate(&self, value: &serde_json::Value) -> Vec<qboot_model::Issue> {
        crate::validators::review_findings(value, &self.0)
            .into_iter()
            .map(|i| qboot_model::Issue::new(i.path, i.message))
            .collect()
    }
}

/// The section-shuffle seed of one lens call: stable per run (spec/15 §5.4).
pub fn lens_seed(run_id: &str, lens: &str) -> u64 {
    let h = sha256_hex(format!("{run_id}/{lens}").as_bytes());
    u64::from_str_radix(&h[..16], 16).unwrap_or(0)
}

/// Shuffle `items` with a seeded generator (xorshift; order matters, not quality).
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut x = seed | 1;
    for i in (1..items.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let j = usize::try_from(x % (i as u64 + 1)).unwrap_or(0);
        items.swap(i, j);
    }
}

fn evidence_text(e: &serde_json::Value) -> (String, String, Option<String>) {
    let s = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let kind = s("kind");
    match kind.as_str() {
        "excerpt" => {
            let x = s("excerpt");
            (kind, format!("\"{x}\""), Some(x))
        }
        "contradiction" => {
            let x = s("excerpt");
            let against = s("against");
            let shown = if crate::formats::trace::is_id(&against) {
                against
            } else {
                format!("\"{against}\"")
            };
            (kind, format!("\"{x}\" vs {shown}"), Some(x))
        }
        "missing_id" => (kind, format!("{} is not cited", s("id")), None),
        "counterexample" => (kind, format!("test {}", s("test_name")), None),
        "check" => (kind, format!("check {}", s("check")), None),
        _ => (kind, e.to_string(), None),
    }
}

/// One lens call: blind (inputs and the artifact only, spec/15 §3.2), then
/// every finding's evidence verified.
async fn critique_lens(
    client: &Client,
    spec: &Spec<'_>,
    c: &Critique<'_>,
    lens: &str,
    (docs, evidence, artifact, question_path): (
        &[RenderedDoc],
        &EvidenceContext,
        &serde_json::Value,
        Option<&str>,
    ),
    events: &EventSink,
    cancel: CancellationToken,
) -> Result<AssessedLens, CoreError> {
    let slots = ReviewSlots {
        inputs: spec.inputs.clone(),
        artifact: shuffled_text(docs, lens_seed(&spec.run_id, lens)),
        digest: "(none)".into(),
        ledger: "(none)".into(),
    };
    let params = Params {
        values: vec![
            ("lens", lens.to_string()),
            (
                "lens_instructions",
                stage_lens_instructions(spec.kind, lens).to_string(),
            ),
            ("artifact_kind", c.artifact_kind.clone()),
            ("project_name", spec.project_name.clone()),
            ("layer", spec.scope.clone()),
            ("story_id", review_story(&spec.scope).unwrap_or("").into()),
        ],
    }
    .with_project(spec.project);
    let selected = question_path
        .and(c.question_reviewer.as_ref())
        .unwrap_or(&c.reviewer);
    let mut reviewer = selected.clone();
    let question_review =
        c.question_review && (!feature_questions(spec.kind) || question_path.is_some());
    if question_review && c.question_reviewer.is_none() {
        reviewer.system.push('\n');
        reviewer
            .system
            .push_str(crate::operator_question::review_instructions(lens));
    }
    let assessed = question_review && lens == "prose";
    if assessed {
        let reserve = match question_path {
            Some(path) => question_assessment::question_output_reserve(artifact, path)
                .map_err(CoreError::Refused)?,
            None => question_assessment::output_reserve(artifact),
        };
        if reserve > selected.max_tokens {
            return Err(CoreError::OverBudget {
                tokens: reserve,
                budget: selected.max_tokens,
                slots: vec![crate::context::SlotUsage {
                    name: "complete question assessment output".into(),
                    priority: 1,
                    tokens: reserve,
                    truncated: false,
                }],
            });
        }
        reviewer.system.push('\n');
        if c.question_reviewer.is_none() {
            reviewer.system.push_str(question_assessment::INSTRUCTIONS);
        }
        if let Some(path) = question_path {
            reviewer.system.push_str(&format!("\nThis unit contains only the original candidate question {path}. Return exactly one question_check for that exact pointer, covering every option. Other draft questions and sections are outside this unit; do not invent or assess them. Keep explanations concise and complete."));
        }
    }
    if spec.kind == "feature_assurance_classification" && question_path.is_none() {
        reviewer.system.push_str(&format!(
            "\nRequired classification lens: {lens}\n{}",
            stage_lens_instructions(spec.kind, lens)
        ));
    }
    if matches!(
        spec.kind,
        "feature_skill_applicability" | "feature_guard_applicability"
    ) && question_path.is_none()
    {
        let subject = if spec.kind == "feature_guard_applicability" {
            "guard"
        } else {
            "skill"
        };
        reviewer.system.push_str(&format!(
            "\nRequired {subject} applicability lens: {lens}\n{}",
            stage_lens_instructions(spec.kind, lens)
        ));
    }
    let budget = c
        .budget
        .min(client.config().prompt_budget(selected.max_tokens));
    let asm = crate::context::assemble(spec.project, &reviewer, &params, Some(&slots), budget)?;
    crate::context::require_inputs(spec.project, &spec.metadata_inputs, &asm.metadata_inputs)?;
    let req = ChatRequest {
        role: selected.role.clone(),
        system: asm.system,
        user: asm.user,
        schema: Some(
            if assessed {
                "question_assessment"
            } else {
                critic_schema(spec.kind)
            }
            .into(),
        ),
        temperature: if question_path.is_some() && c.question_reviewer.is_some() {
            selected.temperature
        } else {
            c.temperature
        },
        max_tokens: selected.max_tokens,
    };
    let validation: Box<dyn qboot_model::SemanticValidator<serde_json::Value> + '_> = if assessed {
        match question_path {
            Some(path) => Box::new(question_assessment::ScopedCheck(artifact, path)),
            None => Box::new(question_assessment::Check(artifact)),
        }
    } else {
        Box::new(LensCheck(lens.to_string()))
    };
    let validation = feature_admission::wrap(
        spec.kind,
        validation,
        evidence,
        c.evidence_kinds,
        assessed.then_some(feature_admission::Projection {
            artifact,
            inputs: &spec.inputs,
            path: question_path,
        }),
    );
    let (response, call_id, retained_critic) =
        if spec.kind == critic_refinement::KIND && question_path.is_none() {
            let unit = critic_refinement::Unit {
                project: spec.project,
                scope: &spec.scope,
                metadata: &spec.metadata_inputs,
                frozen: &spec.frozen_inputs,
                inputs: &spec.inputs,
                artifact,
                evidence,
                lens,
                input_limit: spec.input_limit,
            };
            let admitted = unit.run(client, req, events, cancel).await?;
            (
                admitted.logical_response,
                admitted.call_id,
                Some(admitted.record),
            )
        } else {
            let r = client
                .chat_json_with_limits::<serde_json::Value>(
                    req,
                    validation.as_ref(),
                    events,
                    cancel,
                    qboot_model::CallLimits {
                        scope: Some(&spec.scope),
                        input_tokens: spec.input_limit,
                    },
                )
                .await
                .map_err(|e| CoreError::Model(e.to_string(), e.code()))?;
            (r.value, r.call_id.0, None)
        };
    let (assessment, derived) = if assessed {
        let (record, findings) = match question_path {
            Some(path) => question_assessment::derive_question(
                &response,
                artifact,
                &spec.inputs,
                &call_id,
                path,
            ),
            None => question_assessment::derive(&response, artifact, &spec.inputs, &call_id),
        }
        .map_err(CoreError::Refused)?;
        (Some(record), findings)
    } else {
        (None, Vec::new())
    };
    // Only checks derived from this exact response/candidate may back evidence.
    let mut local_evidence = evidence.clone();
    if let Some(a) = &assessment {
        local_evidence.failing_checks = a.derived_checks.clone();
    }
    let findings = response
        .get("findings")
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default();
    let mut found: Vec<_> = findings
        .iter()
        .enumerate()
        .map(|(index, f)| {
            let s = |k: &str| {
                f.get(k)
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
            };
            let e = f.get("evidence").cloned().unwrap_or_default();
            let (evidence_kind, shown, excerpt) = evidence_text(&e);
            let verdict = if c.evidence_kinds.contains(&evidence_kind.as_str()) {
                if evidence_kind == "counterexample" {
                    spec.code_evidence.as_ref().map_or_else(
                        || Verdict::Dropped("no code evidence runner applies".into()),
                        |check| check(&e, artifact),
                    )
                } else {
                    crate::evidence::verify(&e, &local_evidence)
                }
            } else {
                Verdict::Dropped(format!(
                    "{evidence_kind} evidence does not apply to {} (spec/15 §5.1)",
                    c.artifact_kind
                ))
            };
            FindingRecord {
                lens: lens.to_string(),
                call_id: call_id.clone(),
                refinement_call_ids: retained_critic
                    .as_ref()
                    .and_then(|critic| critic.refinement.as_ref())
                    .map(|record| {
                        record
                            .fields
                            .iter()
                            .filter(|field| {
                                field.field_path.starts_with(&format!("/findings/{index}/"))
                            })
                            .map(|field| field.call_id.clone())
                            .collect()
                    })
                    .unwrap_or_default(),
                severity: match s("severity").as_deref() {
                    Some("blocking") => Severity::Blocking,
                    Some("major") => Severity::Major,
                    _ => Severity::Minor,
                },
                claim: s("claim").unwrap_or_default(),
                evidence_kind,
                evidence: shown,
                excerpt,
                verdict,
                counterexample_json: (e.get("kind").and_then(|v| v.as_str())
                    == Some("counterexample"))
                .then(|| e.to_string()),
                // Small models sometimes copy the field names in as values.
                fix: s("fix")
                    .filter(|f| !matches!(f.to_lowercase().as_str(), "fix" | "question_for_user")),
                question: f
                    .get("question_for_user")
                    .and_then(|q| q.get("question"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string),
                question_prompt: f
                    .get("question_for_user")
                    .cloned()
                    .and_then(|q| serde_json::from_value(q).ok()),
            }
        })
        .collect();
    found.extend(derived);
    let feature_critic = if let Some(record) = retained_critic {
        Some(record)
    } else if feature_kind(spec.kind) && question_path.is_none() {
        Some(FeatureCritic::capture_for(
            spec.kind,
            lens,
            &call_id,
            &response,
            artifact,
            &local_evidence,
        )?)
    } else {
        None
    };
    Ok(AssessedLens {
        findings: found,
        assessment,
        feature_critic,
    })
}

struct AssessedLens {
    findings: Vec<FindingRecord>,
    assessment: Option<question_assessment::AssessmentRecord>,
    feature_critic: Option<FeatureCritic>,
}

pub enum End {
    Accepted {
        value: serde_json::Value,
        ledger: Ledger,
    },
    Escalated {
        value: Option<serde_json::Value>,
        ledger: Ledger,
    },
}

/// What changed between two artifacts, one line (never their text).
pub fn change_summary(before: Option<&serde_json::Value>, after: &serde_json::Value) -> String {
    let Some(before) = before else {
        return "first draft".into();
    };
    let Some(obj) = after.as_object() else {
        return "replaced the artifact".into();
    };
    let mut parts = Vec::new();
    for (k, v) in obj {
        let old = before.get(k);
        if old == Some(v) {
            continue;
        }
        match (old.and_then(|o| o.as_array()), v.as_array()) {
            (Some(o), Some(n)) => {
                let changed = o.iter().zip(n).filter(|(a, b)| a != b).count();
                let mut bits = Vec::new();
                if changed > 0 {
                    bits.push(format!("{changed} changed"));
                }
                if n.len() > o.len() {
                    bits.push(format!("{} added", n.len() - o.len()));
                }
                if o.len() > n.len() {
                    bits.push(format!("{} removed", o.len() - n.len()));
                }
                parts.push(format!("{k}: {}", bits.join(", ")));
            }
            _ => parts.push(format!("{k} changed")),
        }
    }
    if parts.is_empty() {
        "no change".into()
    } else {
        parts.join("; ")
    }
}

/// Who made the artifact about to be checked.
struct Made {
    role: String,
    call_id: String,
    /// The artifact it replaced (none for the Author's first draft).
    before: Option<serde_json::Value>,
}

fn record_attempt(
    n: u32,
    made: &Made,
    value: &serde_json::Value,
    step: &str,
    artifact: &str,
    issues: &[SemanticIssue],
) -> AttemptRecord {
    let digest = digest_from(step, artifact, issues);
    AttemptRecord {
        n,
        role: made.role.clone(),
        call_id: made.call_id.clone(),
        artifact_hash: artifact_hash(value),
        summary: if made.role == "user" {
            "edited by hand".into()
        } else {
            change_summary(made.before.as_ref(), value)
        },
        failing_checks: u32::try_from(issues.len()).unwrap_or(u32::MAX),
        signature: (!issues.is_empty()).then(|| digest.signature()),
        passed: issues.is_empty(),
        digest: issues
            .iter()
            .map(|i| {
                format!(
                    "{} {}: {}",
                    i.code,
                    if i.path.is_empty() { "/" } else { &i.path },
                    i.message
                )
            })
            .collect(),
        lenses: Vec::new(),
        findings: Vec::new(),
        question_assessments: Vec::new(),
        feature_critics: Vec::new(),
        meaning_assessments: Vec::new(),
    }
}

/// Run the loop: Author (or resume) → Precheck → Verify → Repair …, until the
/// artifact passes or a stop rule escalates. Model errors on the Author call
/// are returned (there is nothing to review yet); later ones escalate.
pub async fn run(
    client: &Client,
    mut spec: Spec<'_>,
    events: &EventSink,
    cancel: CancellationToken,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<End, CoreError> {
    let frozen_scope = crate::execution::requires_frozen_inputs(spec.kind, &spec.scope)?;
    if let Some((ledger, _)) = &spec.resume
        && (feature_kind(spec.kind)
            || feature_kind(&ledger.kind)
            || ledger.scope.starts_with("feature-design:"))
        && (ledger.kind != spec.kind
            || ledger.scope != spec.scope
            || ledger.artifact != spec.artifact
            || ledger.run_id != spec.run_id
            || ledger.author_role != spec.author_role
            || spec.frozen_inputs.is_none()
            || ledger.frozen_inputs != spec.frozen_inputs
            || ledger.metadata_inputs != spec.metadata_inputs)
    {
        return Err(CoreError::Refused(
            "a resumed feature review must retain its exact identity and input witnesses".into(),
        ));
    }
    let decision_must_stop = frozen_scope
        || matches!(
            spec.kind,
            "code_change" | "question_framing" | "question_batch"
        );
    let parameters = Params {
        values: vec![
            ("layer", spec.scope.clone()),
            (
                "task_id",
                spec.scope
                    .strip_prefix("code:")
                    .and_then(|s| s.split(':').next())
                    .unwrap_or("")
                    .into(),
            ),
            ("story_id", review_story(&spec.scope).unwrap_or("").into()),
        ],
    };
    crate::context::merge_inputs(
        &mut spec.metadata_inputs,
        crate::context::declared_inputs(spec.project, &spec.repairer, &parameters)?,
    )?;
    if let Some(critique) = &spec.critique {
        crate::context::merge_inputs(
            &mut spec.metadata_inputs,
            crate::context::declared_inputs(spec.project, &critique.reviewer, &parameters)?,
        )?;
        if let Some(reviewer) = &critique.question_reviewer {
            crate::context::merge_inputs(
                &mut spec.metadata_inputs,
                crate::context::declared_inputs(spec.project, reviewer, &parameters)?,
            )?;
        }
        if let Some(projector) = &critique.question_projector {
            crate::context::merge_inputs(
                &mut spec.metadata_inputs,
                crate::context::declared_inputs(spec.project, projector, &parameters)?,
            )?;
        }
    }
    let report_lens = |state: ReviewState, attempt: u32, failing: u32, lens: Option<&str>| {
        progress(Progress {
            run_id: spec.run_id.clone(),
            artifact: spec.artifact.clone(),
            state,
            attempt,
            max_attempts: spec.max_attempts,
            failing,
            lens: lens.map(str::to_string),
        });
    };
    let report =
        |state: ReviewState, attempt: u32, failing: u32| report_lens(state, attempt, failing, None);
    let mut made_by: Option<Made>;
    let (mut ledger, mut current) = match spec.resume.clone() {
        Some((mut ledger, value)) => {
            ledger.metadata_inputs = spec.metadata_inputs.clone();
            ledger.status = ReviewStatus::NeedsHuman;
            ledger.stop = None;
            ledger.finished_at = None;
            // A fix by hand is a new attempt; a retry with a note repairs the
            // artifact as it is.
            made_by = spec.resume_by_user.then(|| Made {
                role: "user".into(),
                call_id: String::new(),
                before: None,
            });
            (ledger, value)
        }
        None => {
            #[cfg(unix)]
            crate::execution::publication::require_metadata(
                &spec.project.root,
                &spec.metadata_inputs,
            )?;
            if frozen_scope
                && spec
                    .frozen_inputs
                    .as_ref()
                    .is_none_or(|w| !w.matches_fresh(&spec.project.root))
            {
                return Err(CoreError::Refused(
                    "execution inputs changed before the author call".into(),
                ));
            }
            report(ReviewState::Author, 1, 0);
            let r = client
                .chat_json_with_limits::<serde_json::Value>(
                    spec.author.clone(),
                    spec.author_admission.as_deref().unwrap_or(&NoValidation),
                    events,
                    cancel.clone(),
                    qboot_model::CallLimits {
                        scope: Some(&spec.scope),
                        input_tokens: spec.input_limit,
                    },
                )
                .await
                .map_err(|e| CoreError::Model(e.to_string(), e.code()))?;
            made_by = Some(Made {
                role: spec.author_role.clone(),
                call_id: r.call_id.0.clone(),
                before: None,
            });
            let ledger = Ledger {
                source_authority: None,
                publication_inputs: Default::default(),
                written_outputs: Default::default(),
                removed_outputs: Default::default(),
                run_id: spec.run_id.clone(),
                artifact: spec.artifact.clone(),
                kind: spec.kind.into(),
                author_role: spec.author_role.clone(),
                scope: spec.scope.clone(),
                started_at: crate::engine::now_rfc3339(),
                max_attempts: spec.max_attempts,
                attempts: Vec::new(),
                status: ReviewStatus::NeedsHuman,
                stop: None,
                notes: Vec::new(),
                finished_at: None,
                frozen_hashes: Default::default(),
                frozen_inputs: spec.frozen_inputs.clone(),
                frozen_outputs: Default::default(),
                metadata_inputs: spec.metadata_inputs.clone(),
                plan_ids: (spec.scope == crate::sprint0::proposal::SCOPE)
                    .then(|| spec.project.ids.clone()),
            };
            (ledger, r.value)
        }
    };
    ledger.publication_inputs.clear();
    ledger.source_authority = spec
        .project
        .catalogue
        .as_ref()
        .map(|_| {
            crate::knowledge::catalogue::Catalogue::review_context(&spec.project.state, &ledger)
        })
        .transpose()?;
    loop {
        let n = u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX);
        if spec.kind == "code_change" && awaiting_operator_decision(&ledger) {
            ledger.stop = Some(StopReason::OperatorDecision);
            ledger.finished_at = Some(crate::engine::now_rfc3339());
            report(ReviewState::Escalate, n, 1);
            return Ok(End::Escalated {
                value: Some(current),
                ledger,
            });
        }

        if crate::execution::require_current(&ledger, &spec.project.root).is_err() {
            ledger.stop = Some(StopReason::FrozenInput);
            ledger.notes.push("Design, policy or workspace inputs changed; restore the recorded inputs or start a newly reviewed task.".into());
            ledger.finished_at = Some(crate::engine::now_rfc3339());
            report(ReviewState::Escalate, n, 1);
            return Ok(End::Escalated {
                value: Some(current),
                ledger,
            });
        }
        // Precheck, then Verify (never while Precheck fails).
        let check = |value: &serde_json::Value| {
            let issues = (spec.precheck)(value);
            if issues.is_empty() {
                let mut issues = (spec.verify)(value);
                if crate::execution::require_current(&ledger, &spec.project.root).is_err() {
                    issues.push(crate::code_loop::issue(
                        "code.frozen_input",
                        &spec.artifact,
                        "execution inputs changed during verification",
                    ));
                }
                ("verify", issues)
            } else {
                ("precheck", issues)
            }
        };
        let issues = match made_by.take() {
            Some(made) => {
                report(ReviewState::Precheck, n + 1, 0);
                let (step, mut issues) = if spec.kind == "code_change"
                    && current.get("dispute").is_some()
                    && made.role != "repairer"
                {
                    (
                        "precheck",
                        vec![SemanticIssue {
                            code: "code.invalid_dispute".into(),
                            path: spec.artifact.clone(),
                            message: "only the repairer can dispute a frozen test".into(),
                        }],
                    )
                } else {
                    check(&current)
                };
                let mut rec = record_attempt(n + 1, &made, &current, step, &spec.artifact, &issues);
                // This small stage must repair the candidate, not seek another
                // verdict on the same work. Retain the real repair call without
                // inventing a new critique or discarding earlier negative evidence.
                if matches!(
                    spec.kind,
                    "feature_assurance_classification"
                        | "feature_skill_applicability"
                        | "feature_guard_applicability"
                ) && ledger
                    .attempts
                    .iter()
                    .any(|a| a.artifact_hash == rec.artifact_hash)
                {
                    let cycle = vec![crate::code_loop::issue(
                        "review.cycle",
                        &spec.artifact,
                        "unchanged repair cannot resolve an earlier review",
                    )];
                    ledger.attempts.push(record_attempt(
                        n + 1,
                        &made,
                        &current,
                        "precheck",
                        &spec.artifact,
                        &cycle,
                    ));
                    ledger.stop = Some(StopReason::Cycle);
                    ledger.notes.push(
                        "A repair returned a previously reviewed classification; its earlier evidence remains unresolved.".into(),
                    );
                    ledger.finished_at = Some(crate::engine::now_rfc3339());
                    report(ReviewState::Escalate, n + 1, 1);
                    return Ok(End::Escalated {
                        value: Some(current),
                        ledger,
                    });
                }
                // Critique only when every deterministic check passes (spec/15 §1).
                if issues.is_empty()
                    && let Some(c) = &spec.critique
                {
                    report(ReviewState::Critique, n + 1, 0);
                    let docs = (c.render)(&current);
                    let mut ctx = contextual_evidence(
                        &docs,
                        &spec.inputs,
                        &c.active_ids,
                        c.in_scope.as_ref(),
                        &spec.scope,
                    );
                    if feature_kind(spec.kind) {
                        augment_literal_evidence(
                            &mut ctx,
                            c.literal_artifact.as_ref().unwrap_or(&current),
                            c.literal_inputs.as_ref(),
                            None,
                        );
                    }
                    let mut found = Vec::new();
                    let mut assessments = Vec::new();
                    let mut feature_critics = Vec::new();
                    let mut completed_lenses = Vec::new();
                    let mut units: Vec<_> =
                        c.lenses.iter().map(|lens| (lens.clone(), None)).collect();
                    if feature_questions(spec.kind) && c.question_review {
                        for n in 0..current["questions"].as_array().map_or(0, Vec::len) {
                            units.push(("prose".into(), Some(format!("/questions/{n}"))));
                        }
                    }
                    for (lens, question_path) in &units {
                        if crate::execution::require_current(&ledger, &spec.project.root).is_err() {
                            break;
                        }
                        report_lens(ReviewState::Critique, n + 1, 0, Some(lens));
                        let scoped_docs = if let Some(path) = question_path {
                            Some(question_documents(&current, path)?)
                        } else {
                            None
                        };
                        let mut scoped_evidence = scoped_docs
                            .as_ref()
                            .map(|docs| evidence_context(docs, &spec.inputs, &c.active_ids));
                        if let (Some(evidence), Some(scope)) = (&mut scoped_evidence, &c.in_scope) {
                            evidence.in_scope = scope.clone();
                        }
                        if feature_kind(spec.kind)
                            && let Some(evidence) = &mut scoped_evidence
                        {
                            augment_literal_evidence(
                                evidence,
                                &current,
                                c.literal_inputs.as_ref(),
                                question_path.as_deref(),
                            );
                        }
                        let result = if let Some(path) = question_path
                            .as_deref()
                            .filter(|_| c.question_projector.is_some())
                        {
                            question_assessment::split::run(
                                client,
                                &spec,
                                c,
                                &current,
                                path,
                                events,
                                cancel.clone(),
                            )
                            .await
                        } else {
                            critique_lens(
                                client,
                                &spec,
                                c,
                                lens,
                                (
                                    scoped_docs.as_deref().unwrap_or(&docs),
                                    scoped_evidence.as_ref().unwrap_or(&ctx),
                                    &current,
                                    question_path.as_deref(),
                                ),
                                events,
                                cancel.clone(),
                            )
                            .await
                        };
                        match result {
                            Ok(f) => {
                                found.extend(f.findings);
                                assessments.extend(f.assessment);
                                feature_critics.extend(f.feature_critic);
                                if question_path.is_none() {
                                    completed_lenses.push(lens.clone());
                                }
                            }
                            Err(CoreError::Model(_, "model.cancelled")) => {
                                return Err(CoreError::Model(
                                    "the call was cancelled".into(),
                                    "model.cancelled",
                                ));
                            }
                            Err(CoreError::Model(message, code)) => {
                                report(ReviewState::Escalate, n + 1, 0);
                                rec.lenses = c.lenses.clone();
                                if feature_kind(spec.kind) || spec.input_limit.is_some() {
                                    rec.lenses = completed_lenses;
                                    rec.passed = false;
                                }
                                rec.findings = found;
                                rec.question_assessments = assessments;
                                rec.feature_critics = feature_critics;
                                ledger.attempts.push(rec);
                                ledger.stop = Some(if code == "model.input_budget" {
                                    StopReason::TooLarge
                                } else {
                                    StopReason::ModelFailure
                                });
                                ledger.notes.push(format!(
                                    "model error ({lens} review): {message} ({code})"
                                ));
                                ledger.finished_at = Some(crate::engine::now_rfc3339());
                                return Ok(End::Escalated {
                                    value: Some(current),
                                    ledger,
                                });
                            }
                            Err(e @ CoreError::OverBudget { .. }) => {
                                report(ReviewState::Escalate, n + 1, 0);
                                rec.lenses = c.lenses.clone();
                                if feature_kind(spec.kind) || spec.input_limit.is_some() {
                                    rec.lenses = completed_lenses;
                                    rec.passed = false;
                                }
                                rec.findings = found;
                                rec.question_assessments = assessments;
                                rec.feature_critics = feature_critics;
                                ledger.attempts.push(rec);
                                ledger.stop = Some(StopReason::TooLarge);
                                ledger.notes.push(format!("{lens} review not sent: {e}"));
                                ledger.finished_at = Some(crate::engine::now_rfc3339());
                                return Ok(End::Escalated {
                                    value: Some(current),
                                    ledger,
                                });
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    issues = found
                        .iter()
                        .filter(|f| {
                            f.blocks() || (decision_must_stop && f.needs_operator(spec.kind))
                        })
                        .map(FindingRecord::issue)
                        .collect();
                    rec = AttemptRecord {
                        lenses: if feature_kind(spec.kind) {
                            completed_lenses
                        } else {
                            c.lenses.clone()
                        },
                        findings: found,
                        question_assessments: assessments,
                        feature_critics,
                        ..record_attempt(
                            n + 1,
                            &made,
                            &current,
                            "critique",
                            &spec.artifact,
                            &issues,
                        )
                    };
                }
                if matches!(
                    spec.kind,
                    "feature_skill_applicability" | "feature_guard_applicability"
                ) && issues.is_empty()
                {
                    let config = spec
                        .critique
                        .as_ref()
                        .and_then(|c| c.meaning.as_ref())
                        .ok_or_else(|| {
                            CoreError::Refused("Independent meaning checks are required.".into())
                        })?;
                    match applicability_meaning::run(
                        client,
                        &spec,
                        &ledger,
                        config,
                        &current,
                        events,
                        cancel.clone(),
                    )
                    .await
                    {
                        Ok(records) => {
                            for record in &records {
                                let response = record.response()?;
                                let ruling = record.ruling()?;
                                if ruling != "supported" {
                                    issues.push(crate::code_loop::issue(
                                        if ruling == "uncertain" {
                                            "applicability.uncertain"
                                        } else {
                                            "applicability.unsupported"
                                        },
                                        &record.field,
                                        response["explanation"]
                                            .as_str()
                                            .unwrap_or("Meaning not established."),
                                    ));
                                }
                            }
                            rec = AttemptRecord {
                                lenses: rec.lenses,
                                findings: rec.findings,
                                question_assessments: rec.question_assessments,
                                feature_critics: rec.feature_critics,
                                meaning_assessments: records,
                                ..record_attempt(
                                    n + 1,
                                    &made,
                                    &current,
                                    "meaning",
                                    &spec.artifact,
                                    &issues,
                                )
                            };
                        }
                        Err(e) => {
                            if matches!(&e, CoreError::Model(_, "model.cancelled")) {
                                return Err(e);
                            }
                            rec.passed = false;
                            ledger.attempts.push(rec);
                            ledger.stop = Some(
                                if matches!(
                                    &e,
                                    CoreError::Model(_, "model.input_budget")
                                        | CoreError::OverBudget { .. }
                                ) {
                                    StopReason::TooLarge
                                } else {
                                    StopReason::ModelFailure
                                },
                            );
                            ledger
                                .notes
                                .push(format!("Independent meaning check did not complete: {e}"));
                            ledger.finished_at = Some(crate::engine::now_rfc3339());
                            return Ok(End::Escalated {
                                value: Some(current),
                                ledger,
                            });
                        }
                    }
                }
                if crate::execution::require_current(&ledger, &spec.project.root).is_err() {
                    issues.push(crate::code_loop::issue(
                        "code.frozen_input",
                        &spec.artifact,
                        "execution inputs changed during review",
                    ));
                    rec = AttemptRecord {
                        lenses: rec.lenses,
                        findings: rec.findings,
                        question_assessments: rec.question_assessments,
                        feature_critics: rec.feature_critics,
                        meaning_assessments: rec.meaning_assessments,
                        ..record_attempt(
                            n + 1,
                            &made,
                            &current,
                            "freshness",
                            &spec.artifact,
                            &issues,
                        )
                    };
                }
                ledger.attempts.push(rec);
                let immediate = if issues.iter().any(|i| i.code == "ids.exhausted")
                    || (spec.kind == "task_cards"
                        && spec.project.ids.check_capacity("TASK", 1).is_err()
                        && issues.iter().any(|i| i.code == "task_cards.ids_exhausted"))
                {
                    Some(StopReason::IdCapacity)
                } else if issues.iter().any(|i| i.code == "code.frozen_input") {
                    Some(StopReason::FrozenInput)
                } else if issues.iter().any(|i| i.code == "applicability.uncertain") {
                    ledger
                        .notes
                        .push("Meaning is uncertain; no policy or owner answer inferred.".into());
                    Some(StopReason::MeaningUncertain)
                } else if issues.iter().any(|i| i.code == "code.dispute") {
                    Some(StopReason::TestDispute)
                } else if decision_must_stop && awaiting_operator_decision(&ledger) {
                    Some(StopReason::OperatorDecision)
                } else if ledger.attempts.last().is_some_and(|a| {
                    a.findings
                        .iter()
                        .any(|f| f.blocks() && f.evidence_kind == "counterexample")
                }) {
                    Some(StopReason::Counterexample)
                } else {
                    None
                };
                if let Some(stop) = immediate {
                    ledger.stop = Some(stop);
                    ledger.finished_at = Some(crate::engine::now_rfc3339());
                    report(
                        ReviewState::Escalate,
                        n + 1,
                        u32::try_from(issues.len()).unwrap_or(u32::MAX),
                    );
                    return Ok(End::Escalated {
                        value: Some(current),
                        ledger,
                    });
                }
                if issues.is_empty() {
                    report(ReviewState::Accept, n + 1, 0);
                    ledger.status = ReviewStatus::Accepted;
                    ledger.finished_at = Some(crate::engine::now_rfc3339());
                    return Ok(End::Accepted {
                        value: current,
                        ledger,
                    });
                }
                if let Some(stop) = stop_rule(&ledger.attempts, ledger.max_attempts) {
                    report(
                        ReviewState::Escalate,
                        n + 1,
                        u32::try_from(issues.len()).unwrap_or(u32::MAX),
                    );
                    ledger.stop = Some(stop);
                    ledger.finished_at = Some(crate::engine::now_rfc3339());
                    return Ok(End::Escalated {
                        value: Some(current),
                        ledger,
                    });
                }
                issues
            }
            // Resumed without a new artifact: repair what the user chose, or
            // what failed last (deterministic checks, else blocking findings).
            None if !spec.repair_first.is_empty() => spec.repair_first.clone(),
            None => {
                let issues = check(&current).1;
                if issues.is_empty() {
                    ledger
                        .attempts
                        .last()
                        .map(|a| {
                            a.findings
                                .iter()
                                .filter(|f| {
                                    f.blocks()
                                        || (decision_must_stop && f.needs_operator(spec.kind))
                                })
                                .map(FindingRecord::issue)
                                .collect()
                        })
                        .unwrap_or_default()
                } else {
                    issues
                }
            }
        };
        if issues.iter().any(|i| i.code == "ids.exhausted")
            || (spec.kind == "task_cards"
                && spec.project.ids.check_capacity("TASK", 1).is_err()
                && issues.iter().any(|i| i.code == "task_cards.ids_exhausted"))
        {
            capacity_failed(&mut ledger, &issues);
            report(
                ReviewState::Escalate,
                u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX),
                u32::try_from(issues.len()).unwrap_or(u32::MAX),
            );
            return Ok(End::Escalated {
                value: Some(current),
                ledger,
            });
        }
        let n = u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX);
        let failing = u32::try_from(issues.len()).unwrap_or(u32::MAX);
        // Repair: a fresh call with the digest and ledger, never earlier messages.
        report(ReviewState::Repair, n + 1, failing);
        let mut ledger_lines = ledger_text(&ledger.attempts);
        for note in &ledger.notes {
            ledger_lines.push_str(&format!("\nNote from the user: {note}"));
        }
        let slots = ReviewSlots {
            inputs: spec.inputs.clone(),
            artifact: if matches!(
                spec.kind,
                "feature_assurance"
                    | "feature_tasks"
                    | "feature_assurance_classification"
                    | "feature_skill_applicability"
                    | "feature_guard_applicability"
            ) {
                current.to_string()
            } else {
                serde_json::to_string_pretty(&current).unwrap_or_default()
            },
            digest: digest_text(&issues),
            ledger: ledger_lines,
        };
        let params = Params {
            values: vec![
                ("artifact_kind", spec.kind_text.to_string()),
                ("project_name", spec.project_name.clone()),
                ("attempt", (n + 1).to_string()),
                ("max_attempts", ledger.max_attempts.to_string()),
                ("layer", spec.scope.clone()),
                ("story_id", review_story(&spec.scope).unwrap_or("").into()),
            ],
        }
        .with_project(spec.project);
        let asm = match crate::context::assemble(
            spec.project,
            &spec.repairer,
            &params,
            Some(&slots),
            spec.repair_budget,
        ) {
            Ok(asm) => asm,
            // Nothing is lost: the artifact waits for the human (spec/15 §3.4).
            Err(e @ CoreError::OverBudget { .. }) => {
                report(ReviewState::Escalate, n, failing);
                ledger.stop = Some(StopReason::TooLarge);
                ledger.notes.push(format!("repair not sent: {e}"));
                ledger.finished_at = Some(crate::engine::now_rfc3339());
                return Ok(End::Escalated {
                    value: Some(current),
                    ledger,
                });
            }
            Err(e) => return Err(e),
        };
        crate::context::require_inputs(spec.project, &spec.metadata_inputs, &asm.metadata_inputs)?;
        let req = ChatRequest {
            role: spec.repairer.role.clone(),
            system: asm.system,
            user: asm.user,
            // A stage can keep its durable artifact kind while requiring a
            // narrower response schema (e.g. audit ruling versus dispute).
            schema: Some(
                spec.author
                    .schema
                    .clone()
                    .unwrap_or_else(|| spec.kind.to_string()),
            ),
            temperature: spec.repair_temperature,
            max_tokens: spec.repairer.max_tokens,
        };
        match client
            .chat_json_with_limits::<serde_json::Value>(
                req,
                &NoValidation,
                events,
                cancel.clone(),
                qboot_model::CallLimits {
                    scope: Some(&spec.scope),
                    input_tokens: spec.input_limit,
                },
            )
            .await
        {
            Ok(r) => {
                made_by = Some(Made {
                    role: spec.repairer.role.clone(),
                    call_id: r.call_id.0.clone(),
                    before: Some(current),
                });
                current = r.value;
            }
            Err(qboot_model::ModelError::Cancelled) => {
                return Err(CoreError::Model(
                    "the call was cancelled".into(),
                    "model.cancelled",
                ));
            }
            Err(e) => {
                report(ReviewState::Escalate, n, failing);
                ledger.stop = Some(
                    if matches!(e, qboot_model::ModelError::InputBudget { .. }) {
                        StopReason::TooLarge
                    } else {
                        StopReason::ModelFailure
                    },
                );
                ledger
                    .notes
                    .push(format!("model error: {e} ({})", e.code()));
                ledger.finished_at = Some(crate::engine::now_rfc3339());
                return Ok(End::Escalated {
                    value: Some(current),
                    ledger,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt(n: u32, hash: &str, sig: Option<&str>, failing: u32) -> AttemptRecord {
        AttemptRecord {
            n,
            role: if n == 1 {
                "interviewer".into()
            } else {
                "repairer".into()
            },
            call_id: format!("c{n}"),
            artifact_hash: hash.into(),
            summary: String::new(),
            failing_checks: failing,
            signature: sig.map(str::to_string),
            passed: failing == 0,
            digest: Vec::new(),
            lenses: Vec::new(),
            findings: Vec::new(),
            question_assessments: Vec::new(),
            feature_critics: Vec::new(),
            meaning_assessments: Vec::new(),
        }
    }

    #[test]
    fn legacy_attempt_wire_bytes_do_not_gain_empty_feature_critic_fields() {
        let original = r#"{"n":1,"role":"interviewer","callId":"old-call","artifactHash":"old-hash","summary":"original","failingChecks":0,"signature":null,"passed":true,"digest":[]}"#;
        let record: AttemptRecord = serde_json::from_str(original).unwrap();
        assert!(record.feature_critics.is_empty());
        assert_eq!(serde_json::to_string(&record).unwrap(), original);
    }

    #[test]
    fn stop_rules() {
        // Fine so far.
        assert_eq!(stop_rule(&[attempt(1, "a", Some("s1"), 3)], 4), None);
        assert_eq!(
            stop_rule(
                &[
                    attempt(1, "a", Some("s1"), 3),
                    attempt(2, "b", Some("s2"), 2)
                ],
                4
            ),
            None
        );
        // Same signature twice in a row.
        assert_eq!(
            stop_rule(
                &[
                    attempt(1, "a", Some("s1"), 3),
                    attempt(2, "b", Some("s1"), 3)
                ],
                4
            ),
            Some(StopReason::SameSignature)
        );
        // Identical artifact to an earlier attempt.
        assert_eq!(
            stop_rule(
                &[
                    attempt(1, "a", Some("s1"), 3),
                    attempt(2, "b", Some("s2"), 2),
                    attempt(3, "a", Some("s3"), 1)
                ],
                4
            ),
            Some(StopReason::Cycle)
        );
        // Failing checks not down over two attempts.
        assert_eq!(
            stop_rule(
                &[
                    attempt(1, "a", Some("s1"), 2),
                    attempt(2, "b", Some("s2"), 1),
                    attempt(3, "c", Some("s3"), 2)
                ],
                4
            ),
            Some(StopReason::NoProgress)
        );
        // Attempt cap.
        assert_eq!(
            stop_rule(
                &[
                    attempt(1, "a", Some("s1"), 5),
                    attempt(2, "b", Some("s2"), 4),
                    attempt(3, "c", Some("s3"), 3),
                    attempt(4, "d", Some("s4"), 2)
                ],
                4
            ),
            Some(StopReason::MaxAttempts)
        );
        // A passing attempt never stops.
        assert_eq!(stop_rule(&[attempt(1, "a", None, 0)], 1), None);
    }

    #[test]
    fn ledger_lines_never_include_artifact_text() {
        let mut a = attempt(1, "a", Some("sha256:0123456789abcdef"), 2);
        a.summary = "first draft".into();
        a.digest = vec!["secret artifact content".into()];
        let text = ledger_text(&[a]);
        assert_eq!(
            text,
            "1. interviewer (failed): first draft · 2 failing · sig 01234567"
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod logical_quote_tests {
    use super::*;
    use serde_json::{Value, json};

    fn context(artifact: &Value, inputs: &Value, path: Option<&str>) -> EvidenceContext {
        let selected = match path {
            Some(path) => artifact.pointer(path).cloned().unwrap_or(Value::Null),
            None => artifact.clone(),
        };
        let docs = vec![RenderedDoc {
            name: "candidate".into(),
            head: String::new(),
            sections: vec![selected.to_string()],
        }];
        let mut context = evidence_context(&docs, &inputs.to_string(), &Default::default());
        augment_literal_evidence(&mut context, artifact, Some(inputs), path);
        context
    }
    fn excerpt(text: &str) -> Value {
        json!({"kind":"excerpt","doc":"candidate","excerpt":text})
    }

    #[test]
    fn logical_quotes_preserve_unicode_newlines_and_literal_backslashes() {
        let text = "Say \"café\".\nThen continue.";
        let value = json!({"text":text,"literal":r"Keep literal \n bytes."});
        let c = context(&value, &json!({}), None);
        assert_eq!(
            crate::evidence::verify(&excerpt(text), &c),
            Verdict::Verified
        );
        assert_eq!(
            crate::evidence::verify(&excerpt("Say \"café\". Then continue."), &c),
            Verdict::Verified
        );
        assert_eq!(
            crate::evidence::verify(&excerpt(r"Keep literal \n bytes."), &c),
            Verdict::Verified
        );
        for invented in [
            "Say \"cafe\". Then continue.",
            "Say \"CAFÉ\". Then continue.",
            "Keep literal \n bytes.",
        ] {
            assert!(
                matches!(
                    crate::evidence::verify(&excerpt(invented), &c),
                    Verdict::Dropped(_)
                ),
                "{invented:?}"
            );
        }
    }

    #[test]
    fn source_values_back_contradictions_but_never_candidate_excerpts() {
        let candidate = r"Keep literal \n bytes.";
        let source = r"Keep source \n bytes.";
        let c = context(&json!({"text":candidate}), &json!({"text":source}), None);
        assert!(matches!(
            crate::evidence::verify(&excerpt(source), &c),
            Verdict::Dropped(_)
        ));
        let mut pair = json!({"kind":"contradiction","excerpt":candidate,"against":source});
        assert_eq!(crate::evidence::verify(&pair, &c), Verdict::Verified);
        pair["against"] = "Keep source \n bytes.".into();
        assert!(
            matches!(crate::evidence::verify(&pair, &c), Verdict::Dropped(_)),
            "do not unescape arbitrary source text"
        );
    }

    #[test]
    fn separate_candidate_and_source_fields_cannot_be_joined_into_a_quote() {
        let c = context(
            &json!({"a":"First field ends","b":"Second field starts"}),
            &json!({"a":"Required clause ends","b":"Other clause starts"}),
            None,
        );
        assert!(matches!(
            crate::evidence::verify(&excerpt("First field ends Second field starts"), &c),
            Verdict::Dropped(_)
        ));
        let pair = json!({"kind":"contradiction","excerpt":"First field ends","against":"Required clause ends Other clause starts"});
        assert!(matches!(
            crate::evidence::verify(&pair, &c),
            Verdict::Dropped(_)
        ));
    }

    #[test]
    fn a_named_question_never_inherits_other_candidate_literal_fields() {
        let value = json!({"questions":[{"question":"Use the \"first\" policy?"},{"question":"Use the \"second\" policy?"}],"summary":"Other \"unscoped\" content."});
        let c = context(&value, &json!({}), Some("/questions/0"));
        assert_eq!(
            crate::evidence::verify(&excerpt("Use the \"first\" policy?"), &c),
            Verdict::Verified
        );
        for outside in ["Use the \"second\" policy?", "Other \"unscoped\" content."] {
            assert!(matches!(
                crate::evidence::verify(&excerpt(outside), &c),
                Verdict::Dropped(_)
            ));
        }
        let unavailable = context(&value, &json!({}), Some("/questions/9"));
        assert!(
            matches!(
                crate::evidence::verify(&excerpt("Use the \"first\" policy?"), &unavailable),
                Verdict::Dropped(_)
            ),
            "an absent pointer must not fall back to the whole artifact"
        );
    }
}
