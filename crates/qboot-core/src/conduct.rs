//! The engine's interview commands (spec/03 §3, §5) and the review loop around
//! every model output (spec/15). The file logic is in `interview` and the
//! loop in `review`; this module calls the model, writes files and records.
mod code;
mod decision_packet;
mod feature;
mod id_capacity;
#[cfg(unix)]
mod publication;
mod question_framing;
#[cfg(unix)]
mod question_publication;
mod sprint;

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
    QuestionFraming,
    QuestionBatch,
    AnswerAnalysis,
    DiagramSet,
    SpecDraft,
    StorySet,
    Wireframes,
    TestList,
    TaskCards,
    Sprint0,
}

impl Kind {
    fn schema(self) -> &'static str {
        match self {
            Kind::QuestionFraming => "question_framing",
            Kind::QuestionBatch => "question_batch",
            Kind::AnswerAnalysis => "answer_analysis",
            Kind::DiagramSet => "diagram_set",
            Kind::SpecDraft => "spec_draft",
            Kind::StorySet => "story_set",
            Kind::Wireframes => "diagram_set",
            Kind::TestList => "test_list",
            Kind::TaskCards | Kind::Sprint0 => "task_cards",
        }
    }

    fn text(self) -> &'static str {
        match self {
            Kind::QuestionFraming => "operator question",
            Kind::QuestionBatch => "question batch",
            Kind::AnswerAnalysis => "answer analysis",
            Kind::DiagramSet => "diagram set",
            Kind::SpecDraft => "layer documents",
            Kind::StorySet => "stories",
            Kind::Wireframes => "wireframes",
            Kind::TestList => "test list",
            Kind::TaskCards | Kind::Sprint0 => "task cards",
        }
    }

    fn role(self) -> &'static str {
        match self {
            Kind::QuestionFraming => "question-framer",
            Kind::QuestionBatch => "interviewer",
            Kind::AnswerAnalysis => "answer-analyst",
            Kind::DiagramSet => "playback",
            Kind::SpecDraft => "spec-writer",
            Kind::StorySet => "story-splitter",
            Kind::Wireframes => "wireframer",
            Kind::TestList => "test-lister",
            Kind::TaskCards | Kind::Sprint0 => "task-carder",
        }
    }

    fn of(schema: &str, scope: &str) -> Option<Kind> {
        match schema {
            "question_framing" => Some(Kind::QuestionFraming),
            "question_batch" => Some(Kind::QuestionBatch),
            "answer_analysis" => Some(Kind::AnswerAnalysis),
            "diagram_set" => Some(if crate::planning::scope_story(scope).is_some() {
                Kind::Wireframes
            } else {
                Kind::DiagramSet
            }),
            "story_set" => Some(Kind::StorySet),
            "test_list" => Some(Kind::TestList),
            "task_cards" => Some(
                if scope == "sprint0" || scope == crate::sprint0::proposal::SCOPE {
                    Kind::Sprint0
                } else {
                    Kind::TaskCards
                },
            ),
            "spec_draft" => Some(Kind::SpecDraft),
            _ => None,
        }
    }
}

fn refused(text: impl Into<String>) -> CoreError {
    CoreError::Refused(text.into())
}

