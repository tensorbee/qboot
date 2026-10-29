//! The engine's interview commands (spec/03 §3, §5) and the review loop around
//! every model output (spec/15). The file logic is in `interview` and the
//! loop in `review`; this module calls the model, writes files and records.

use std::sync::Arc;

use qboot_model::{ChatRequest, Client, EventSink, ModelEvent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::context::{self, Params};
use crate::engine::{Engine, Event, NoticeLevel, Outcome, now_rfc3339};
use crate::error::CoreError;
use crate::formats::round::Answer;
use crate::interview::{self, AnswerAnalysis, Changes, QuestionBatch};
use crate::project::{Project, STATE};
use crate::prompts::Prompt;
use crate::review::{self, End, Ledger, RenderedDoc, ReviewRecord, ReviewStatus, Spec};
use crate::snapshot::{Layer, LayerState};
use crate::state::{Override, layer_key};
use crate::validators::{self, SemanticIssue};
use crate::workflow::{Guards, Trigger, transition};

/// What the user chose on an escalation card (spec/15 §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum EscalationAction {
    FixMyself,
    RetryWithNote { note: String },
    AcceptOverride { reason: String },
    Discard,
}

/// One model call's progress, for the model activity panel (spec/09 §5.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ModelActivity {
    Started {
        call_id: String,
        role: String,
        est_prompt_tokens: u32,
        /// The prompt budget the context was assembled for (spec/02 §6).
        budget: u32,
    },
    Token {
        call_id: String,
        text: String,
        in_reasoning: bool,
    },
    Retry {
        call_id: String,
        attempt: u8,
        reason: String,
    },
    Finished {
        call_id: String,
        prompt_tokens: u32,
        completion_tokens: u32,
        estimated: bool,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        elapsed_ms: u64,
    },
}

impl From<ModelEvent> for ModelActivity {
    fn from(e: ModelEvent) -> ModelActivity {
        match e {
            ModelEvent::Started {
                call_id,
                role,
                est_prompt_tokens,
            } => ModelActivity::Started {
                call_id: call_id.0,
                role,
                est_prompt_tokens,
                budget: 0,
            },
            ModelEvent::Token {
                call_id,
                text,
                in_reasoning,
            } => ModelActivity::Token {
                call_id: call_id.0,
                text,
                in_reasoning,
            },
            ModelEvent::Retry {
                call_id,
                attempt,
                reason,
            } => ModelActivity::Retry {
                call_id: call_id.0,
                attempt,
                reason,
            },
            ModelEvent::Finished {
                call_id,
                usage,
                elapsed,
            } => ModelActivity::Finished {
                call_id: call_id.0,
                prompt_tokens: usage.prompt_tokens,
                completion_tokens: usage.completion_tokens,
                estimated: usage.estimated,
                elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            },
        }
    }
}

/// The artifacts the review loop handles so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    QuestionBatch,
    AnswerAnalysis,
    DiagramSet,
    SpecDraft,
}

impl Kind {
    fn schema(self) -> &'static str {
        match self {
            Kind::QuestionBatch => "question_batch",
            Kind::AnswerAnalysis => "answer_analysis",
            Kind::DiagramSet => "diagram_set",
            Kind::SpecDraft => "spec_draft",
        }
    }

    fn text(self) -> &'static str {
        match self {
            Kind::QuestionBatch => "question batch",
            Kind::AnswerAnalysis => "answer analysis",
            Kind::DiagramSet => "diagram set",
            Kind::SpecDraft => "layer documents",
        }
    }

    fn role(self) -> &'static str {
        match self {
            Kind::QuestionBatch => "interviewer",
            Kind::AnswerAnalysis => "answer-analyst",
            Kind::DiagramSet => "playback",
            Kind::SpecDraft => "spec-writer",
        }
    }

    fn of(schema: &str) -> Option<Kind> {
        match schema {
            "question_batch" => Some(Kind::QuestionBatch),
            "answer_analysis" => Some(Kind::AnswerAnalysis),
            "diagram_set" => Some(Kind::DiagramSet),
            "spec_draft" => Some(Kind::SpecDraft),
            _ => None,
        }
    }
}

fn refused(text: impl Into<String>) -> CoreError {
    CoreError::Refused(text.into())
}

fn layer_of(scope: &str) -> Result<Layer, CoreError> {
    Layer::ALL
        .into_iter()
        .find(|&l| layer_key(l) == scope)
        .ok_or_else(|| refused(format!("`{scope}` is not a layer")))
}

fn shape<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, SemanticIssue> {
    serde_json::from_value(value.clone()).map_err(|e| SemanticIssue {
        code: "schema.shape".into(),
        path: String::new(),
        message: format!("the output does not have the schema's shape: {e}"),
    })
}

/// Precheck for a question batch: the `question_batch` validator (spec/05).
fn precheck_batch(project: &Project, scope: &str, value: &Value) -> Vec<SemanticIssue> {
    if let Err(issue) = shape::<QuestionBatch>(value) {
        return vec![issue];
    }
    let ctx = validators::QuestionBatchContext {
        batch_size: project.config_u32("interview", "batch_size", 6) as usize,
        categories: context::categories(project, scope),
        existing_questions: project
            .questions
            .items
            .iter()
            .filter(|q| q.layer == scope && q.status != "withdrawn")
            .map(|q| q.text.clone())
            .collect(),
        known_ids: project
            .requirements
            .items
            .iter()
            .map(|r| r.id.clone())
            .chain(project.assumptions.items.iter().map(|a| a.id.clone()))
            .chain(project.questions.items.iter().map(|q| q.id.clone()))
            .collect(),
        earlier_contradictions: interview::earlier_contradictions(project, scope),
    };
    validators::question_batch(value, &ctx)
}

fn to_validator_kind(k: interview::AnswerKind) -> validators::AnswerKind {
    match k {
        interview::AnswerKind::Unanswered => validators::AnswerKind::Unanswered,
        interview::AnswerKind::Default => validators::AnswerKind::Default,
        interview::AnswerKind::Skip => validators::AnswerKind::Skip,
        interview::AnswerKind::Option => validators::AnswerKind::Option,
        interview::AnswerKind::Free => validators::AnswerKind::Free,
    }
}

/// Questions whose answers this analysis takes: pending and still open.
fn to_ingest(project: &Project, scope: &str) -> Vec<(String, interview::AnswerKind)> {
    interview::pending_kinds(project, scope)
        .into_iter()
        .filter(|(id, _)| {
            project
                .questions
                .items
                .iter()
                .any(|q| &q.id == id && q.status == "open")
        })
        .collect()
}

fn precheck_analysis(project: &Project, scope: &str, value: &Value) -> Vec<SemanticIssue> {
    if let Err(issue) = shape::<AnswerAnalysis>(value) {
        return vec![issue];
    }
    let ctx = validators::AnswerAnalysisContext {
        // Only the questions being analysed now (spec/08 `round:new`).
        round_qids: to_ingest(project, scope)
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
        answers: to_ingest(project, scope)
            .into_iter()
            .map(|(id, k)| (id, to_validator_kind(k)))
            .collect(),
        active_requirements: project
            .requirements
            .items
            .iter()
            .filter(|r| r.status == "active")
            .map(|r| r.id.clone())
            .collect(),
        superseded_requirements: project
            .requirements
            .items
            .iter()
            .filter(|r| r.status == "superseded")
            .map(|r| r.id.clone())
            .collect(),
        analysed_questions: to_ingest(project, scope)
            .into_iter()
            .filter_map(|(id, _)| {
                project
                    .questions
                    .items
                    .iter()
                    .find(|q| q.id == id)
                    .map(|q| (q.id.clone(), q.text.clone()))
            })
            .collect(),
        // Only this scope's own assumptions: retiring an approved upstream
        // layer's assumption would change a frozen layer (G11).
        active_assumptions: project
            .assumptions
            .items
            .iter()
            .filter(|a| a.status == "active" && a.layer == scope)
            .map(|a| a.id.clone())
            .collect(),
        earlier_contradictions: interview::earlier_contradictions(project, scope),
    };
    validators::answer_analysis(value, &ctx)
}

/// Verify for an analysis: the stores it produces parse (spec/15 §2).
fn verify_analysis(project: &Project, scope: &str, value: &Value) -> Vec<SemanticIssue> {
    let Ok(a) = shape::<AnswerAnalysis>(value) else {
        return Vec::new();
    };
    let (changes, _) = interview::apply_analysis(project, scope, &a, &now_rfc3339());
    changes
        .files
        .iter()
        .filter(|(path, _)| path.ends_with(".toml"))
        .filter_map(|(path, text)| {
            crate::project::check_file(path, text).map(|e| SemanticIssue {
                code: "answer_analysis.store_invalid".into(),
                path: String::new(),
                message: format!("applying it makes {path} invalid: {}", e.message),
            })
        })
        .collect()
}

/// Precheck for a diagram set: the `diagram_set` validator (spec/05).
fn precheck_diagrams(project: &Project, layer: Layer, value: &Value) -> Vec<SemanticIssue> {
    if let Err(issue) = shape::<crate::playback::DiagramSet>(value) {
        return vec![issue];
    }
    let scope = layer_key(layer);
    let project_type = project
        .intake
        .get("project_type")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let (required, min_of_kind) = crate::playback::required(layer, project_type);
    let ctx = validators::DiagramSetContext {
        required,
        min_of_kind,
        active_ids: project
            .requirements
            .items
            .iter()
            .filter(|r| r.status == "active")
            .map(|r| r.id.clone())
            .chain(
                project
                    .assumptions
                    .items
                    .iter()
                    .filter(|a| a.status == "active")
                    .map(|a| a.id.clone()),
            )
            .collect(),
        open_questions: project
            .questions
            .items
            .iter()
            .filter(|q| q.status == "open")
            .map(|q| q.id.clone())
            .collect(),
        layer_requirements: project
            .requirements
            .items
            .iter()
            .filter(|r| r.layer == scope && r.status == "active")
            .map(|r| r.id.clone())
            .collect(),
        allow_ac: false,
    };
    validators::diagram_set(value, &ctx)
}

/// Verify for a diagram set: G7, every diagram lays out within the file width
/// (the list form passes, spec/06).
fn verify_diagrams(project: &Project, value: &Value) -> Vec<SemanticIssue> {
    let Ok(set) = shape::<crate::playback::DiagramSet>(value) else {
        return Vec::new();
    };
    let opts = crate::playback::layout_opts(project);
    let mut out = Vec::new();
    for (i, d) in set.diagrams.iter().enumerate() {
        match qboot_diagram::layout(d, &opts) {
            Err(e) => out.push(SemanticIssue {
                code: "g7.layout".into(),
                path: format!("/diagrams/{i}"),
                message: format!("diagram `{}` cannot be laid out: {e}", d.name),
            }),
            Ok(l) => {
                let w = qboot_diagram::render_text(&l, crate::playback::charset(project)).width;
                if w > opts.width {
                    out.push(SemanticIssue {
                        code: "g7.too_wide".into(),
                        path: format!("/diagrams/{i}"),
                        message: format!(
                            "diagram `{}` is {w} columns wide; shorten labels so it fits {} columns",
                            d.name, opts.width
                        ),
                    });
                }
            }
        }
    }
    out
}

impl Engine {
    /// The model client for this window (built by the app from the effective
    /// configuration). `None` until a model is configured.
    pub fn set_model(&self, client: Option<Arc<Client>>) {
        *self.inner.model.write().unwrap_or_else(|e| e.into_inner()) = client;
    }