fn layer_of(scope: &str) -> Result<Layer, CoreError> {
    if scope == "sprint0" {
        return Ok(Layer::Backlog);
    }
    if crate::planning::scope_story(scope).is_some() {
        return Ok(Layer::Backlog);
    }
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
            .filter(|q| {
                crate::planning::in_scope(&q.layer, &q.story, scope) && q.status != "withdrawn"
            })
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
        supersedable_requirements: project
            .requirements
            .items
            .iter()
            .filter(|r| {
                r.status == "active" && crate::planning::in_scope(&r.layer, &r.story, scope)
            })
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
            .filter(|a| {
                a.status == "active" && crate::planning::in_scope(&a.layer, &a.story, scope)
            })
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
            .filter(|r| {
                crate::planning::in_scope(&r.layer, &r.story, scope) && r.status == "active"
            })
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
        id_capacity::require_allocator(&self.project())?;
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
        #[cfg(unix)]
        crate::restoration::ensure_clear(self.root())?;
        if self.read_only() {
            Err(CoreError::ReadOnly)
        } else {
            Ok(())
        }
    }

    fn apply(&self, c: &Changes) -> Result<(), CoreError> {
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.apply_changes(c)
    }
    fn apply_changes(&self, c: &Changes) -> Result<(), CoreError> {
        let current = self.project().clone();
        if current.catalogue.is_some() {
            let eligible = |path: &str| {
                path.starts_with("docs/")
                    || path.starts_with("backlog/")
                    || path.starts_with("sprints/")
            };
            let mut writes = current.state.project.artifact_writes.clone();
            for path in c.files.iter().map(|(path, _)| path).chain(c.remove.iter()) {
                if eligible(path)
                    && !current.registered_artifact(path)
                    && crate::fsio::confined::ordinary_exists(self.root(), path)?
                {
                    return Err(refused(format!(
                        "{path} is an unregistered source; no changes were applied"
                    )));
                }
            }
            for (path, _) in &c.files {
                if eligible(path) {
                    writes.insert(path.clone(), String::new());
                }
            }
            if writes.len() > 8192 {
                return Err(refused("framework write population exceeds its budget"));
            }
        }
        for (path, text) in &c.files {
            self.write(path, text.as_bytes())?;
        }
        for path in &c.remove {
            crate::fsio::confined::remove(self.root(), path)?;
        }
        if current.catalogue.is_some() && !c.remove.is_empty() {
            self.save_state(|s| {
                for path in &c.remove {
                    if path.starts_with("docs/")
                        || path.starts_with("backlog/")
                        || path.starts_with("sprints/")
                    {
                        s.project.artifact_writes.remove(path);
                        s.project.artifact_removals.insert(path.clone());
                    }
                }
            })?;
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
        if let Some(id) = crate::planning::scope_story(scope) {
            let project = self.project();
            let story = project
                .backlog
                .stories
                .iter()
                .find(|s| s.id == id)
                .ok_or_else(|| refused("unknown story"))?;
            if !matches!(
                project.layer_state(layer),
                LayerState::Drafting | LayerState::Review
            ) || !story.refine_started
                || story.interview_closed
            {
                return Err(refused(
                    "start or reopen this story interview before asking questions",
                ));
            }
            return Ok(layer);
        }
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
        if crate::planning::scope_story(scope).is_some() {
            self.require_interviewing(scope)?;
        } else if !matches!(state, LayerState::Interviewing | LayerState::Playback) {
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
            if let Some((changes, summary)) = interview::complete_empty_round(&project, scope) {
                self.apply(&changes)?;
                self.reload();
                return Ok(Outcome::Analysed { summary });
            }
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

    pub(crate) async fn close_interview(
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
        if layer == Layer::Backlog {
            if !g3.passed && reason.is_none() {
                return Err(refused(
                    "G3 fails; finish the interview or provide a close reason",
                ));
            }
            if let Some(reason) = reason.as_ref().filter(|_| !g3.passed) {
                self.save_state(|s| {
                    s.get_mut(layer).overrides.push(Override {
                        gate: "G3".into(),
                        at: now_rfc3339(),
                        reason: reason.clone(),
                    })
                })?;
            }
            return self.run_split().await;
        }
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
        id_capacity::require_allocator(&project)?;
        project
            .ids
            .check_capacity(&format!("Q-{}", interview::code(scope)), 1)?;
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
        if layer != Layer::Backlog && crate::gates::draft_key(layer).is_none() {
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
        if layer == Layer::Backlog {
            self.reload();
            return Ok(Outcome::Done);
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
            let text =
                crate::fsio::read_project_text(self.root(), &review::pending_path(&rec.run_id))?
                    .ok_or_else(|| {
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

    /// Open questions from findings (spec/03 §3b: category = the lens, why =
    /// the claim).
    fn finding_questions(
        &self,
        scope: &str,
        findings: &[review::FindingRecord],
        origin: Option<&(String, String, String)>,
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
            .map(|(i, f)| {
                let q = f.question_prompt.as_ref().ok_or_else(|| {
                    refused("This finding needs reviewed question framing before it can be asked.")
                })?;
                let value = serde_json::to_value(q).map_err(|e| refused(e.to_string()))?;
                if !crate::operator_question::check(&value, "").is_empty() {
                    return Err(refused("This finding's question framing is incomplete."));
                }
                Ok(crate::playback::DiagramNewQuestion {
                    key: format!("tmp:{}", i + 1),
                    category: f.lens.clone(),
                    question: q.question.clone(),
                    why: q.why.clone(),
                    recommendation_reason: q.recommendation_reason.clone(),
                    proposed_default: q.proposed_default.clone(),
                    options: q.options.clone(),
                })
            })
            .collect::<Result<_, CoreError>>()?;
        let (_, made) = crate::playback::add_questions(
            &mut p,
            &mut ids,
            scope,
            &qs,
            "review",
            &now_rfc3339(),
            &mut c,
        );
        if let Some((artifact, run, attempt)) = origin {
            for (path, text) in &mut c.files {
                if path == crate::project::QUESTIONS {
                    let mut questions: crate::formats::stores::Questions =
                        toml::from_str(text).map_err(|e| refused(e.to_string()))?;
                    for (id, finding) in made.iter().zip(findings) {
                        if let Some(row) = questions.items.iter_mut().find(|q| &q.id == id) {
                            row.extra.insert(
                                "review_finding".into(),
                                toml::Value::String(question_framing::finding_key(
                                    artifact, run, attempt, finding,
                                )?),
                            );
                            row.extra.insert(
                                "review_source_run".into(),
                                toml::Value::String(run.clone()),
                            );
                        }
                    }
                    *text = toml::to_string(&questions).map_err(|e| refused(e.to_string()))?;
                }
            }
        }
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
        if layer == Layer::Backlog {
            reports.extend([
                crate::planning::gates::g8(&project),
                crate::planning::gates::backlog_ready(&project),
                crate::planning::gates::all_tasks(&project),
            ]);
        }
        if let Some(catalogue) = &project.catalogue {
            catalogue.require_current(self.root(), &project.state)?;
        }
        let files = project.layer_artifacts(layer);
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
        if let Some(id) = ledger
            .scope
            .strip_prefix("code:")
            .and_then(|s| s.split(':').next())
            && !crate::sprint0::task_ids(&Project::load(self.root())?)
                .iter()
                .any(|active| active == id)
        {
            return Err(refused(
                "this review belongs to a previous plan and is retained as history",
            ));
        }
        let record = self.project().state.review.get(&ledger.artifact).cloned();
        if record
            .as_ref()
            .is_none_or(|r| r.run_id != run_id || r.status != ReviewStatus::NeedsHuman)
        {
            return Err(refused("this review is not waiting for you"));
        }
        match action {
            EscalationAction::FixMyself => {
                let bytes = crate::fsio::require_project(
                    self.root(),
                    &review::pending_path(run_id),
                    32 * 1024 * 1024,
                )?;
                let fix = crate::engine::PendingFix::new(
                    tokio::runtime::Handle::try_current().ok(),
                    crate::hash::sha256_hex(&bytes),
                );
                // Seed deduplication from the same observation as the edit
                // baseline; an earlier event may have cached different bytes.
                self.inner
                    .project
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .hashes
                    .insert(review::pending_path(run_id), fix.hash.clone());
                self.inner
                    .fixing
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(run_id.to_string(), fix);
                // Catch a save whose notification raced with registration.
                // The serialized resume still requires changed baseline bytes.
                self.on_pending_changed(&review::pending_path(run_id));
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
                self.resume(ledger, Some(note), None).await
            }
            EscalationAction::AcceptOverride { reason } => {
                if ledger.kind == "code_change"
                    || ledger.kind == "test_dispute"
                    || ledger.kind == "question_framing"
                {
                    return Err(refused(
                        "code/test audit escalations require a verified fix or retry; they cannot be accepted with an override",
                    ));
                }
                let reason = reason.trim().to_string();
                if !ledger.attempts.last().is_some_and(review::critique_only) {
                    return Err(refused(
                        "overrides are only for review findings; this artifact fails deterministic checks — fix it, retry with a note, or discard it",
                    ));
                }
                if reason.is_empty() {
                    return Err(refused("write why you accept it as it is"));
                }
                let kind = Kind::of(&ledger.kind, &ledger.scope)
                    .ok_or_else(|| refused("unknown review kind"))?;
                let text =
                    crate::fsio::read_project_text(self.root(), &review::pending_path(run_id))?
                        .ok_or_else(|| refused("pending artifact is missing"))?;
                let value: Value = serde_json::from_str(&text)
                    .map_err(|e| refused(format!("the pending artifact is not valid JSON: {e}")))?;
                let mut ledger = ledger;
                if ledger
                    .attempts
                    .last()
                    .is_none_or(|attempt| attempt.artifact_hash != review::artifact_hash(&value))
                {
                    return Err(refused(
                        "the pending artifact changed; verify the edited candidate before overriding findings",
                    ));
                }
                if self.project().catalogue.is_some() {
                    let current = self.project().clone();
                    if ledger.source_authority.as_ref()
                        != Some(&crate::knowledge::catalogue::Catalogue::review_context(
                            &current.state,
                            &ledger,
                        )?)
                    {
                        return Err(refused(
                            "review source authority changed; run a fresh review",
                        ));
                    }
                    let mut inputs = ledger.metadata_inputs.clone();
                    inputs.remove(crate::project::STATE);
                    inputs.remove(&review::ledger_path(&ledger.run_id));
                    inputs.remove(&review::report_path(&ledger));
                    crate::execution::publication::require_metadata(self.root(), &inputs)?;
                    #[cfg(unix)]
                    if kind == Kind::QuestionBatch
                        || (matches!(
                            kind,
                            Kind::AnswerAnalysis
                                | Kind::DiagramSet
                                | Kind::SpecDraft
                                | Kind::Wireframes
                                | Kind::StorySet
                                | Kind::TestList
                                | Kind::TaskCards
                        ) && crate::knowledge::store::generations::enabled(&current)?)
                    {
                        // The escalated ledger is an output of the earlier
                        // attempt. Pin its current bytes at this explicit
                        // operator transition, rather than reuse its original
                        // pre-author absence as the publication baseline.
                        let path = review::ledger_path(&ledger.run_id);
                        let file =
                            crate::fsio::confined::inspect(self.root(), &path, 32 * 1024 * 1024)?
                                .ok_or_else(|| refused("review ledger is missing"))?;
                        inputs.insert(path, crate::execution::publication::metadata_token(&file));
                    }
                    let state = crate::fsio::confined::inspect(
                        self.root(),
                        crate::project::STATE,
                        32 * 1024 * 1024,
                    )?
                    .ok_or_else(|| refused("review state is missing"))?;
                    let observed = crate::state::StateFile::parse(
                        crate::project::STATE,
                        std::str::from_utf8(&state.bytes)
                            .map_err(|_| refused("review state is not UTF-8"))?,
                    )?;
                    if observed != current.state {
                        return Err(refused(
                            "review state changed during override preparation; reload and review again",
                        ));
                    }
                    inputs.insert(
                        crate::project::STATE.into(),
                        crate::execution::publication::metadata_token(&state),
                    );
                    ledger.publication_inputs = inputs;
                }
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
        observed: Option<Vec<u8>>,
    ) -> Result<Outcome, CoreError> {
        if ledger.kind == "code_change" {
            return self.resume_code(ledger, note, observed.as_deref()).await;
        }
        if ledger.kind == "test_dispute" {
            return self
                .resume_test_audit(ledger, note, observed.as_deref())
                .await;
        }
        let kind =
            Kind::of(&ledger.kind, &ledger.scope).ok_or_else(|| refused("unknown review kind"))?;
        if kind == Kind::Sprint0 && ledger.scope != crate::sprint0::proposal::SCOPE {
            return Err(refused(
                "this legacy planning run is retained unchanged; use a fresh reviewed proposal for plan approval",
            ));
        }
        let (value, candidate_token) = self.resume_value(&ledger, observed.as_deref())?;
        let guard = self.begin()?;
        let project = self.project().clone();
        let scope = ledger.scope.clone();
        if ledger.stop == Some(review::StopReason::IdCapacity)
            && let Some(attempt) = ledger.attempts.last()
            && attempt.artifact_hash == review::artifact_hash(&value)
        {
            let reviewed = if matches!(
                kind,
                Kind::SpecDraft
                    | Kind::StorySet
                    | Kind::Wireframes
                    | Kind::TestList
                    | Kind::TaskCards
            ) {
                attempt
                    .findings
                    .iter()
                    .filter(|finding| finding.asks())
                    .count()
            } else {
                0
            };
            if !id_capacity::checks(&project, kind, &scope, &value, reviewed).is_empty() {
                self.emit(Event::Notice {
                    level: NoticeLevel::Warning,
                    text: "The unchanged output still cannot fit the supported ID range. No repair call was sent.".into(),
                });
                return Ok(Outcome::Escalated {
                    run_id: ledger.run_id,
                    artifact: ledger.artifact,
                });
            }
        }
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
                    if kind == Kind::Sprint0 {
                        String::new()
                    } else {
                        crate::playback::required_text(
                            layer_of(&scope)?,
                            project
                                .intake
                                .get("project_type")
                                .and_then(|v| v.as_str())
                                .unwrap_or(""),
                        )
                    },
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
        let run_id = ledger.run_id.clone();
        let mut spec = self.spec(&project, kind, &scope, &params, Some((ledger, value)))?;
        spec.metadata_inputs
            .insert(review::pending_path(&run_id), candidate_token);
        spec.resume_by_user = user_attempt;
        // Setup failure must leave editor repair registered for a later save.
        self.inner
            .fixing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&run_id);
        self.review(spec, guard).await
    }

    /// Parse the same candidate buffer whose edit hash was checked. A later
    /// notification cache or filesystem read cannot substitute other bytes.
    fn resume_value(
        &self,
        ledger: &Ledger,
        observed: Option<&[u8]>,
    ) -> Result<(Value, String), CoreError> {
        let path = review::pending_path(&ledger.run_id);
        let file = crate::fsio::confined::inspect(self.root(), &path, 32 * 1024 * 1024)?
            .ok_or_else(|| refused("pending artifact is missing"))?;
        if observed.is_some_and(|bytes| bytes != file.bytes) {
            return Err(refused(
                "the pending artifact changed after its edit was inspected",
            ));
        }
        let bytes = observed.unwrap_or(&file.bytes);
        let value = serde_json::from_slice(bytes).map_err(|e| {
            refused(format!(
                "{path} is not valid JSON (line {}, column {}): {e}",
                e.line(),
                e.column()
            ))
        })?;
        Ok((value, crate::execution::publication::metadata_token(&file)))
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
        let (handle, registration) = {
            let mut fixing = self.inner.fixing.lock().unwrap_or_else(|e| e.into_inner());
            let Some(fix) = fixing.get_mut(&run_id) else {
                return;
            };
            fix.dirty = true;
            if fix.checking {
                return;
            }
            let Some(handle) = fix.handle.clone() else {
                return;
            };
            fix.checking = true;
            (handle, fix.registration.clone())
        };
        let engine = self.clone();
        handle.spawn(async move {
            loop {
                {
                    let mut fixing = engine
                        .inner
                        .fixing
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    let Some(fix) = fixing
                        .get_mut(&run_id)
                        .filter(|fix| fix.registration == registration)
                    else {
                        return;
                    };
                    fix.dirty = false;
                }
                let result = engine.resume_edited_artifact(&run_id, &registration).await;
                let again = {
                    let mut fixing = engine
                        .inner
                        .fixing
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if let Some(fix) = fixing
                        .get_mut(&run_id)
                        .filter(|fix| fix.registration == registration)
                    {
                        if fix.dirty {
                            true
                        } else {
                            fix.checking = false;
                            fix.dirty = false;
                            false
                        }
                    } else {
                        false
                    }
                };
                if let Err(error) = result {
                    engine.emit(Event::Notice {
                        level: NoticeLevel::Warning,
                        text: error.to_string(),
                    });
                }
                if !again {
                    return;
                }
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
        let run_id = resume.as_ref().map_or_else(
            || review::new_run_id(kind.schema()),
            |(l, _)| l.run_id.clone(),
        );
        let mut metadata_inputs = if kind == Kind::Sprint0 {
            let metadata = crate::execution::publication::metadata_inputs(
                project,
                &run_id,
                resume.as_ref().map(|(l, _)| l),
            )?;
            if metadata
                .get(crate::project::IDS)
                .and_then(|t| t.split(':').next())
                != project.hashes.get(crate::project::IDS).map(String::as_str)
            {
                return Err(refused("identifier allocator changed before planning"));
            }
            metadata
        } else {
            Default::default()
        };
        #[cfg(unix)]
        if project.catalogue.is_some()
            && (kind == Kind::QuestionBatch
                || (matches!(
                    kind,
                    Kind::AnswerAnalysis
                        | Kind::QuestionFraming
                        | Kind::DiagramSet
                        | Kind::SpecDraft
                        | Kind::Wireframes
                        | Kind::StorySet
                        | Kind::TestList
                        | Kind::TaskCards
                ) && crate::knowledge::store::generations::enabled(project)?))
        {
            context::merge_inputs(
                &mut metadata_inputs,
                crate::execution::publication::round::inputs(
                    project,
                    &run_id,
                    kind.schema(),
                    scope,
                )?,
            )?;
        }
        if let Some(catalogue) = &project.catalogue {
            catalogue.require_current(self.root(), &project.state)?;
            metadata_inputs.extend(catalogue.metadata.clone());
            let mut observed_bytes = 0usize;
            for (path, expected_hash) in &project.hashes {
                // The watcher also keeps advisory hashes for pending editor
                // artifacts. Only evidenced parsed project members belong to
                // this freshness set; explicit prompt references are pinned by
                // the context Reader from their actual bytes independently.
                if catalogue.entry(path).is_none() {
                    continue;
                }
                {
                    let file = crate::fsio::confined::inspect(self.root(), path, 32 * 1024 * 1024)?
                        .ok_or_else(|| refused(format!("prompt input {path} disappeared")))?;
                    observed_bytes = observed_bytes
                        .checked_add(file.bytes.len())
                        .ok_or_else(|| refused("prompt input observation budget exceeded"))?;
                    if observed_bytes > 64 * 1024 * 1024
                        || crate::hash::sha256_hex(&file.bytes) != *expected_hash
                    {
                        return Err(refused(format!(
                            "prompt input {path} changed or exceeds its observation budget"
                        )));
                    }
                    metadata_inputs.insert(
                        path.clone(),
                        crate::execution::publication::metadata_token(&file),
                    );
                }
            }
            for path in [crate::project::STATE, crate::project::IDS] {
                let file = crate::fsio::confined::inspect(self.root(), path, 32 * 1024 * 1024)?
                    .ok_or_else(|| refused(format!("{path} is missing")))?;
                metadata_inputs.insert(
                    path.into(),
                    crate::execution::publication::metadata_token(&file),
                );
            }
        }
        let frozen_inputs = if kind == Kind::Sprint0 {
            match &resume {
                Some((ledger, _)) => ledger.frozen_inputs.clone(),
                None => Some(crate::execution::StageInputs::capture(project)?),
            }
        } else {
            None
        };
        let client = self.client()?;
        let mut normalized = params.clone().with_project(project);
        if normalized.get("story_id").is_none() {
            normalized.values.push((
                "story_id",
                crate::planning::scope_story(scope)
                    .or((kind == Kind::Sprint0).then_some("sprint0"))
                    .unwrap_or("")
                    .to_string(),
            ));
        }
        if normalized.get("max_task_lines").is_none() {
            normalized.values.push((
                "max_task_lines",
                project
                    .config_u32("planning", "max_task_lines", 300)
                    .to_string(),
            ));
        }
        let params = &normalized;
        let framing_path = if kind == Kind::QuestionFraming {
            Some(
                resume
                    .as_ref()
                    .map(|(l, _)| question_framing::input_path(&l.artifact))
                    .transpose()?
                    .or_else(|| params.get("question_binding").map(str::to_string))
                    .ok_or_else(|| refused("question framing has no bound finding"))?,
            )
        } else {
            None
        };
        if let Some(path) = &framing_path {
            let binding = question_framing::load(project, path)?;
            context::merge_inputs(&mut metadata_inputs, binding.metadata.clone())?;
        }

        let mut author = Prompt::load(self.root(), kind.role())?;
        let decision_packet = if kind == Kind::QuestionBatch {
            decision_packet::prepare(
                project,
                scope,
                &run_id,
                &mut author,
                params,
                resume.as_ref().map(|(l, _)| l),
            )?
        } else {
            None
        };
        let has_decision_packet = decision_packet.is_some();
        if let Some(packet) = &decision_packet {
            context::merge_inputs(&mut metadata_inputs, packet.metadata.clone())?;
        }
        if let Some(path) = &framing_path {
            author.slots.push(crate::prompts::Slot {
                name: "Bound review finding and exact current outputs".into(),
                source: format!("file:{path}"),
                priority: 1,
                truncate: None,
            });
        }

        if kind == Kind::AnswerAnalysis {
            author.system.push_str("\nOnly supersede requirements owned by this exact interview scope. Preserve requirements from upstream layers and other stories. Add a story refinement as a new requirement without superseding its upstream contract. If the upstream design truly conflicts, raise a contradiction for the user instead.");
        }
        if kind == Kind::DiagramSet && scope == "backlog" {
            author.slots.push(crate::prompts::Slot {
                name: "Accepted backlog".into(),
                source: "file:backlog/backlog.toml".into(),
                priority: 1,
                truncate: None,
            });
            author.task.push_str("\nFor backlog playback, draw only the required epics and screen-flow graphs. Use the accepted backlog's actual epic/story IDs in labels, with stable lowercase-slug IR element IDs; preserve its priorities, dependencies and screen slugs. Represent epics as groups and stories as nodes so each element kind stays within its limit. Current-layer coverage concerns R-BLG requirements; put non-visual rules into compact not_drawn entries. Do not redraw the upstream contract diagrams. Keep labels and reasons short.");
        }
        if crate::planning::scope_story(scope).is_some()
            && matches!(kind, Kind::QuestionBatch | Kind::AnswerAnalysis)
        {
            author.slots.push(crate::prompts::Slot {
                name: "Story being refined".into(),
                source: "story:{story_id}".into(),
                priority: 1,
                truncate: None,
            });
            author.slots.push(crate::prompts::Slot {
                name: "Contracts used by this story".into(),
                source: "contracts:for:{story_id}".into(),
                priority: 2,
                truncate: Some(crate::prompts::Truncate::Head),
            });
            author.system.push_str("\nThis is a story refinement interview. Resolve only this story's inputs, outputs, error/empty states, permissions and edge cases. The approved upstream design remains authoritative.");
        }
        if kind == Kind::Wireframes
            && let Some(id) = crate::planning::scope_story(scope)
            && let Some(story) = project.backlog.stories.iter().find(|s| s.id == id)
        {
            let names = story
                .screens
                .iter()
                .map(|screen| format!("{}-{screen}", id.to_lowercase()))
                .collect::<Vec<_>>()
                .join(", ");
            author.task.push_str(&format!("\nRequired main wireframe names: {names}. Prefix every error/empty variant with {}- too. Use only this story's AC IDs.", id.to_lowercase()));
        }
        if matches!(kind, Kind::TaskCards | Kind::Sprint0) {
            author.slots.push(crate::prompts::Slot {
                name: "Existing project files".into(),
                source: "files:existing".into(),
                priority: 1,
                truncate: None,
            });
            author.task.push_str("\nFor a file that does not yet exist, declare it in files as new:<relative-path>. Existing files must use their path without new:. Never include a read-only file in a task write list. Every context_files entry must already exist; always include CONVENTIONS.md. Keep dependencies acyclic and preserve the approved test names and covers.");
        }
        let budget = client.config().prompt_budget(author.max_tokens);
        if kind == Kind::Sprint0 {
            let retained = crate::sprint0::retained_test_names(project).map_err(refused)?;
            if !retained.is_empty() {
                author.task.push_str(&format!(
                    "\nRetained frozen test names (do not reuse or modify): {}",
                    retained.into_iter().collect::<Vec<_>>().join(", ")
                ));
            }
            author.system.push_str("\nPlan Sprint 0 only: repository structure, a minimal end-to-end path through every approved architecture container, and scripts/check.sh wired into CI. No business logic. Every card must have story=sprint0. Use globally unique active requirement/contract IDs for all traces; do not use story-local AC numbers. Define smoke-test names for this walking skeleton, not the complete business-feature test lists. Preserve approved public signatures. Include every container in the plan and explain each connection in behaviour steps.");
        }
        // Over budget: refused before anything is sent (spec/02 §6).
        let asm = context::assemble(project, &author, params, None, budget)?;
        let (inputs, input_versions) = context::inputs_observed(project, &author, params)?;
        context::merge_inputs(&mut metadata_inputs, asm.metadata_inputs.clone())?;
        context::merge_inputs(&mut metadata_inputs, input_versions)?;
        let mut repairer = Prompt::load(self.root(), "repairer")?;
        if has_decision_packet {
            repairer.require_review_inputs();
        }
        if matches!(kind, Kind::TaskCards | Kind::Sprint0) {
            repairer.role = "task-carder".into();
            repairer.system.push_str("\nYou are the task carder revising your cards. A G10 failure means split this task; preserve the approved test list and assign each test exactly once. Only one automatic revision is allowed.");
        }
        let round = params
            .get("round")
            .and_then(|r| r.parse().ok())
            .unwrap_or(0);
        let artifact = match kind {
            Kind::QuestionFraming => question_framing::artifact_path(
                framing_path
                    .as_deref()
                    .ok_or_else(|| refused("missing framing input"))?,
            )?,
            Kind::Sprint0 => crate::sprint0::proposal::KEY.to_string(),
            Kind::StorySet => crate::planning::STORE.to_string(),
            Kind::Wireframes => crate::planning::wireframe_dir(
                crate::planning::scope_story(scope)
                    .ok_or_else(|| refused("wireframes need a story"))?,
            ),
            Kind::TestList => crate::planning::tests_key(
                crate::planning::scope_story(scope).ok_or_else(|| refused("tests need a story"))?,
            ),
            Kind::TaskCards => crate::planning::tasks_key(
                crate::planning::scope_story(scope).ok_or_else(|| refused("tasks need a story"))?,
            ),
            Kind::QuestionBatch => interview::round_path(scope, round),
            Kind::AnswerAnalysis => format!("{}#analysis", interview::round_path(scope, round)),
            Kind::DiagramSet => crate::playback::dir(layer_of(scope)?),
            Kind::SpecDraft => crate::gates::draft_key(layer_of(scope)?)
                .ok_or_else(|| refused(format!("{scope} has no layer documents")))?
                .to_string(),
        };
        let p2 = project;
        let s1 = scope.to_string();
        let s2 = scope.to_string();
        let (precheck, verify): (review::Check<'a>, review::Check<'a>) = match kind {
            Kind::QuestionFraming => {
                let path = framing_path
                    .clone()
                    .ok_or_else(|| refused("missing framing input"))?;
                (
                    Box::new(|v| crate::operator_question::check(v, "")),
                    Box::new(move |_| question_framing::check(p2, &path)),
                )
            }

            Kind::Sprint0 => (
                Box::new(move |v| crate::sprint0::check(p2, v)),
                Box::new(|_| Vec::new()),
            ),
            Kind::QuestionBatch => (
                Box::new(move |v: &Value| {
                    let mut issues = precheck_batch(p2, &s1, v);
                    if let Some(packet) = &decision_packet {
                        issues.extend(decision_packet::check(p2, v, packet.target.as_deref()));
                    }
                    issues
                }),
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
            Kind::StorySet => (
                Box::new(move |v| crate::planning::artifacts::check_stories(p2, v)),
                Box::new(|_| Vec::new()),
            ),
            Kind::TestList => (
                Box::new(move |v| {
                    crate::planning::artifacts::check_tests(
                        p2,
                        crate::planning::scope_story(&s1).unwrap_or(""),
                        v,
                    )
                }),
                Box::new(|_| Vec::new()),
            ),
            Kind::TaskCards => (
                Box::new(move |v| {
                    crate::planning::artifacts::check_tasks(
                        p2,
                        crate::planning::scope_story(&s1).unwrap_or(""),
                        v,
                    )
                }),
                Box::new(|_| Vec::new()),
            ),
            Kind::Wireframes => (
                Box::new(move |v| {
                    precheck_wireframes(p2, crate::planning::scope_story(&s1).unwrap_or(""), v)
                }),
                Box::new(move |v| verify_diagrams(p2, v)),
            ),
            Kind::SpecDraft => {
                let layer = layer_of(scope)?;
                (
                    Box::new(move |v: &Value| precheck_draft(p2, layer, v)),
                    Box::new(move |v: &Value| verify_draft(p2, layer, v)),
                )
            }
        };
        let original_precheck = precheck;
        let capacity_scope = scope.to_string();
        let precheck: review::Check<'a> = Box::new(move |value| {
            let issues = id_capacity::author_checks(project, kind, &capacity_scope, value);
            if issues.is_empty() {
                original_precheck(value)
            } else {
                issues
            }
        });
        let mut critique = critique_for(project, kind, scope, &client, self.root())?;
        if has_decision_packet && let Some(c) = &mut critique {
            c.reviewer.require_review_inputs();
            c.question_review = true;
        }
        context::merge_inputs(
            &mut metadata_inputs,
            context::declared_inputs(project, &repairer, params)?,
        )?;
        if let Some(c) = &critique {
            context::merge_inputs(
                &mut metadata_inputs,
                context::declared_inputs(project, &c.reviewer, params)?,
            )?;
        }
        Ok(Spec {
            project,
            frozen_inputs,
            metadata_inputs,
            run_id,
            kind: kind.schema(),
            kind_text: kind.text(),
            artifact,
            author_role: author.role.clone(),
            scope: scope.to_string(),
            project_name: project.name.clone(),
            max_attempts: if matches!(kind, Kind::TaskCards | Kind::Sprint0) {
                2
            } else {
                project.config_u32("review", "max_attempts", 4).clamp(2, 6)
            },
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
            input_limit: None,
            repair_temperature: project.config_f32(
                "review",
                "repair_temperature",
                repairer.temperature,
            ),
            repairer,
            inputs,
            author_admission: None,
            precheck,
            verify,
            critique,
            resume,
            resume_by_user: false,
            repair_first: Vec::new(),
            code_evidence: None,
        })
    }

    async fn review(&self, spec: Spec<'_>, guard: TaskGuard) -> Result<Outcome, CoreError> {
        let client = self.client()?;
        let kind =
            Kind::of(spec.kind, &spec.scope).ok_or_else(|| refused("unknown review kind"))?;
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
        mut ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        let publication = matches!(
            kind,
            Kind::QuestionFraming
                | Kind::QuestionBatch
                | Kind::AnswerAnalysis
                | Kind::DiagramSet
                | Kind::SpecDraft
        )
        .then(|| {
            self.inner
                .publication
                .lock()
                .unwrap_or_else(|e| e.into_inner())
        });
        let scope = scope.to_string();
        // Blocking findings on documents that need a decision become open
        // questions (spec/03 §3b), unless the user has just judged them with an
        // override. On analyses and layer diagrams they stay in the review panel, where
        // the user can ask them (`AskFinding`).
        let asks: Vec<review::FindingRecord> = ledger
            .attempts
            .last()
            .filter(|_| {
                reason.is_none()
                    && matches!(
                        kind,
                        Kind::SpecDraft
                            | Kind::StorySet
                            | Kind::Wireframes
                            | Kind::TestList
                            | Kind::TaskCards
                    )
            })
            .map(|a| a.findings.iter().filter(|f| f.asks()).cloned().collect())
            .unwrap_or_default();
        let question_origin = ledger.attempts.last().map(|a| {
            (
                ledger.artifact.clone(),
                ledger.run_id.clone(),
                a.artifact_hash.clone(),
            )
        });
        let project = self.project().clone();
        let capacity = id_capacity::checks(&project, kind, &scope, &value, asks.len());
        if !capacity.is_empty() {
            #[cfg(unix)]
            if project.catalogue.is_some()
                && crate::knowledge::store::generations::enabled(&project)?
                && matches!(
                    kind,
                    Kind::QuestionBatch
                        | Kind::AnswerAnalysis
                        | Kind::DiagramSet
                        | Kind::SpecDraft
                        | Kind::StorySet
                        | Kind::Wireframes
                        | Kind::TestList
                        | Kind::TaskCards
                        | Kind::QuestionFraming
                )
                && let Some(outcome) =
                    crate::knowledge::store::generations::committed_question_outcome(
                        &project, &ledger, &value,
                    )?
            {
                return Ok(outcome);
            }
            review::capacity_failed(&mut ledger, &capacity);
            drop(publication);
            self.record(&ledger, Some(&value), reason.as_deref())?;
            self.reload();
            self.emit(Event::Notice {level:NoticeLevel::Warning,text:"The reviewed output cannot fit the supported ID range. No canonical output was published.".into()});
            return Ok(Outcome::Escalated {
                run_id: ledger.run_id,
                artifact: ledger.artifact,
            });
        }
        let outcome = match kind {
            Kind::QuestionFraming => self.publish_framed_question(&project, &value, &mut ledger)?,

            Kind::Sprint0 => self.publish_plan_proposal(&project, value, ledger, reason)?,
            #[cfg(unix)]
            Kind::Wireframes
                if project.catalogue.is_some()
                    && crate::knowledge::store::generations::enabled(&project)? =>
            {
                let publication = self
                    .inner
                    .publication
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let outcome = self.publish_reviewed_wireframes(value, ledger, reason)?;
                drop(publication);
                self.reload();
                return Ok(outcome);
            }
            #[cfg(unix)]
            Kind::StorySet
                if project.catalogue.is_some()
                    && crate::knowledge::store::generations::enabled(&project)? =>
            {
                let publication = self
                    .inner
                    .publication
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let outcome = self.publish_reviewed_stories(value, ledger, reason)?;
                drop(publication);
                self.reload();
                return Ok(outcome);
            }
            #[cfg(unix)]
            Kind::TestList | Kind::TaskCards
                if project.catalogue.is_some()
                    && crate::knowledge::store::generations::enabled(&project)? =>
            {
                let publication = self
                    .inner
                    .publication
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let outcome = self.publish_reviewed_refinement(value, ledger, reason)?;
                drop(publication);
                self.reload();
                return Ok(outcome);
            }
            Kind::StorySet | Kind::Wireframes | Kind::TestList | Kind::TaskCards => {
                self.accept_planning(kind, &scope, &value, &ledger, reason.as_deref())?
            }
            Kind::SpecDraft => {
                #[cfg(unix)]
                if project.catalogue.is_some()
                    && crate::knowledge::store::generations::enabled(&project)?
                {
                    let outcome = self.publish_reviewed_documents(value, ledger, reason)?;
                    drop(publication);
                    self.reload();
                    return Ok(outcome);
                }
                let draft: crate::docs::SpecDraft = serde_json::from_value(value.clone())
                    .map_err(|e| refused(format!("accepted documents: {e}")))?;
                let layer = layer_of(&scope)?;
                let (c, written, questions) =
                    crate::drafting::apply(&project, layer, &draft, &now_rfc3339());
                self.apply_reviewed(&c, &mut ledger)?;
                // Kept for Redraft and for repairing one finding later.
                self.record_inner(&ledger, Some(&value), reason.as_deref())?;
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
                #[cfg(unix)]
                if project.catalogue.is_some() {
                    let outcome = self.publish_reviewed_round(value, ledger, reason)?;
                    // This kind has no automatic finding-question or backlog
                    // transition postlude; the complete round is already saved.
                    drop(publication);
                    self.reload();
                    return Ok(outcome);
                }
                let batch: QuestionBatch = serde_json::from_value(value)
                    .map_err(|e| refused(format!("accepted batch: {e}")))?;
                let (c, ids) = interview::apply_batch(&project, &scope, &batch, &now_rfc3339());
                self.apply_reviewed(&c, &mut ledger)?;
                let round = interview::last_round(&project, &scope).map_or(1, |(n, _)| n + 1);
                let layer = layer_of(&scope)?;
                self.record_inner(&ledger, None, reason.as_deref())?;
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
                #[cfg(unix)]
                if project.catalogue.is_some()
                    && crate::knowledge::store::generations::enabled(&project)?
                {
                    let outcome = self.publish_reviewed_analysis(value, ledger, reason)?;
                    drop(publication);
                    self.reload();
                    return Ok(outcome);
                }
                let a: AnswerAnalysis = serde_json::from_value(value)
                    .map_err(|e| refused(format!("accepted analysis: {e}")))?;
                let (c, summary) = interview::apply_analysis(&project, &scope, &a, &now_rfc3339());
                self.apply_reviewed(&c, &mut ledger)?;
                let layer = layer_of(&scope)?;
                self.record_inner(&ledger, None, reason.as_deref())?;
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
                #[cfg(unix)]
                if project.catalogue.is_some()
                    && crate::knowledge::store::generations::enabled(&project)?
                {
                    let outcome = self.publish_reviewed_diagrams(value, ledger, reason)?;
                    drop(publication);
                    self.reload();
                    return Ok(outcome);
                }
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
                self.apply_reviewed(&c, &mut ledger)?;
                self.record_inner(&ledger, None, reason.as_deref())?;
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
        drop(publication);
        self.finding_questions(&scope, &asks, question_origin.as_ref())?;
        self.reload();
        if matches!(kind, Kind::Wireframes | Kind::TestList | Kind::TaskCards)
            && self.project().layer_state(Layer::Backlog) == LayerState::Drafting
            && crate::planning::gates::backlog_ready(&self.project()).passed
        {
            self.move_layer(Layer::Backlog, Trigger::FinishRefinement, Guards::default())?;
            self.reload();
        }
        Ok(outcome)
    }

    /// Ledger, report, pending artifact and `state.toml` record (spec/15 §7).
    fn apply_reviewed(&self, changes: &Changes, ledger: &mut Ledger) -> Result<(), CoreError> {
        crate::execution::require_current(ledger, self.root())?;
        let eligible = |path: &str| {
            path.starts_with("docs/")
                || path.starts_with("backlog/")
                || path.starts_with("sprints/")
        };
        let mut outputs: std::collections::BTreeMap<_, _> = changes
            .files
            .iter()
            .filter(|(path, _)| eligible(path))
            .map(|(path, text)| (path.clone(), crate::hash::sha256_hex(text.as_bytes())))
            .collect();
        let removed: std::collections::BTreeSet<_> = changes
            .remove
            .iter()
            .filter(|path| eligible(path))
            .cloned()
            .collect();
        for path in &removed {
            outputs.remove(path);
        }
        self.apply_changes(changes)?;
        ledger.written_outputs = outputs;
        ledger.removed_outputs = removed.into_iter().collect();
        Ok(())
    }
    fn record(
        &self,
        ledger: &Ledger,
        pending: Option<&Value>,
        reason: Option<&str>,
    ) -> Result<Ledger, CoreError> {
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.record_inner(ledger, pending, reason)
    }
    fn record_inner(
        &self,
        ledger: &Ledger,
        pending: Option<&Value>,
        reason: Option<&str>,
    ) -> Result<Ledger, CoreError> {
        let path = review::pending_path(&ledger.run_id);
        let mut stored = ledger.clone();
        if let Some(expected) = ledger.metadata_inputs.get(&path) {
            // An escalation must preserve a newer user save just as acceptance
            // must refuse a stale candidate. Check before any record writes.
            crate::execution::publication::require_metadata(
                self.root(),
                &std::collections::BTreeMap::from([(path.clone(), expected.clone())]),
            )?;
        }
        if let Some(value) = pending {
            let current = crate::fsio::confined::inspect(self.root(), &path, 32 * 1024 * 1024)?;
            let same_value = current.as_ref().is_some_and(|file| {
                serde_json::from_slice::<Value>(&file.bytes).is_ok_and(|v| v == *value)
            });
            if !same_value {
                let json =
                    serde_json::to_string_pretty(value).map_err(|e| refused(e.to_string()))? + "\n";
                if let Some(expected) = ledger.metadata_inputs.get(&path) {
                    crate::execution::publication::require_metadata(
                        self.root(),
                        &std::collections::BTreeMap::from([(path.clone(), expected.clone())]),
                    )?;
                }
                self.write(&path, json.as_bytes())?;
                if stored.metadata_inputs.contains_key(&path) {
                    let written =
                        crate::fsio::confined::inspect(self.root(), &path, 32 * 1024 * 1024)?
                            .ok_or_else(|| refused("written pending artifact is missing"))?;
                    if written.bytes != json.as_bytes() {
                        return Err(refused(
                            "pending artifact changed during record publication",
                        ));
                    }
                    // Advance only this framework-owned output from exact bytes
                    // actually written, never from an unrelated later save.
                    stored.metadata_inputs.insert(
                        path.clone(),
                        crate::execution::publication::metadata_token(&written),
                    );
                }
            }
        }
        let ledger = &stored;
        let text = toml::to_string(ledger).map_err(|e| refused(format!("ledger: {e}")))?;
        self.write(&review::ledger_path(&ledger.run_id), text.as_bytes())?;
        self.write(
            &review::report_path(ledger),
            review::report_markdown(ledger).as_bytes(),
        )?;
        let artifact = ledger.artifact.clone();
        let rec = ReviewRecord {
            status: ledger.status,
            run_id: ledger.run_id.clone(),
            at: now_rfc3339(),
            reason: reason.map(str::to_string),
        };
        self.save_state(|s| {
            if rec.status == ReviewStatus::Discarded {
                s.review.retain(|_, record| record.run_id != ledger.run_id);
            } else {
                for existing in s.review.values_mut().filter(|r| r.run_id == ledger.run_id) {
                    *existing = rec.clone();
                }
                s.review.insert(artifact, rec.clone());
            }
        })?;
        Ok(stored)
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

/// Literal decision material is never reconstructed from prose or drawings.
fn question_docs(value: &Value, keys: &[&str]) -> Vec<RenderedDoc> {
    crate::operator_question::review_documents(value, keys)
}

/// Layer documents as the reviewer reads them: the Markdown qboot would
/// write, one section per `##` heading.
fn draft_docs(scope: &str, v: &Value) -> Vec<RenderedDoc> {
    let mut docs = draft_docs_body(scope, v);
    docs.extend(question_docs(v, &["new_questions"]));
    docs
}

fn draft_docs_body(scope: &str, v: &Value) -> Vec<RenderedDoc> {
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

fn planning_docs(project: &Project, kind: Kind, scope: &str, value: &Value) -> Vec<RenderedDoc> {
    let mut docs = planning_docs_body(project, kind, scope, value);
    docs.extend(question_docs(value, &["new_questions"]));
    docs
}

fn planning_docs_body(
    project: &Project,
    kind: Kind,
    scope: &str,
    value: &Value,
) -> Vec<RenderedDoc> {
    if kind == Kind::Sprint0 {
        return crate::sprint0::documents(project, value);
    }
    use crate::planning::{self, artifacts};
    let id = planning::scope_story(scope).unwrap_or("");
    let changes = match kind {
        Kind::StorySet => serde_json::from_value(value.clone())
            .ok()
            .map(|set| artifacts::apply_stories(project, &set, "review").0),
        Kind::TestList => serde_json::from_value(value.clone())
            .ok()
            .map(|list| artifacts::apply_tests(project, &list)),
        Kind::TaskCards => serde_json::from_value(value.clone())
            .ok()
            .map(|cards| artifacts::apply_tasks(project, id, &cards)),
        _ => None,
    };
    changes
        .into_iter()
        .flat_map(|c| c.files)
        .filter(|(path, _)| {
            path.starts_with("backlog/stories/") || path.starts_with("backlog/tasks/")
        })
        .map(|(name, text)| {
            let mut parts = text.split("\n## ");
            let head = parts.next().unwrap_or("").trim().to_string();
            RenderedDoc {
                name,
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
        Kind::QuestionFraming => "operator_questions",
        Kind::QuestionBatch => "operator_questions",
        Kind::AnswerAnalysis => "analysis",
        Kind::DiagramSet => "diagrams",
        Kind::SpecDraft => "documents",
        Kind::StorySet => "story_set",
        Kind::Wireframes => "diagrams",
        Kind::TestList => "test_list",
        Kind::TaskCards | Kind::Sprint0 => "task_cards",
    };
    let mut lenses = if kind == Kind::QuestionFraming {
        vec!["faithfulness".into(), "prose".into()]
    } else {
        project.lenses(key)
    };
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
        Kind::QuestionFraming => Box::new(|v| {
            vec![RenderedDoc {
                name: "question".into(),
                head: "# Operator decision".into(),
                sections: vec![serde_json::to_string_pretty(v).unwrap_or_default()],
            }]
        }),
        Kind::QuestionBatch => Box::new(|v| question_docs(v, &["questions", "contradictions"])),
        Kind::AnswerAnalysis => Box::new(|v: &Value| {
            let mut docs = vec![analysis_doc(v)];
            docs.extend(question_docs(v, &["contradictions"]));
            docs
        }),
        Kind::DiagramSet => Box::new(move |v: &Value| diagram_docs(project, v)),
        Kind::StorySet | Kind::TestList | Kind::TaskCards | Kind::Sprint0 => {
            let scope = scope.to_string();
            Box::new(move |v| planning_docs(project, kind, &scope, v))
        }
        Kind::Wireframes => Box::new(move |v| diagram_docs(project, v)),
        Kind::SpecDraft => {
            let scope = scope.to_string();
            Box::new(move |v: &Value| draft_docs(&scope, v))
        }
    };
    let mut active_ids = project.active_ids();
    let story_ids = crate::planning::scope_story(scope)
        .and_then(|id| crate::planning::StoryDoc::read(project, id))
        .map(|doc| {
            let story = crate::planning::scope_story(scope).unwrap_or("");
            let mut ids = layer_ids(project, scope);
            ids.extend(crate::planning::tags(&doc.text));
            // AC tags are local to this one story. Both spellings refer to the
            // same criterion, so valid raw-AC findings must not be dropped.
            ids.extend(doc.acceptance.iter().map(|a| a.id.clone()));
            ids.extend(doc.acceptance.iter().map(|a| format!("{story}/{}", a.id)));
            active_ids.extend(doc.acceptance.iter().map(|a| a.id.clone()));
            active_ids.extend(
                doc.acceptance
                    .into_iter()
                    .map(|a| format!("{story}/{}", a.id)),
            );
            active_ids.extend(crate::planning::gates::transitions(project));
            ids
        });
    Ok(Some(review::Critique {
        literal_artifact: None,
        meaning: None,
        question_projector: None,
        literal_inputs: None,
        question_reviewer: None,
        question_review: false,
        budget: client.config().prompt_budget(reviewer.max_tokens),
        temperature: project.config_f32("review", "critic_temperature", reviewer.temperature),
        artifact_kind: format!("{scope} {}", kind.text()),
        evidence_kinds: match kind {
            Kind::AnswerAnalysis => review::ANALYSIS_EVIDENCE,
            Kind::DiagramSet | Kind::Wireframes => review::DIAGRAM_EVIDENCE,
            _ => review::DOCUMENT_EVIDENCE,
        },
        lenses,
        reviewer,
        render,
        active_ids,
        in_scope: match kind {
            Kind::QuestionFraming | Kind::AnswerAnalysis | Kind::QuestionBatch => None,
            Kind::DiagramSet | Kind::SpecDraft => Some(layer_ids(project, scope)),
            Kind::StorySet | Kind::Sprint0 => None,
            Kind::Wireframes | Kind::TestList | Kind::TaskCards => story_ids,
        },
    }))
}

/// The active requirements and assumptions of one layer.
fn layer_ids(project: &Project, scope: &str) -> std::collections::BTreeSet<String> {
    let r = project
        .requirements
        .items
        .iter()
        .filter(|r| crate::planning::in_scope(&r.layer, &r.story, scope) && r.status == "active")
        .map(|r| r.id.clone());
    let a = project
        .assumptions
        .items
        .iter()
        .filter(|a| crate::planning::in_scope(&a.layer, &a.story, scope) && a.status == "active")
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
    let mut docs = diagram_docs_body(project, v);
    docs.extend(question_docs(v, &["new_questions"]));
    docs
}

fn diagram_docs_body(project: &Project, v: &Value) -> Vec<RenderedDoc> {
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

fn precheck_wireframes(project: &Project, id: &str, value: &Value) -> Vec<SemanticIssue> {
    let mut issues = crate::planning::artifacts::schema("diagram_set", value);
    let Some(story) = project.backlog.stories.iter().find(|s| s.id == id) else {
        return vec![SemanticIssue {
            code: "wireframes.story".into(),
            path: String::new(),
            message: "unknown story".into(),
        }];
    };
    let mut active: Vec<_> = project.active_ids().into_iter().collect();
    active.extend(
        crate::planning::StoryDoc::read(project, id)
            .into_iter()
            .flat_map(|s| s.acceptance.into_iter().map(|a| a.id)),
    );
    let ctx = validators::DiagramSetContext {
        required: story
            .screens
            .iter()
            .map(|s| {
                (
                    format!("{}-{s}", id.to_lowercase()),
                    qboot_diagram::Kind::Wireframe,
                )
            })
            .collect(),
        min_of_kind: Vec::new(),
        active_ids: active,
        open_questions: project
            .questions
            .items
            .iter()
            .filter(|q| {
                q.status == "open"
                    && crate::planning::in_scope(
                        &q.layer,
                        &q.story,
                        &crate::planning::story_scope(id),
                    )
            })
            .map(|q| q.id.clone())
            .collect(),
        layer_requirements: Vec::new(),
        allow_ac: true,
    };
    issues.extend(validators::diagram_set(value, &ctx));
    if value
        .get("not_drawn")
        .and_then(Value::as_array)
        .is_some_and(|v| !v.is_empty())
    {
        issues.push(SemanticIssue {
            code: "wireframes.not_drawn".into(),
            path: String::new(),
            message: "wireframes must have an empty not_drawn list".into(),
        });
    }
    if let Ok(set) = shape::<crate::playback::DiagramSet>(value) {
        let own_ac: std::collections::BTreeSet<_> = crate::planning::StoryDoc::read(project, id)
            .into_iter()
            .flat_map(|d| d.acceptance.into_iter().map(|a| a.id))
            .collect();
        for d in set.diagrams {
            for tag in crate::playback::tags_of(&d)
                .into_iter()
                .filter(|tag| tag.starts_with("AC"))
            {
                if !own_ac.contains(tag) {
                    issues.push(SemanticIssue {
                        code: "wireframes.ac".into(),
                        path: String::new(),
                        message: format!("{tag} is not an acceptance criterion of {id}"),
                    });
                }
            }
            if d.kind != qboot_diagram::Kind::Wireframe
                || !d.name.starts_with(&format!("{}-", id.to_lowercase()))
            {
                issues.push(SemanticIssue {
                    code: "wireframes.name".into(),
                    path: String::new(),
                    message: "use wireframe kind and names story-NNN-<screen>".into(),
                });
            }
        }
    }
    issues
}

impl Engine {
    pub(crate) async fn plan_sprint0(&self) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.reload();
        let project = self.project().clone();
        if Layer::ALL
            .iter()
            .any(|&l| project.layer_state(l) != LayerState::Approved)
            || !crate::gates::g11(&project).0.passed
        {
            return Err(refused(
                "approve every design layer, including the backlog, before planning Sprint 0",
            ));
        }
        if !project.backlog.stories.iter().any(|s| s.walking_skeleton) {
            return Err(refused(
                "the approved backlog has no walking-skeleton story",
            ));
        }
        self.require_no_escalation("sprint0")?;
        if self.root().join(crate::sprint0::PLAN).exists() {
            return self.continue_sprint0().await;
        }
        self.propose_sprint0().await
    }

    async fn continue_sprint0(&self) -> Result<Outcome, CoreError> {
        self.reload();
        self.save_state(|state| state.project.sprint0_ready = false)?;
        let project = self.project().clone();
        if !crate::sprint0::review_gate(&project, false).passed {
            return Err(refused(
                "review the changed Sprint 0 plan and task cards before continuing",
            ));
        }
        let automated = project.config_bool("planning", "run_code_loop", true);
        if automated {
            for id in crate::sprint0::task_ids(&project) {
                let outcome = self.run_code_task(&id).await?;
                if matches!(outcome, Outcome::Escalated { .. }) {
                    return Ok(outcome);
                }
            }
        }
        self.reload();
        let project = self.project().clone();
        let mut reports = vec![
            crate::gates::g11(&project).0,
            crate::sprint0::review_gate(&project, automated),
            crate::sprint0::size_gate(&project),
        ];
        let guard = self.begin()?;
        let cancel = guard.token.clone();
        let engine = self.clone();
        let timeout = std::time::Duration::from_secs(project.checks_timeout_s());
        let g12 = tokio::task::spawn_blocking(move || {
            crate::gates::g12(engine.root(), timeout, &cancel, &mut |stream, line| {
                engine.emit(Event::CommandOutput {
                    stream,
                    line: line.into(),
                })
            })
            .0
        })
        .await
        .map_err(|e| refused(e.to_string()))?;
        drop(guard);
        reports.push(g12);
        for report in &reports {
            self.emit(Event::GateResult {
                report: report.clone(),
            });
        }
        let at = now_rfc3339();
        let stamp: String = at.chars().filter(char::is_ascii_digit).collect();
        let path = format!("docs/reports/{stamp}-sprint0-ready.md");
        self.write(
            &path,
            crate::gates::report_markdown("Sprint 0 readiness", &at, &reports).as_bytes(),
        )?;
        let passed = reports.iter().all(|r| r.passed);
        self.save_state(|state| state.project.sprint0_ready = passed)?;
        self.reload();
        Ok(Outcome::Checked {
            reports,
            report_path: Some(path),
        })
    }

    fn accept_planning(
        &self,
        kind: Kind,
        scope: &str,
        value: &Value,
        ledger: &Ledger,
        reason: Option<&str>,
    ) -> Result<Outcome, CoreError> {
        use crate::planning::{self, artifacts};
        let project = self.project().clone();
        let id = planning::scope_story(scope).unwrap_or("");
        let (changes, questions) = match kind {
            Kind::StorySet => artifacts::apply_stories(
                &project,
                &serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?,
                &now_rfc3339(),
            ),
            Kind::TestList => (
                artifacts::apply_tests(
                    &project,
                    &serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?,
                ),
                Vec::new(),
            ),
            Kind::TaskCards => (
                artifacts::apply_tasks(
                    &project,
                    id,
                    &serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?,
                ),
                Vec::new(),
            ),
            Kind::Wireframes => crate::playback::apply_scoped(
                &project,
                scope,
                &planning::wireframe_dir(id),
                &serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?,
                &ledger.run_id,
                &now_rfc3339(),
            ),
            _ => return Err(refused("unknown planning artifact")),
        };
        let documents: Vec<_> = changes
            .files
            .iter()
            .filter(|(p, _)| {
                p.ends_with(".md") || p.ends_with(".json") || p.as_str() == planning::STORE
            })
            .map(|(p, _)| p.clone())
            .collect();
        let publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut ledger = ledger.clone();
        self.apply_reviewed(&changes, &mut ledger)?;
        self.record_inner(&ledger, Some(value), reason)?;
        let record = ReviewRecord {
            status: ledger.status,
            run_id: ledger.run_id.clone(),
            at: now_rfc3339(),
            reason: reason.map(str::to_string),
        };
        self.save_state(|s| {
            for path in &documents {
                s.review.insert(path.clone(), record.clone());
            }
        })?;
        drop(publication);
        self.reload();
        if kind == Kind::StorySet {
            // Split is the last part of closing the backlog interview. Acceptance
            // never starts refinement or approves the layer.
            if self.project().layer_state(Layer::Backlog) == LayerState::Interviewing {
                self.move_layer(
                    Layer::Backlog,
                    Trigger::CloseInterview { force: true },
                    Guards::default(),
                )?;
            }
        }
        Ok(Outcome::Drafted {
            documents,
            questions,
        })
    }

    pub(crate) async fn split_backlog(&self) -> Result<Outcome, CoreError> {
        if self.project().layer_state(Layer::Backlog) != LayerState::Playback {
            return Err(refused(
                "close the backlog interview before splitting again",
            ));
        }
        self.run_split().await
    }

    async fn run_split(&self) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.require_no_escalation("backlog")?;
        if !matches!(
            self.project().layer_state(Layer::Backlog),
            LayerState::Interviewing | LayerState::Playback
        ) {
            return Err(refused("split during the backlog interview or playback"));
        }
        let guard = self.begin()?;
        let project = self.project().clone();
        let params = planning_params(&project, "backlog", "");
        let spec = self.spec(&project, Kind::StorySet, "backlog", &params, None)?;
        self.review(spec, guard).await
    }

    pub(crate) async fn refine_story(
        &self,
        id: &str,
        step: crate::planning::RefineStep,
    ) -> Result<Outcome, CoreError> {
        use crate::planning::{self, RefineStep, artifacts};
        self.writable()?;
        if !matches!(
            self.project().layer_state(Layer::Backlog),
            LayerState::Drafting | LayerState::Review
        ) {
            return Err(refused("start backlog refinement first"));
        }
        let scope = planning::story_scope(id);
        self.require_no_escalation(&scope)?;
        let mut project = self.project().clone();
        let story = project
            .backlog
            .stories
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| refused("unknown story"))?;
        story.refine_started = true;
        if step == RefineStep::Interview {
            story.interview_closed = false;
        }
        let mut changes = Changes::default();
        artifacts::save_backlog(&mut changes, &project.backlog);
        if interview::coverage_for(&project, &scope).is_none() {
            changes
                .files
                .extend(interview::start(&project, &scope).files);
        }
        self.apply(&changes)?;
        self.reload();
        if step == RefineStep::Interview {
            return Ok(Outcome::Done);
        }
        if !self
            .project()
            .backlog
            .stories
            .iter()
            .any(|s| s.id == id && s.interview_closed)
        {
            return Err(refused(
                "close the story interview before generating refinement artifacts",
            ));
        }
        if step == RefineStep::Tasks
            && !planning::gates::ready(
                &self.project(),
                &project
                    .backlog
                    .stories
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .ok_or_else(|| refused("unknown story"))?,
            )
        {
            return Err(refused("the story must be Ready before task cards"));
        }
        let guard = self.begin()?;
        let project = self.project().clone();
        let params = planning_params(&project, &scope, id);
        let kind = match step {
            RefineStep::Wireframes => Kind::Wireframes,
            RefineStep::Tests => Kind::TestList,
            RefineStep::Tasks => Kind::TaskCards,
            RefineStep::Interview => unreachable!(),
        };
        let spec = self.spec(&project, kind, &scope, &params, None)?;
        self.review(spec, guard).await
    }

    pub(crate) fn close_story_interview(
        &self,
        id: &str,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        use crate::planning::{self, artifacts};
        self.writable()?;
        let scope = planning::story_scope(id);
        self.require_interviewing(&scope)?;
        self.require_no_escalation(&scope)?;
        let g3 = crate::gates::g3(&self.project(), &scope);
        self.emit(Event::GateResult { report: g3.clone() });
        let reason = reason
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if !g3.passed && reason.is_none() {
            return Err(refused(
                "G3 fails; finish the interview or provide a close reason",
            ));
        }
        let mut backlog = self.project().backlog.clone();
        let story = backlog
            .stories
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| refused("unknown story"))?;
        story.interview_closed = true;
        if !g3.passed {
            story.overrides.push(Override {
                gate: "G3".into(),
                at: now_rfc3339(),
                reason: reason.unwrap_or_default(),
            });
        }
        let mut changes = Changes::default();
        artifacts::save_backlog(&mut changes, &backlog);
        self.apply(&changes)?;
        self.reload();
        Ok(Outcome::Done)
    }

    pub(crate) fn review_backlog(&self) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.require_no_escalation("backlog")?;
        self.move_layer(Layer::Backlog, Trigger::FinishRefinement, Guards::default())?;
        self.reload();
        Ok(Outcome::Done)
    }
}

fn planning_params(project: &Project, scope: &str, id: &str) -> Params {
    Params {
        values: vec![
            ("layer", scope.into()),
            ("layer_code", interview::code(scope).into()),
            ("story_id", id.into()),
            ("project_name", project.name.clone()),
            (
                "max_task_lines",
                project
                    .config_u32("planning", "max_task_lines", 300)
                    .to_string(),
            ),
        ],
    }
}

impl Engine {
    pub(crate) fn reorder_story(
        &self,
        id: &str,
        before: Option<&str>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        if !matches!(
            self.project().layer_state(Layer::Backlog),
            LayerState::Drafting | LayerState::Review
        ) {
            return Err(refused(
                "reorder stories during backlog refinement or review",
            ));
        }
        let backlog = crate::planning::reordered(&self.project(), id, before)?;
        let mut changes = Changes::default();
        crate::planning::artifacts::save_backlog(&mut changes, &backlog);
        self.apply(&changes)?;
        self.reload();
        Ok(Outcome::Done)
    }
}

impl Engine {
    pub fn story(&self, id: &str) -> Result<crate::planning::StoryView, CoreError> {
        crate::planning::story_view(&self.project(), id)
            .ok_or_else(|| refused("story is missing or invalid"))
    }
}

#[cfg(test)]
mod removal_tests {
    use super::*;
    #[test]
    fn removals_cannot_cross_a_linked_parent() {
        use std::{fs, os::unix::fs::symlink};
        let root = tempfile::tempdir().expect("project");
        let outside = tempfile::tempdir().expect("outside");
        fs::write(root.path().join("qboot.toml"), "[intake]\nname='remove'\n").expect("config");
        let engine = Engine::open(root.path(), false).expect("open");
        fs::write(root.path().join("ordinary.md"), "ordinary").expect("ordinary");
        engine
            .apply(&Changes {
                remove: vec!["ordinary.md".into(), "missing.md".into()],
                ..Default::default()
            })
            .expect("ordinary removal");
        assert!(!root.path().join("ordinary.md").exists());
        let sentinel = outside.path().join("keep.md");
        fs::write(&sentinel, "retain outside").expect("outside");
        symlink(outside.path(), root.path().join("redirect")).expect("parent link");
        assert!(
            engine
                .apply(&Changes {
                    remove: vec!["redirect/keep.md".into()],
                    ..Default::default()
                })
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(sentinel).expect("retained"),
            "retain outside"
        );
    }
}