    fn client(&self) -> Result<Arc<Client>, CoreError> {
        self.inner
            .model
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| {
                CoreError::Model(
                    "no model is configured; set one up in Settings › Model".into(),
                    "model.unconfigured",
                )
            })
    }

    /// One model task at a time per window; `Cancel` stops it.
    fn begin(&self) -> Result<TaskGuard, CoreError> {
        let mut slot = self.inner.task.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Err(refused("a model call is already running"));
        }
        let token = CancellationToken::new();
        *slot = Some(token.clone());
        Ok(TaskGuard {
            engine: self.clone(),
            token,
        })
    }

    pub(crate) fn cancel_task(&self) {
        if let Some(t) = self
            .inner
            .task
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            t.cancel();
        }
    }

    /// Model events become engine events while a loop runs; `budgets` are
    /// the author's, the repairer's and the reviewer's prompt budgets.
    fn sink(&self, budgets: (u32, u32, u32)) -> (EventSink, tokio::task::JoinHandle<()>) {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ModelEvent>();
        let engine = self.clone();
        let pump = tokio::spawn(async move {
            while let Some(e) = rx.recv().await {
                let mut activity = ModelActivity::from(e);
                if let ModelActivity::Started { role, budget, .. } = &mut activity {
                    *budget = match role.as_str() {
                        "repairer" => budgets.1,
                        "reviewer" => budgets.2,
                        _ => budgets.0,
                    };
                }
                engine.emit(Event::Model { activity });
            }
        });
        (EventSink::channel(tx), pump)
    }

    pub(crate) fn writable(&self) -> Result<(), CoreError> {
        if self.read_only() {
            Err(CoreError::ReadOnly)
        } else {
            Ok(())
        }
    }

    fn apply(&self, c: &Changes) -> Result<(), CoreError> {
        for (path, text) in &c.files {
            self.write(path, text.as_bytes())?;
        }
        for path in &c.remove {
            let abs = self.root().join(path);
            if abs.exists() {
                std::fs::remove_file(&abs).map_err(|e| CoreError::io(&abs, &e))?;
            }
        }
        Ok(())
    }

    fn save_state(&self, f: impl FnOnce(&mut crate::state::StateFile)) -> Result<(), CoreError> {
        let mut state = self.project().state.clone();
        f(&mut state);
        state.refresh_phase();
        self.write(STATE, state.write().as_bytes())?;
        self.inner
            .project
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .state = state;
        Ok(())
    }

    fn move_layer(&self, layer: Layer, trigger: Trigger, guards: Guards) -> Result<(), CoreError> {
        let from = self.project().layer_state(layer);
        let to = transition(layer, from, trigger, guards).map_err(|r| refused(r.reason))?;
        if from != to {
            self.save_state(|s| s.get_mut(layer).state = to)?;
            self.emit(Event::StateChanged { layer, from, to });
        }
        Ok(())
    }

    fn require_interviewing(&self, scope: &str) -> Result<Layer, CoreError> {
        let layer = layer_of(scope)?;
        let state = self.project().layer_state(layer);
        if state != LayerState::Interviewing {
            return Err(refused(format!(
                "{layer} is {}, not interviewing",
                state.label()
            )));
        }
        Ok(layer)
    }

    fn require_no_escalation(&self, scope: &str) -> Result<(), CoreError> {
        if review::escalations(&self.project())
            .iter()
            .any(|e| e.scope == scope)
        {
            return Err(refused(
                "a review is waiting for you; resolve it before going on",
            ));
        }
        Ok(())
    }

    // ── commands ──────────────────────────────────────────────────────────

    pub(crate) fn start_layer(&self, layer: Layer) -> Result<Outcome, CoreError> {
        self.writable()?;
        let previous_approved = Layer::ALL[..layer.index()]
            .iter()
            .all(|&l| self.project().layer_state(l) == LayerState::Approved);
        self.move_layer(
            layer,
            Trigger::StartLayer,
            Guards {
                previous_approved,
                ..Guards::default()
            },
        )?;
        let scope = layer_key(layer);
        let project = self.project().clone();
        if !project.coverage.contains_key(&layer) {
            self.apply(&interview::start(&project, scope))?;
        }
        self.reload();
        Ok(Outcome::Done)
    }

    pub(crate) async fn run_round(&self, scope: &str) -> Result<Outcome, CoreError> {
        self.writable()?;
        let layer = self.require_interviewing(scope)?;
        self.require_no_escalation(scope)?;
        let view = interview::view(&self.project(), scope);
        if view.cap_reached {
            return Err(CoreError::Refused(format!(
                "the {layer} interview reached its round cap ({}); answer the remaining categories directly or close it with a reason",
                view.max_rounds
            )));
        }
        if view.round > 0 && !view.ingested {
            return Err(refused(format!(
                "analyse the answers of round {} before the next round",
                view.round
            )));
        }
        let guard = self.begin()?;
        let project = self.project().clone();
        let next = view.round + 1;
        let params = Params {
            values: vec![
                ("layer", scope.to_string()),
                ("layer_code", interview::code(scope).to_string()),
                ("batch_size", view.batch_size.to_string()),
                ("round", next.to_string()),
                ("project_name", project.name.clone()),
            ],
        };
        let spec = self.spec(&project, Kind::QuestionBatch, scope, &params, None)?;
        self.review(spec, guard).await
    }

    pub(crate) fn set_answer(
        &self,
        scope: &str,
        qid: &str,
        content: &str,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        // Open questions raised by playback are answered while the layer is in
        // playback too (spec/09 §5.7 `A`); analysis needs Reopen.
        let layer = layer_of(scope)?;
        let state = self.project().layer_state(layer);
        if !matches!(state, LayerState::Interviewing | LayerState::Playback) {
            return Err(refused(format!(
                "{layer} is {}, not interviewing",
                state.label()
            )));
        }
        let project = self.project().clone();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.id == qid)
            .ok_or_else(|| refused(format!("{qid} is not a question")))?;
        let answer = Answer::parse(content, &q.options).map_err(refused)?;
        if answer == Answer::Default && q.proposed_default.trim().is_empty() {
            return Err(refused(format!(
                "{qid} has no proposed default; answer it or skip it"
            )));
        }
        let c = interview::set_answer(&project, scope, qid, &answer).map_err(refused)?;
        self.apply(&c)?;
        self.reload();
        Ok(Outcome::Done)
    }

    pub(crate) async fn ingest(&self, scope: &str) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.require_interviewing(scope)?;
        self.require_no_escalation(scope)?;
        let project = self.project().clone();
        let todo = to_ingest(&project, scope);
        if todo.is_empty() {
            return Err(refused("there are no new answers to analyse"));
        }
        let missing: Vec<&str> = todo
            .iter()
            .filter(|(_, k)| *k == interview::AnswerKind::Unanswered)
            .map(|(id, _)| id.as_str())
            .collect();
        if !missing.is_empty() {
            return Err(CoreError::Refused(format!(
                "answer, default or skip every question first: {}",
                missing.join(", ")
            )));
        }
        let guard = self.begin()?;
        let round = interview::last_round(&project, scope).map_or(0, |(n, _)| n);
        let params = Params {
            values: vec![
                ("layer", scope.to_string()),
                ("layer_code", interview::code(scope).to_string()),
                ("round", round.to_string()),
                ("project_name", project.name.clone()),
            ],
        };
        let spec = self.spec(&project, Kind::AnswerAnalysis, scope, &params, None)?;
        self.review(spec, guard).await
    }

    pub(crate) fn close_interview(
        &self,
        layer: Layer,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let scope = layer_key(layer);
        self.require_no_escalation(scope)?;
        let g3 = crate::gates::g3(&self.project(), scope);
        let reason = reason
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty());
        self.emit(Event::GateResult { report: g3.clone() });
        self.move_layer(
            layer,
            Trigger::CloseInterview {
                force: reason.is_some(),
            },
            Guards {
                g3_passes: g3.passed,
                ..Guards::default()
            },
        )?;
        if !g3.passed
            && let Some(reason) = reason
        {
            self.save_state(|s| {
                s.get_mut(layer).overrides.push(Override {
                    gate: "G3".into(),
                    at: now_rfc3339(),
                    reason,
                });
            })?;
        }
        self.reload();
        Ok(Outcome::Done)
    }

    pub(crate) fn answer_category(
        &self,
        scope: &str,
        category: &str,
        text: &str,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.require_interviewing(scope)?;
        let project = self.project().clone();
        let view = interview::view(&project, scope);
        if !view.cap_reached {
            return Err(refused(
                "categories are answered directly only at the round cap; run another round",
            ));
        }
        let known = view
            .coverage
            .iter()
            .find(|k| k.name.eq_ignore_ascii_case(category));
        let Some(known) = known else {
            return Err(refused(format!(
                "`{category}` is not a category of this interview"
            )));
        };
        if text.trim().is_empty() {
            return Err(refused("write an answer first"));
        }
        let (c, _) = interview::answer_category(&project, scope, &known.name, text);
        self.apply(&c)?;
        self.reload();
        Ok(Outcome::Done)
    }

    /// `Playback(l)` and `Redraw(l)`: the playback drafter through the review
    /// loop; Redraw passes the current IR and the open corrections.
    pub(crate) async fn draw(&self, layer: Layer, redraw: bool) -> Result<Outcome, CoreError> {
        self.writable()?;
        let scope = layer_key(layer);
        let state = self.project().layer_state(layer);
        if state != LayerState::Playback {
            return Err(refused(format!(
                "{layer} is {}, not in playback",
                state.label()
            )));
        }
        self.require_no_escalation(scope)?;
        let project = self.project().clone();
        let has = !crate::playback::diagrams(&project, layer).is_empty();
        if redraw && !has {
            return Err(refused("there are no diagrams to redraw yet"));
        }
        if redraw {
            transition(layer, state, Trigger::Redraw, Guards::default())
                .map_err(|r| refused(r.reason))?;
        }
        let guard = self.begin()?;
        let spec = self.spec(
            &project,
            Kind::DiagramSet,
            scope,
            &draw_params(&project, layer),
            None,
        )?;
        self.review(spec, guard).await
    }

    /// `MarkDiagram(diag, element, note)` (spec/03 §5).
    pub(crate) fn mark(
        &self,
        layer: Layer,
        diagram: &str,
        element: &str,
        note: &str,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        if note.trim().is_empty() {
            return Err(refused("write what is wrong with the element"));
        }
        let project = self.project().clone();
        let env = crate::playback::diagram(&project, layer, diagram)
            .ok_or_else(|| refused(format!("there is no diagram `{diagram}` in {layer}")))?;
        let l = qboot_diagram::layout(&env.diagram, &crate::playback::layout_opts(&project))
            .map_err(|e| refused(e.to_string()))?;
        if !l.items.iter().any(|i| i.element() == Some(element)) {
            return Err(refused(format!(
                "`{element}` is not an element of {diagram}"
            )));
        }
        self.apply(&crate::playback::mark(
            &project,
            layer,
            diagram,
            element,
            note,
            &now_rfc3339(),
        ))?;
        self.reload();
        Ok(Outcome::Done)
    }

    /// `Reopen(l)`: back to interviewing (spec/03 §2).
    pub(crate) fn reopen(&self, layer: Layer) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.move_layer(layer, Trigger::Reopen, Guards::default())?;
        self.reload();
        Ok(Outcome::Done)
    }

    /// `Draft(l)` (spec/03 §5): playback → drafting when G4, G7 and G13 pass
    /// on the diagrams, then the spec writer through the review loop. While
    /// drafting (a failed or discarded draft) it runs again.
    pub(crate) async fn draft(&self, layer: Layer) -> Result<Outcome, CoreError> {
        self.writable()?;
        let scope = layer_key(layer);
        if crate::gates::draft_key(layer).is_none() {
            return Err(refused(format!("{layer} has no documents to draft")));
        }
        self.require_no_escalation(scope)?;
        let state = self.project().layer_state(layer);
        let guard = self.begin()?;
        match state {
            LayerState::Playback => {
                let p = self.project().clone();
                let dir = crate::playback::dir(layer);
                let reviewed = p.state.review.get(&dir).is_some_and(|r| {
                    matches!(r.status, ReviewStatus::Accepted | ReviewStatus::Overridden)
                });
                let failing: Vec<String> = [
                    crate::gates::g4(&p, layer),
                    crate::gates::g7(&p, layer),
                    crate::gates::g13a(&p, layer),
                ]
                .into_iter()
                .filter(|r| !r.passed)
                .map(|r| format!("{} {}", r.gate, r.title))
                .chain((!reviewed).then(|| "G13 diagrams reviewed".to_string()))
                .collect();
                if !failing.is_empty() {
                    return Err(refused(format!(
                        "the diagrams are not ready for drafting: {} do not pass",
                        failing.join(", ")
                    )));
                }
                self.move_layer(
                    layer,
                    Trigger::Draft,
                    Guards {
                        g4_g7_pass: true,
                        ..Guards::default()
                    },
                )?;
            }
            LayerState::Drafting => {}
            other => {
                return Err(refused(format!(
                    "{layer} is {}, so there is nothing to draft",
                    other.label()
                )));
            }
        }
        let project = self.project().clone();
        let spec = self.spec(
            &project,
            Kind::SpecDraft,
            scope,
            &draft_params(&project, layer),
            None,
        )?;
        self.review(spec, guard).await
    }

    /// `Redraft(l)` (spec/03 §5): review → drafting. A note or a finding
    /// repairs the current documents; neither starts the spec writer over.
    pub(crate) async fn redraft(
        &self,
        layer: Layer,
        note: Option<String>,
        finding: Option<u32>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let scope = layer_key(layer);
        let main = crate::gates::draft_key(layer)
            .ok_or_else(|| refused(format!("{layer} has no documents to draft")))?;
        let state = self.project().layer_state(layer);
        if !matches!(state, LayerState::Review | LayerState::Drafting) {
            return Err(refused(format!(
                "{layer} is {}, so there is no draft to redo",
                state.label()
            )));
        }
        self.require_no_escalation(scope)?;
        let project = self.project().clone();
        let note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        let repair_first = match finding {
            Some(i) => {
                let f = review::panel(&project, main)
                    .and_then(|p| p.findings.get(i as usize).cloned())
                    .ok_or_else(|| refused("there is no such finding"))?;
                if !f.verified() {
                    return Err(refused(
                        "this finding's evidence did not check out, so it cannot drive a repair",
                    ));
                }
                vec![f.issue()]
            }
            None => Vec::new(),
        };
        let resume = if note.is_some() || !repair_first.is_empty() {
            let rec = project
                .state
                .review
                .get(main)
                .ok_or_else(|| refused("there is no draft to repair yet"))?;
            let mut ledger = review::load_ledger(self.root(), &rec.run_id)?;
            let path = self.root().join(review::pending_path(&rec.run_id));
            let text = std::fs::read_to_string(&path).map_err(|_| {
                refused("the accepted draft is no longer stored; redraft without a note")
            })?;
            let value: Value = serde_json::from_str(&text)
                .map_err(|e| refused(format!("the stored draft is not valid JSON: {e}")))?;
            if let Some(n) = &note {
                ledger.notes.push(n.clone());
            }
            // One more repair, whatever the run used before.
            ledger.max_attempts = ledger
                .max_attempts
                .max(u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX) + 1);
            Some((ledger, value))
        } else {
            None
        };
        let guard = self.begin()?;
        if state == LayerState::Review {
            self.move_layer(layer, Trigger::Redraft, Guards::default())?;
        }
        let project = self.project().clone();
        let mut spec = self.spec(
            &project,
            Kind::SpecDraft,
            scope,
            &draft_params(&project, layer),
            resume,
        )?;
        spec.repair_first = repair_first;
        self.review(spec, guard).await
    }

    /// A review finding becomes an open question for the user (spec/03 §3b).
    /// `artifact` is the review record key; the layer's main document if none.
    pub(crate) fn ask_finding(
        &self,
        layer: Layer,
        finding: u32,
        artifact: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let artifact = match artifact {
            Some(a) => a,
            None => crate::gates::draft_key(layer)
                .ok_or_else(|| refused(format!("{layer} has no documents")))?
                .to_string(),
        };
        let project = self.project().clone();
        let f = review::panel(&project, &artifact)
            .and_then(|p| p.findings.get(finding as usize).cloned())
            .ok_or_else(|| refused("there is no such finding"))?;
        if !f.verified() {
            return Err(refused(
                "this finding's evidence did not check out, so it cannot become a question",
            ));
        }
        self.finding_questions(layer_key(layer), &[f])?;
        Ok(Outcome::Done)
    }

    /// Open questions from findings (spec/03 §3b: category = the lens, why =
    /// the claim).
    fn finding_questions(
        &self,
        scope: &str,
        findings: &[review::FindingRecord],
    ) -> Result<Vec<String>, CoreError> {
        if findings.is_empty() {
            return Ok(Vec::new());
        }
        self.reload();
        let mut p = self.project().clone();
        let mut ids = p.ids.clone();
        let mut c = interview::Changes::default();
        let qs: Vec<crate::playback::DiagramNewQuestion> = findings
            .iter()
            .enumerate()
            .map(|(i, f)| crate::playback::DiagramNewQuestion {
                key: format!("tmp:{}", i + 1),
                category: f.lens.clone(),
                question: f
                    .question
                    .clone()
                    .unwrap_or_else(|| format!("{} How should this be settled?", f.claim)),
                why: f.claim.clone(),
                proposed_default: f.fix.clone().unwrap_or_default(),
            })
            .collect();
        let (_, made) = crate::playback::add_questions(
            &mut p,
            &mut ids,
            scope,
            &qs,
            "review",
            &now_rfc3339(),
            &mut c,
        );
        self.apply(&c)?;
        self.reload();
        Ok(made)
    }

    /// The approval gate set (spec/06 "Gate sets per transition"); with
    /// `approve`, a report is written and the layer frozen when it passes.
    pub(crate) fn approval(&self, layer: Layer, approve: bool) -> Result<Outcome, CoreError> {
        if approve {
            self.writable()?;
        }
        self.reload();
        let project = self.project().clone();
        let state = project.layer_state(layer);
        if state != LayerState::Review {
            return Err(refused(format!(
                "{layer} is {}, not in review",
                state.label()
            )));
        }
        let reports = vec![
            crate::gates::g4(&project, layer),
            crate::drafting::g5(&project, layer),
            crate::drafting::g6(&project, layer),
            crate::gates::g7(&project, layer),
            crate::gates::g11(&project).0,
            crate::gates::g13(&project, layer),
        ];
        let mut reports = reports;
        reports.extend(crate::drafting::d6(&project, layer));
        let files = crate::hash::layer_artifacts(self.root(), layer);
        let (hash, per) = crate::hash::approval_hash(self.root(), &files)?;
        let passed = reports.iter().all(|r| r.passed);
        if !approve {
            return Ok(Outcome::ApprovalCheck {
                layer,
                reports,
                files,
                hash,
                approved: false,
                report_path: None,
            });
        }
        let at = now_rfc3339();
        let stamp: String = at.chars().filter(char::is_ascii_digit).collect();
        let rel = format!(
            "{}/{}-{}-approve-{}.md",
            crate::project::REPORTS,
            &stamp[..8],
            &stamp[8..14],
            layer_key(layer)
        );
        self.write(
            &rel,
            crate::gates::report_markdown(&format!("approve {}", layer_key(layer)), &at, &reports)
                .as_bytes(),
        )?;
        if passed {
            self.move_layer(
                layer,
                Trigger::Approve,
                Guards {
                    approval_gates_pass: true,
                    ..Guards::default()
                },
            )?;
            self.save_state(|s| {
                let r = s.get_mut(layer);
                r.approved_at = Some(at.clone());
                r.approved_hash = Some(hash.clone());
                r.artifacts = files.clone();
                r.artifact_hashes = per.clone();
                s.refresh_phase();
            })?;
            self.emit(Event::Notice {
                level: NoticeLevel::Good,
                text: format!("{layer} approved"),
            });
        }
        self.reload();
        Ok(Outcome::ApprovalCheck {
            layer,
            reports,
            files,
            hash,
            approved: passed,
            report_path: Some(rel),
        })
    }

    /// One layer document for the viewer (spec/09 §5.8).
    pub fn document(&self, path: &str) -> Result<crate::drafting::DocumentView, CoreError> {
        crate::drafting::document_view(&self.project(), path)
            .ok_or_else(|| refused(format!("{path} is not a layer document")))
    }

    /// One diagram for the viewer, with its diff against the previous version.
    pub fn diagram(
        &self,
        layer: Layer,
        name: &str,
    ) -> Result<crate::playback::DiagramView, CoreError> {
        crate::playback::diagram_view(&self.project(), layer, name)
            .ok_or_else(|| refused(format!("there is no diagram `{name}` in {layer}")))
    }

    pub(crate) async fn resolve(
        &self,
        run_id: &str,
        action: EscalationAction,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let ledger = review::load_ledger(self.root(), run_id)?;
        let record = self.project().state.review.get(&ledger.artifact).cloned();
        if record
            .as_ref()
            .is_none_or(|r| r.run_id != run_id || r.status != ReviewStatus::NeedsHuman)
        {
            return Err(refused("this review is not waiting for you"));
        }
        match action {
            EscalationAction::FixMyself => {
                self.inner
                    .fixing
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(
                        run_id.to_string(),
                        tokio::runtime::Handle::try_current().ok(),
                    );
                self.bump();
                self.emit(Event::Notice {
                    level: NoticeLevel::Info,
                    text: "Fix the artifact in your editor and save; the review resumes when the file changes.".into(),
                });
                Ok(Outcome::Opened {
                    path: review::pending_path(run_id),
                })
            }
            EscalationAction::RetryWithNote { note } => {
                let note = note.trim().to_string();
                if note.is_empty() {
                    return Err(refused("write a note for the repair"));
                }
                self.resume(ledger, Some(note)).await
            }
            EscalationAction::AcceptOverride { reason } => {
                let reason = reason.trim().to_string();
                if !ledger.attempts.last().is_some_and(review::critique_only) {
                    return Err(refused(
                        "overrides are only for review findings; this artifact fails deterministic checks — fix it, retry with a note, or discard it",
                    ));
                }
                if reason.is_empty() {
                    return Err(refused("write why you accept it as it is"));
                }
                let kind = Kind::of(&ledger.kind).ok_or_else(|| refused("unknown review kind"))?;
                let path = self.root().join(review::pending_path(run_id));
                let text = std::fs::read_to_string(&path).map_err(|e| CoreError::io(&path, &e))?;
                let value: Value = serde_json::from_str(&text)
                    .map_err(|e| refused(format!("the pending artifact is not valid JSON: {e}")))?;
                let mut ledger = ledger;
                ledger.status = ReviewStatus::Overridden;
                ledger
                    .notes
                    .push(format!("accepted with an override: {reason}"));
                ledger.finished_at = Some(now_rfc3339());
                let scope = ledger.scope.clone();
                self.accepted(kind, &scope, value, ledger, Some(reason))
            }
            EscalationAction::Discard => {
                let mut ledger = ledger;
                ledger.status = ReviewStatus::Discarded;
                ledger.finished_at = Some(now_rfc3339());
                self.record(&ledger, None, None)?;
                self.reload();
                Ok(Outcome::Done)
            }
        }
    }

    /// Resume an escalated run from Precheck with its current artifact
    /// (after the user's fix, or with a note for one more repair).
    pub(crate) async fn resume(
        &self,
        mut ledger: Ledger,
        note: Option<String>,
    ) -> Result<Outcome, CoreError> {
        let kind = Kind::of(&ledger.kind).ok_or_else(|| refused("unknown review kind"))?;
        let path = self.root().join(review::pending_path(&ledger.run_id));
        let text = std::fs::read_to_string(&path).map_err(|e| CoreError::io(&path, &e))?;
        let value: Value = serde_json::from_str(&text).map_err(|e| {
            refused(format!(
                "{} is not valid JSON (line {}, column {}): {e}",
                review::pending_path(&ledger.run_id),
                e.line(),
                e.column()
            ))
        })?;
        self.inner
            .fixing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&ledger.run_id);
        let guard = self.begin()?;
        let project = self.project().clone();
        let scope = ledger.scope.clone();
        let round = interview::last_round(&project, &scope).map_or(0, |(n, _)| n);
        let params = Params {
            values: vec![
                ("layer", scope.clone()),
                ("layer_code", interview::code(&scope).to_string()),
                (
                    "batch_size",
                    project.config_u32("interview", "batch_size", 6).to_string(),
                ),
                (
                    "round",
                    (if kind == Kind::QuestionBatch {
                        round + 1
                    } else {
                        round
                    })
                    .to_string(),
                ),
                ("project_name", project.name.clone()),
                (
                    "required_diagrams",
                    crate::playback::required_text(
                        layer_of(&scope)?,
                        project
                            .intake
                            .get("project_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or(""),
                    ),
                ),
            ],
        };
        // "Retry with a note" is one more Repair: the attempt cap grows by one.
        let mut user_attempt = note.is_none();
        if let Some(note) = note {
            ledger.notes.push(note);
            ledger.max_attempts = ledger
                .max_attempts
                .max(u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX) + 1);
            user_attempt = false;
        }
        let mut spec = self.spec(&project, kind, &scope, &params, Some((ledger, value)))?;
        spec.resume_by_user = user_attempt;
        self.review(spec, guard).await
    }

    /// Called by the watcher when a pending artifact changed on disk.
    pub(crate) fn on_pending_changed(&self, rel: &str) {
        let Some(run_id) = rel
            .strip_prefix(&format!("{}/", review::REVIEW_DIR))
            .and_then(|r| r.strip_suffix(".artifact.json"))
            .map(str::to_string)
        else {
            return;
        };
        let handle = self
            .inner
            .fixing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&run_id)
            .cloned();
        let Some(Some(handle)) = handle else { return };
        let engine = self.clone();
        handle.spawn(async move {
            let result = match review::load_ledger(engine.root(), &run_id) {
                Ok(ledger) => engine.resume(ledger, None).await,
                Err(e) => Err(e),
            };
            if let Err(e) = result {
                engine.emit(Event::Notice {
                    level: NoticeLevel::Warning,
                    text: e.to_string(),
                });
            }
        });
    }

    // ── the loop around a model output ────────────────────────────────────

    fn spec<'a>(
        &self,
        project: &'a Project,
        kind: Kind,
        scope: &str,
        params: &Params,
        resume: Option<(Ledger, Value)>,
    ) -> Result<Spec<'a>, CoreError> {
        let client = self.client()?;
        let author = Prompt::load(self.root(), kind.role())?;
        let budget = client.config().prompt_budget(author.max_tokens);
        // Over budget: refused before anything is sent (spec/02 §6).
        let asm = context::assemble(project, &author, params, None, budget)?;
        let inputs = context::inputs(project, &author, params)?;
        let repairer = Prompt::load(self.root(), "repairer")?;
        let round = params
            .get("round")
            .and_then(|r| r.parse().ok())
            .unwrap_or(0);
        let artifact = match kind {
            Kind::QuestionBatch => interview::round_path(scope, round),
            Kind::AnswerAnalysis => format!("{}#analysis", interview::round_path(scope, round)),
            Kind::DiagramSet => crate::playback::dir(layer_of(scope)?),
            Kind::SpecDraft => crate::gates::draft_key(layer_of(scope)?)
                .ok_or_else(|| refused(format!("{scope} has no layer documents")))?
                .to_string(),
        };
        let run_id = resume.as_ref().map_or_else(
            || review::new_run_id(kind.schema()),
            |(l, _)| l.run_id.clone(),
        );
        let p2 = project;
        let s1 = scope.to_string();
        let s2 = scope.to_string();
        let (precheck, verify): (review::Check<'a>, review::Check<'a>) = match kind {
            Kind::QuestionBatch => (
                Box::new(move |v: &Value| precheck_batch(p2, &s1, v)),
                Box::new(|_: &Value| Vec::new()),
            ),
            Kind::AnswerAnalysis => (
                Box::new(move |v: &Value| precheck_analysis(p2, &s1, v)),
                Box::new(move |v: &Value| verify_analysis(p2, &s2, v)),
            ),
            Kind::DiagramSet => {
                let layer = layer_of(scope)?;
                (
                    Box::new(move |v: &Value| precheck_diagrams(p2, layer, v)),
                    Box::new(move |v: &Value| verify_diagrams(p2, v)),
                )
            }
            Kind::SpecDraft => {
                let layer = layer_of(scope)?;
                (
                    Box::new(move |v: &Value| precheck_draft(p2, layer, v)),
                    Box::new(move |v: &Value| verify_draft(p2, layer, v)),
                )
            }
        };
        Ok(Spec {
            project,
            run_id,
            kind: kind.schema(),
            kind_text: kind.text(),
            artifact,
            author_role: author.role.clone(),
            scope: scope.to_string(),
            project_name: project.name.clone(),
            max_attempts: project.config_u32("review", "max_attempts", 4).clamp(2, 6),
            author: ChatRequest {
                role: author.role.clone(),
                system: asm.system,
                user: asm.user,
                schema: Some(kind.schema().to_string()),
                temperature: author.temperature,
                max_tokens: author.max_tokens,
            },
            budget,
            repair_budget: client.config().prompt_budget(repairer.max_tokens),
            repair_temperature: project.config_f32(
                "review",
                "repair_temperature",
                repairer.temperature,
            ),
            repairer,
            inputs,
            precheck,
            verify,
            critique: critique_for(project, kind, scope, &client, self.root())?,
            resume,
            resume_by_user: false,
            repair_first: Vec::new(),
        })
    }

    async fn review(&self, spec: Spec<'_>, guard: TaskGuard) -> Result<Outcome, CoreError> {
        let client = self.client()?;
        let kind = Kind::of(spec.kind).ok_or_else(|| refused("unknown review kind"))?;
        let scope = spec.scope.clone();
        let review_budget = spec.critique.as_ref().map_or(0, |c| c.budget);
        let (sink, pump) = self.sink((spec.budget, spec.repair_budget, review_budget));
        let engine = self.clone();
        let progress = move |p: review::Progress| engine.emit(Event::Review { progress: p });
        let end = review::run(&client, spec, &sink, guard.token.clone(), &progress).await;
        drop(sink);
        let _ = pump.await;
        drop(guard);
        match end? {
            End::Accepted { value, ledger } => self.accepted(kind, &scope, value, ledger, None),
            End::Escalated { value, ledger } => {
                self.record(&ledger, value.as_ref(), None)?;
                self.emit(Event::Notice {
                    level: NoticeLevel::Warning,
                    text: format!(
                        "The {} needs you: {}.",
                        kind.text(),
                        ledger.stop.map_or("review stopped", |s| s.text())
                    ),
                });
                self.reload();
                Ok(Outcome::Escalated {
                    run_id: ledger.run_id.clone(),
                    artifact: ledger.artifact.clone(),
                })
            }
        }
    }

    /// Apply an artifact the loop accepted, or that the user accepted with an
    /// override (spec/15 §3.4).
    fn accepted(
        &self,
        kind: Kind,
        scope: &str,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        let scope = scope.to_string();
        // Blocking findings on documents that need a decision become open
        // questions (spec/03 §3b), unless the user has just judged them with an
        // override. On analyses and diagrams they stay in the review panel, where
        // the user can ask them (`AskFinding`).
        let asks: Vec<review::FindingRecord> = ledger
            .attempts
            .last()
            .filter(|_| reason.is_none() && kind == Kind::SpecDraft)
            .map(|a| a.findings.iter().filter(|f| f.asks()).cloned().collect())
            .unwrap_or_default();
        let project = self.project().clone();
        let outcome = match kind {
            Kind::SpecDraft => {
                let draft: crate::docs::SpecDraft = serde_json::from_value(value.clone())
                    .map_err(|e| refused(format!("accepted documents: {e}")))?;
                let layer = layer_of(&scope)?;
                let (c, written, questions) =
                    crate::drafting::apply(&project, layer, &draft, &now_rfc3339());
                self.apply(&c)?;
                // Kept for Redraft and for repairing one finding later.
                self.record(&ledger, Some(&value), reason.as_deref())?;
                let rec = ReviewRecord {
                    status: ledger.status,
                    run_id: ledger.run_id.clone(),
                    at: now_rfc3339(),
                    reason: reason.clone(),
                };
                self.save_state(|s| {
                    for p in &written {
                        s.review.insert(p.clone(), rec.clone());
                    }
                    let r = s.get_mut(layer);
                    r.review_attempts = r.review_attempts.max(attempts(&ledger));
                })?;
                if self.project().layer_state(layer) == LayerState::Drafting {
                    self.move_layer(layer, Trigger::ReviewAccepted, Guards::default())?;
                }
                self.push_activity(format!(
                    "{layer} documents drafted: {}{}",
                    written.join(", "),
                    if questions.is_empty() {
                        String::new()
                    } else {
                        format!(
                            ", {} new open question{}",
                            questions.len(),
                            if questions.len() == 1 { "" } else { "s" }
                        )
                    }
                ));
                Outcome::Drafted {
                    documents: written,
                    questions,
                }
            }
            Kind::QuestionBatch => {
                let batch: QuestionBatch = serde_json::from_value(value)
                    .map_err(|e| refused(format!("accepted batch: {e}")))?;
                let (c, ids) = interview::apply_batch(&project, &scope, &batch, &now_rfc3339());
                self.apply(&c)?;
                let round = interview::last_round(&project, &scope).map_or(1, |(n, _)| n + 1);
                let layer = layer_of(&scope)?;
                self.record(&ledger, None, reason.as_deref())?;
                self.save_state(|s| {
                    let r = s.get_mut(layer);
                    r.rounds = round;
                    r.review_attempts = r.review_attempts.max(attempts(&ledger));
                })?;
                Outcome::Round {
                    round,
                    questions: ids,
                }
            }
            Kind::AnswerAnalysis => {
                let a: AnswerAnalysis = serde_json::from_value(value)
                    .map_err(|e| refused(format!("accepted analysis: {e}")))?;
                let (c, summary) = interview::apply_analysis(&project, &scope, &a, &now_rfc3339());
                self.apply(&c)?;
                let layer = layer_of(&scope)?;
                self.record(&ledger, None, reason.as_deref())?;
                self.save_state(|s| {
                    let r = s.get_mut(layer);
                    r.review_attempts = r.review_attempts.max(attempts(&ledger));
                })?;
                self.push_activity(format!(
                    "{} round {} analysed: {} new requirement{}",
                    layer,
                    summary.round,
                    summary.requirements.len(),
                    if summary.requirements.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                ));
                Outcome::Analysed { summary }
            }
            Kind::DiagramSet => {
                let set: crate::playback::DiagramSet = serde_json::from_value(value)
                    .map_err(|e| refused(format!("accepted diagrams: {e}")))?;
                let layer = layer_of(&scope)?;
                let call = ledger
                    .attempts
                    .last()
                    .map(|a| a.call_id.clone())
                    .unwrap_or_default();
                let (c, questions) =
                    crate::playback::apply(&project, layer, &set, &call, &now_rfc3339());
                self.apply(&c)?;
                self.record(&ledger, None, reason.as_deref())?;
                self.save_state(|s| {
                    let r = s.get_mut(layer);
                    r.review_attempts = r.review_attempts.max(attempts(&ledger));
                })?;
                self.push_activity(format!(
                    "{layer} diagrams drawn: {} diagram{}{}",
                    set.diagrams.len(),
                    if set.diagrams.len() == 1 { "" } else { "s" },
                    if questions.is_empty() {
                        String::new()
                    } else {
                        format!(
                            ", {} new open question{}",
                            questions.len(),
                            if questions.len() == 1 { "" } else { "s" }
                        )
                    }
                ));
                Outcome::Drawn {
                    diagrams: set.diagrams.iter().map(|d| d.name.clone()).collect(),
                    questions,
                }
            }
        };
        self.finding_questions(&scope, &asks)?;
        self.reload();
        Ok(outcome)
    }

    /// Ledger, report, pending artifact and `state.toml` record (spec/15 §7).
    fn record(
        &self,
        ledger: &Ledger,
        pending: Option<&Value>,
        reason: Option<&str>,
    ) -> Result<(), CoreError> {
        let text = toml::to_string(ledger).map_err(|e| refused(format!("ledger: {e}")))?;
        self.write(&review::ledger_path(&ledger.run_id), text.as_bytes())?;
        self.write(
            &review::report_path(ledger),
            review::report_markdown(ledger).as_bytes(),
        )?;
        if let Some(v) = pending {
            let json = serde_json::to_string_pretty(v).unwrap_or_default() + "\n";
            self.write(&review::pending_path(&ledger.run_id), json.as_bytes())?;
        }
        let artifact = ledger.artifact.clone();
        let rec = ReviewRecord {
            status: ledger.status,
            run_id: ledger.run_id.clone(),
            at: now_rfc3339(),
            reason: reason.map(str::to_string),
        };
        self.save_state(|s| {
            if rec.status == ReviewStatus::Discarded {
                s.review.remove(&artifact);
            } else {
                s.review.insert(artifact, rec);
            }
        })
    }
}

/// Precheck for layer documents: the `spec_draft` validator (spec/05).
fn precheck_draft(project: &Project, layer: Layer, value: &Value) -> Vec<SemanticIssue> {
    let ix = crate::drafting::id_index(project);
    let headings = |doc: &str, form: Option<&str>| {
        crate::docs::template(doc, form).map(|t| t.required.iter().map(|h| h.to_string()).collect())
    };
    let ctx = validators::SpecDraftContext {
        layer: layer_key(layer).to_string(),
        active_ids: ix.active.iter().cloned().collect(),
        superseded: ix.superseded.into_iter().collect(),
        open_questions: project
            .questions
            .items
            .iter()
            .filter(|q| q.status == "open")
            .map(|q| q.id.clone())
            .collect(),
        headings: &headings,
    };
    validators::spec_draft(value, &ctx)
}

/// Verify for layer documents: G5 and G6 on the Markdown qboot would write.
fn verify_draft(project: &Project, layer: Layer, value: &Value) -> Vec<SemanticIssue> {
    let draft: crate::docs::SpecDraft = match shape(value) {
        Ok(d) => d,
        Err(e) => return vec![e],
    };
    let ix = crate::drafting::id_index(project);
    let mut issues = Vec::new();
    for (i, d) in draft.documents.iter().enumerate() {
        let text = crate::docs::render(layer_key(layer), d, 1);
        let path = crate::drafting::doc_path(d, None);
        let mut add = |code: &str, found: Vec<crate::docs::DocIssue>| {
            for f in found.into_iter().filter(|f| !f.warning) {
                issues.push(SemanticIssue {
                    code: code.into(),
                    path: format!("/documents/{i}"),
                    message: format!("{path} line {}: {}", f.line, f.message),
                });
            }
        };
        add("G5", crate::docs::g5(&text, &ix, &[]));
        if let Some(t) = crate::docs::template(&d.doc, d.form.as_deref()) {
            add("G6", crate::docs::g6(&text, &t));
        }
    }
    issues
}

/// Layer documents as the reviewer reads them: the Markdown qboot would
/// write, one section per `##` heading.
fn draft_docs(scope: &str, v: &Value) -> Vec<RenderedDoc> {
    let Ok(draft) = serde_json::from_value::<crate::docs::SpecDraft>(v.clone()) else {
        return Vec::new();
    };
    draft
        .documents
        .iter()
        .map(|d| {
            let text = crate::docs::render(scope, d, 1);
            let mut parts = text.split("\n## ");
            let head = parts.next().unwrap_or("").trim().to_string();
            RenderedDoc {
                name: d.doc.clone(),
                head,
                sections: parts.map(|p| format!("## {}", p.trim_end())).collect(),
            }
        })
        .collect()
}

/// The reviewer calls for an artifact kind (spec/15 §2), if it has lenses.
fn critique_for<'a>(
    project: &'a Project,
    kind: Kind,
    scope: &str,
    client: &Client,
    root: &std::path::Path,
) -> Result<Option<review::Critique<'a>>, CoreError> {
    let key = match kind {
        Kind::QuestionBatch => return Ok(None),
        Kind::AnswerAnalysis => "analysis",
        Kind::DiagramSet => "diagrams",
        Kind::SpecDraft => "documents",
    };
    let mut lenses = project.lenses(key);
    // Contracts are also checked for interface consistency (spec/15 §2).
    if kind == Kind::SpecDraft
        && scope == "contracts"
        && !lenses.is_empty()
        && !lenses.iter().any(|l| l == "interface_consistency")
    {
        lenses.push("interface_consistency".into());
    }
    if lenses.is_empty() {
        return Ok(None);
    }
    let reviewer = Prompt::load(root, "reviewer")?;
    let render: review::Render<'a> = match kind {
        Kind::QuestionBatch => return Ok(None),
        Kind::AnswerAnalysis => Box::new(|v: &Value| vec![analysis_doc(v)]),
        Kind::DiagramSet => Box::new(move |v: &Value| diagram_docs(project, v)),
        Kind::SpecDraft => {
            let scope = scope.to_string();
            Box::new(move |v: &Value| draft_docs(&scope, v))
        }
    };
    Ok(Some(review::Critique {
        budget: client.config().prompt_budget(reviewer.max_tokens),
        temperature: project.config_f32("review", "critic_temperature", reviewer.temperature),
        artifact_kind: format!("{scope} {}", kind.text()),
        evidence_kinds: match kind {
            Kind::AnswerAnalysis => review::ANALYSIS_EVIDENCE,
            Kind::DiagramSet => review::DIAGRAM_EVIDENCE,
            _ => review::DOCUMENT_EVIDENCE,
        },
        lenses,
        reviewer,
        render,
        active_ids: project.active_ids(),
        in_scope: match kind {
            Kind::AnswerAnalysis | Kind::QuestionBatch => None,
            Kind::DiagramSet | Kind::SpecDraft => Some(layer_ids(project, scope)),
        },
    }))
}

/// The active requirements and assumptions of one layer.
fn layer_ids(project: &Project, scope: &str) -> std::collections::BTreeSet<String> {
    let r = project
        .requirements
        .items
        .iter()
        .filter(|r| r.layer == scope && r.status == "active")
        .map(|r| r.id.clone());
    let a = project
        .assumptions
        .items
        .iter()
        .filter(|a| a.layer == scope && a.status == "active")
        .map(|a| a.id.clone());
    r.chain(a).collect()
}

/// An answer analysis as the reviewer reads it: one section per part.
fn analysis_doc(v: &Value) -> RenderedDoc {
    let list = |key: &str| {
        v.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let ids = |x: &Value, k: &str| {
        x.get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    };
    let section = |title: &str, lines: Vec<String>| {
        format!(
            "## {title}\n{}",
            if lines.is_empty() {
                "(none)".to_string()
            } else {
                lines.join("\n")
            }
        )
    };
    RenderedDoc {
        name: "analysis".into(),
        head: "# Answer analysis".into(),
        sections: vec![
            section(
                "New requirements",
                list("new_requirements")
                    .iter()
                    .map(|r| {
                        format!(
                            "- {} — {} (from {})",
                            s(r, "key"),
                            s(r, "text"),
                            ids(r, "sources")
                        )
                    })
                    .collect(),
            ),
            section(
                "Superseded",
                list("superseded")
                    .iter()
                    .map(|r| {
                        format!(
                            "- {} replaced by {}: {}",
                            s(r, "old"),
                            s(r, "by"),
                            s(r, "reason")
                        )
                    })
                    .collect(),
            ),
            section(
                "Assumptions",
                list("assumptions")
                    .iter()
                    .map(|a| {
                        format!(
                            "- from {} ({}): {}",
                            s(a, "source"),
                            s(a, "kind"),
                            s(a, "text")
                        )
                    })
                    .collect(),
            ),
            section(
                "Retired assumptions",
                list("retired")
                    .iter()
                    .map(|r| format!("- {}: {}", s(r, "id"), s(r, "reason")))
                    .collect(),
            ),
            section(
                "Coverage updates",
                list("category_updates")
                    .iter()
                    .map(|c| {
                        format!(
                            "- {}: {} (evidence {})",
                            s(c, "category"),
                            s(c, "status"),
                            ids(c, "evidence")
                        )
                    })
                    .collect(),
            ),
            section(
                "Contradictions",
                list("contradictions")
                    .iter()
                    .map(|c| format!("- {} (between {})", s(c, "question"), ids(c, "between")))
                    .collect(),
            ),
        ],
    }
}

/// A diagram set as the reviewer reads it: each diagram's text rendering and
/// IR, then what is not drawn (spec/08 `review:artifact`).
fn diagram_docs(project: &Project, v: &Value) -> Vec<RenderedDoc> {
    let opts = crate::playback::layout_opts(project);
    let charset = crate::playback::charset(project);
    let mut docs: Vec<RenderedDoc> = v
        .get("diagrams")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|d| {
            let diagram: qboot_diagram::Diagram = serde_json::from_value(d.clone()).ok()?;
            let text = qboot_diagram::layout(&diagram, &opts)
                .map(|l| qboot_diagram::render_text(&l, charset).text)
                .unwrap_or_default();
            Some(RenderedDoc {
                name: diagram.name.clone(),
                head: format!("# Diagram {} ({})", diagram.name, diagram.kind.as_str()),
                sections: vec![
                    format!("## Drawing\n{text}"),
                    format!(
                        "## IR\n```json\n{}\n```",
                        serde_json::to_string_pretty(d).unwrap_or_default()
                    ),
                ],
            })
        })
        .collect();
    let not_drawn: Vec<String> = v
        .get("not_drawn")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|n| {
            format!(
                "- {}: {}",
                n.get("id").and_then(Value::as_str).unwrap_or(""),
                n.get("reason").and_then(Value::as_str).unwrap_or("")
            )
        })
        .collect();
    docs.push(RenderedDoc {
        name: "not_drawn".into(),
        head: "# Not drawn".into(),
        sections: vec![if not_drawn.is_empty() {
            "(none)".into()
        } else {
            not_drawn.join("\n")
        }],
    });
    docs
}

fn draw_params(project: &Project, layer: Layer) -> Params {
    let scope = layer_key(layer);
    let project_type = project
        .intake
        .get("project_type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Params {
        values: vec![
            ("layer", scope.to_string()),
            ("layer_code", interview::code(scope).to_string()),
            ("project_name", project.name.clone()),
            (
                "required_diagrams",
                crate::playback::required_text(layer, &project_type),
            ),
        ],
    }
}

fn draft_params(project: &Project, layer: Layer) -> Params {
    let scope = layer_key(layer);
    Params {
        values: vec![
            ("layer", scope.to_string()),
            ("layer_code", interview::code(scope).to_string()),
            ("project_name", project.name.clone()),
            (
                "required_headings",
                crate::drafting::required_headings(layer),
            ),
        ],
    }
}

fn attempts(ledger: &Ledger) -> u32 {
    u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX)
}

/// Clears the running task when the command ends, however it ends.
struct TaskGuard {
    engine: Engine,
    token: CancellationToken,
}

impl Drop for TaskGuard {
    fn drop(&mut self) {
        *self
            .engine
            .inner
            .task
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }
}
