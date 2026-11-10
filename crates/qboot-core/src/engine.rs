//! The engine façade (spec/01 §3.1): one per open project window. It owns the
//! loaded project, watches its files, keeps G11 current and streams events.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

mod documents;
pub mod source_views;
mod watch;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use watch::Watchers;

use crate::error::CoreError;
use crate::fsio::{ProjectLock, WriteTags};
use crate::gates::{self, GateReport};
use crate::project::{FileView, IGNORED_DIRS, Project, REPORTS, STATE};
use crate::runner::process::Stream;
use crate::snapshot::{ActivityEntry, ActivityKind, Layer, LayerState, ProjectSnapshot};
use crate::workflow::{Guards, Trigger, transition};

/// Events are batched for this long after the first change (spec/12 M3: a
/// change shows in the app within 1 s).
const DEBOUNCE: Duration = Duration::from_millis(120);
/// External edits kept for the activity list.
const SESSION_ACTIVITY: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ChangeOrigin {
    External,
    Qboot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum NoticeLevel {
    Info,
    Good,
    Warning,
    Critical,
}

/// Progress and changes (spec/01 §3.1; model, review and command events
/// arrive with the milestones that produce them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Event {
    /// Document reconciliation/extraction completed; refetch guarded source views.
    DocumentsChanged,
    /// A line of output from a check command (G12), as it arrives.
    CommandOutput {
        stream: Stream,
        line: String,
    },
    FileChanged {
        path: String,
        origin: ChangeOrigin,
    },
    StateChanged {
        layer: Layer,
        from: LayerState,
        to: LayerState,
    },
    GateResult {
        report: GateReport,
    },
    Notice {
        level: NoticeLevel,
        text: String,
    },
    /// A model call's progress (streamed tokens, retries).
    Model {
        activity: crate::conduct::ModelActivity,
    },
    /// A review loop moved to a new state (spec/15 §3).
    Review {
        progress: crate::review::Progress,
    },
}

/// Commands available so far (spec/03 §5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Command {
    /// Run every gate that applies now and write a report.
    Check,
    /// Acknowledge an upstream change (stale → review).
    Recheck {
        layer: Layer,
    },
    /// Re-read every file (View › Reload Files).
    Reload,
    StartLayer {
        layer: Layer,
    },
    RunRound {
        scope: String,
    },
    /// Write one answer into its round file (spec/04 §3 grammar).
    SetAnswer {
        scope: String,
        qid: String,
        answer: String,
    },
    IngestAnswers {
        scope: String,
    },
    /// Close the interview; a reason forces it past G3 (recorded override).
    CloseInterview {
        layer: Layer,
        reason: Option<String>,
    },
    Split,
    Refine {
        story: String,
        step: crate::planning::RefineStep,
    },
    CloseStoryInterview {
        story: String,
        reason: Option<String>,
    },
    ReviewBacklog,
    PlanSprint0,
    ProposeSprint0,
    ProposeFeatureDesign {
        story: String,
    },
    ProposeFeatureTasks {
        story: String,
        design_run_id: String,
        design_hash: String,
    },
    ProposeFeatureAssurance {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
    },
    ProposeFeatureAssuranceClassifications {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
    },
    /// Inspect source-bound inputs only: no recovery, model, IDs or file writes.
    PrepareFeatureAssuranceSurface {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
        classifications_run_id: String,
        classifications_hash: String,
        task_key: String,
        path: String,
        token_budget: u32,
    },
    /// Inspect the complete source-bound population; no model, recovery or writes.
    PrepareFeatureApplicabilityPopulation {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
        classifications_run_id: String,
        classifications_hash: String,
        unit_limit: u32,
    },
    /// Inspect source-bound inputs only: no recovery, model, IDs or file writes.
    PrepareFeatureGuardInputs {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
        classifications_run_id: String,
        classifications_hash: String,
        task_key: String,
        path: String,
        guard_id: String,
        token_budget: u32,
    },
    ProposeFeatureSkillApplicability {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
        classifications_run_id: String,
        classifications_hash: String,
        task_key: String,
        path: String,
        skill_id: String,
    },
    ProposeFeatureGuardApplicability {
        story: String,
        design_run_id: String,
        design_hash: String,
        tasks_run_id: String,
        tasks_hash: String,
        classifications_run_id: String,
        classifications_hash: String,
        task_key: String,
        path: String,
        guard_id: String,
    },
    ApproveSprint0 {
        run_id: String,
        hash: String,
    },
    RunCodeTask {
        task_id: String,
    },
    ReorderStory {
        story: String,
        before: Option<String>,
    },
    AnswerCategory {
        scope: String,
        category: String,
        text: String,
    },
    ResolveEscalation {
        run_id: String,
        action: crate::conduct::EscalationAction,
    },
    /// Stop the running model call.
    Cancel,
    /// Draw the layer's diagrams (spec/03 §5 `Playback`).
    Playback {
        layer: Layer,
    },
    /// Draw them again with the corrections and the previous version.
    Redraw {
        layer: Layer,
    },
    /// A correction on one diagram element.
    MarkDiagram {
        layer: Layer,
        diagram: String,
        element: String,
        note: String,
    },
    /// Back to interviewing (new open questions, or the user's choice).
    Reopen {
        layer: Layer,
    },
    /// Write the layer's documents (spec/03 §5 `Draft`): playback → drafting,
    /// or again while drafting.
    Draft {
        layer: Layer,
    },
    /// Draft again (spec/03 §5 `Redraft`): with a note or one review finding
    /// (by its index in the review panel) the current documents are repaired;
    /// with neither, the spec writer starts over.
    Redraft {
        layer: Layer,
        note: Option<String>,
        finding: Option<u32>,
    },
    /// Turn a review finding into an open question (spec/09 §5.8 `Q`). The
    /// finding is in `artifact`'s review panel (the main document if none).
    AskFinding {
        layer: Layer,
        finding: u32,
        artifact: Option<String>,
        expected_run_id: String,
        expected_finding: Box<crate::review::FindingRecord>,
    },
    /// Run the approval gates without approving (the approval dialog).
    ApprovalGates {
        layer: Layer,
    },
    /// Run the approval gates; freeze the layer if they pass (spec/03 §5).
    Approve {
        layer: Layer,
    },
    /// Settings › Prompts › Reset to default: one role, or every role.
    ResetPrompts {
        role: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Outcome {
    FeatureSkillApplicabilityProposed {
        story: String,
        run_id: String,
        path: String,
        hash: String,
        reviewed: bool,
    },
    FeatureGuardApplicabilityProposed {
        story: String,
        run_id: String,
        path: String,
        hash: String,
        reviewed: bool,
    },
    FeatureAssuranceSurfacePrepared {
        story: String,
        task_key: String,
        path: String,
        body_json: String,
        packet_hash: String,
        packet_tokens: u32,
        packet_budget: u32,
    },
    FeatureApplicabilityPopulationPrepared {
        story: String,
        body_json: String,
        population_hash: String,
        unit_count: u32,
        unit_limit: u32,
    },
    FeatureGuardInputsPrepared {
        story: String,
        task_key: String,
        path: String,
        guard_id: String,
        body_json: String,
        packet_hash: String,
        packet_tokens: u32,
        packet_budget: u32,
    },
    FeatureAssuranceProposed {
        story: String,
        run_id: String,
        path: String,
        hash: String,
        reviewed: bool,
    },
    FeatureAssuranceClassificationsProposed {
        story: String,
        run_id: String,
        path: String,
        hash: String,
        reviewed: bool,
    },
    FeatureTasksProposed {
        story: String,
        run_id: String,
        path: String,
        hash: String,
        reviewed: bool,
    },
    FeatureDesignProposed {
        story: String,
        run_id: String,
        path: String,
        hash: String,
        reviewed: bool,
    },
    PlanProposed {
        run_id: String,
        hash: String,
    },
    Checked {
        reports: Vec<GateReport>,
        /// The report file, relative to the project.
        report_path: Option<String>,
    },
    /// A round was written with these new questions.
    Round {
        round: u32,
        questions: Vec<String>,
    },
    /// Answers were analysed (spec/09 §5.6 round summary).
    Analysed {
        summary: crate::interview::RoundSummary,
    },
    /// The review loop stopped and needs the user (spec/15 §3.4).
    Escalated {
        run_id: String,
        artifact: String,
    },
    /// Diagrams were drawn; new open questions came with them.
    Drawn {
        diagrams: Vec<String>,
        questions: Vec<String>,
    },
    /// Layer documents were written (spec/03 §5 `Draft`), with any new open questions.
    Drafted {
        documents: Vec<String>,
        questions: Vec<String>,
    },
    /// The approval gate set for a layer (spec/09 §5.9); `approved` when it
    /// passed and the layer was frozen.
    ApprovalCheck {
        layer: Layer,
        reports: Vec<GateReport>,
        /// The files approval freezes, and their hash.
        files: Vec<String>,
        hash: String,
        approved: bool,
        report_path: Option<String>,
    },
    /// Open this file in the user's editor ("Fix it myself").
    Opened {
        path: String,
    },
    Done,
}

/// Interval between fallback metadata observations; a census may itself overrun.
pub const POLL_INTERVAL: Duration = Duration::from_millis(250);

pub(crate) struct PendingFix {
    pub(crate) handle: Option<tokio::runtime::Handle>,
    pub(crate) hash: String,
    pub(crate) registration: String,
    pub(crate) checking: bool,
    pub(crate) dirty: bool,
}
impl PendingFix {
    pub(crate) fn new(handle: Option<tokio::runtime::Handle>, hash: String) -> Self {
        Self {
            handle,
            hash,
            registration: qboot_model::CallId::new().0,
            checking: false,
            dirty: false,
        }
    }
}

pub(crate) struct Inner {
    root: PathBuf,
    read_only: bool,
    _lock: Option<ProjectLock>,
    pub(crate) project: RwLock<Project>,
    version: AtomicU64,
    events: broadcast::Sender<Event>,
    pub(crate) tags: WriteTags,
    session: Mutex<Vec<ActivityEntry>>,
    watcher: Mutex<Option<Watchers>>,
    pub(crate) knowledge_epoch: Arc<crate::knowledge::store::WatchEpoch>,
    documents: Mutex<Option<documents::Observation>>,
    document_job: tokio::sync::Semaphore,
    pub(crate) watch_health: Arc<Mutex<watch::Health>>,
    /// The last snapshot and the version it was built for.
    cache: Mutex<Option<ProjectSnapshot>>,
    pub(crate) model: RwLock<Option<Arc<qboot_model::Client>>>,
    /// The running model task, for `Cancel`.
    pub(crate) task: Mutex<Option<tokio_util::sync::CancellationToken>>,
    /// Escalations the user is fixing by hand, and where to resume them.
    pub(crate) fixing: Mutex<BTreeMap<String, PendingFix>>,
    pub(crate) publication: Mutex<()>,
    commands: tokio::sync::Mutex<()>,
    #[cfg(test)]
    pub(crate) publication_fault: Mutex<Option<(String, usize)>>,
}

#[derive(Clone)]
pub struct Engine {
    pub(crate) inner: Arc<Inner>,
}

/// RFC 3339 UTC now, seconds precision.
static FIXED_NOW: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Freeze the clock (`None` releases it). For generating fixtures whose
/// contents must not depend on when they ran; the app never calls it.
pub fn fix_clock(at: Option<&str>) {
    *FIXED_NOW.lock().unwrap_or_else(|e| e.into_inner()) = at.map(str::to_string);
}

pub fn now_rfc3339() -> String {
    if let Some(at) = FIXED_NOW.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return at;
    }
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

impl Engine {
    /// Open a project. Takes `.qboot/lock`; when another process holds it the
    /// engine is read-only. `force_read_only` opens without locking (demo).
    pub fn open(root: &Path, force_read_only: bool) -> Result<Engine, CoreError> {
        let root = root.canonicalize().map_err(|e| CoreError::io(root, &e))?;
        #[cfg(unix)]
        if !force_read_only {
            crate::restoration::ensure_clear(&root)?;
        }
        let project = Project::load(&root)?;
        let lock = if force_read_only {
            None
        } else {
            ProjectLock::acquire(&root)?
        };
        let read_only = lock.is_none();
        let (events, _) = broadcast::channel(256);
        let engine = Engine {
            inner: Arc::new(Inner {
                root,
                read_only,
                _lock: lock,
                project: RwLock::new(project),
                version: AtomicU64::new(1),
                events,
                tags: WriteTags::default(),
                session: Mutex::new(Vec::new()),
                watcher: Mutex::new(None),
                knowledge_epoch: Arc::new(crate::knowledge::store::WatchEpoch::default()),
                documents: Mutex::new(None),
                document_job: tokio::sync::Semaphore::new(1),
                watch_health: Arc::default(),
                cache: Mutex::new(None),
                model: RwLock::new(None),
                task: Mutex::new(None),
                fixing: Mutex::new(BTreeMap::new()),
                publication: Mutex::new(()),
                commands: tokio::sync::Mutex::new(()),
                #[cfg(test)]
                publication_fault: Mutex::new(None),
            }),
        };
        // G11 runs on start (spec/06).
        #[cfg(unix)]
        engine.recover_publication()?;
        engine.apply_g11();
        Ok(engine)
    }

    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    pub fn read_only(&self) -> bool {
        self.inner.read_only
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.inner.events.subscribe()
    }

    pub(crate) fn project(&self) -> std::sync::RwLockReadGuard<'_, Project> {
        self.inner.project.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Cheap after the first call per version: snapshots are cached.
    pub fn snapshot(&self) -> ProjectSnapshot {
        let version = self.inner.version.load(Ordering::SeqCst);
        let mut cache = self.inner.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = cache.as_ref().filter(|s| s.version == version) {
            return s.clone();
        }
        let session = self
            .inner
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut snap = self.project().snapshot(version, &session);
        let fixing = self.inner.fixing.lock().unwrap_or_else(|e| e.into_inner());
        for e in &mut snap.escalations {
            e.fixing = fixing.contains_key(&e.run_id);
        }
        *cache = Some(snap.clone());
        snap
    }

    pub fn view(&self, path: &str) -> Result<FileView, CoreError> {
        self.project().view(path)
    }

    pub(crate) fn emit(&self, e: Event) {
        // No receivers is fine (nothing is listening yet).
        let _ = self.inner.events.send(e);
    }

    pub(crate) fn bump(&self) {
        self.inner.version.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn write(&self, rel: &str, bytes: &[u8]) -> Result<(), CoreError> {
        #[cfg(unix)]
        crate::restoration::ensure_clear(self.root())?;
        if self.inner.read_only {
            return Err(CoreError::ReadOnly);
        }
        let tracked =
            rel.starts_with("docs/") || rel.starts_with("backlog/") || rel.starts_with("sprints/");
        let current = self.project().clone();
        let modern = current.catalogue.is_some();
        let known = current.registered_artifact(rel);
        if modern
            && tracked
            && !current.state.project.artifact_writes.contains_key(rel)
            && current.state.project.artifact_writes.len() >= 8192
        {
            return Err(CoreError::Refused(
                "framework write registry exceeds its budget".into(),
            ));
        }
        #[cfg(unix)]
        if modern && tracked && !known {
            if crate::fsio::confined::ordinary_exists(&self.inner.root, rel)? {
                return Err(CoreError::Refused(format!(
                    "{rel} is an unregistered source. Adopt it explicitly before changing it."
                )));
            }
            self.inner.tags.record(&self.inner.root.join(rel), bytes);
            crate::fsio::confined::write_new(&self.inner.root, rel, bytes, 0o666, None)?;
        } else {
            crate::fsio::confined::write(&self.inner.root, rel, bytes, Some(&self.inner.tags))?;
        }
        #[cfg(not(unix))]
        crate::fsio::write_atomic(
            &crate::project::safe_join(&self.inner.root, rel)?,
            bytes,
            Some(&self.inner.tags),
        )?;
        self.inner
            .project
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .hashes
            .insert(rel.to_string(), crate::hash::sha256_hex(bytes));
        if modern && tracked {
            let mut state = self.project().state.clone();
            state.project.artifact_removals.remove(rel);
            state
                .project
                .artifact_writes
                .insert(rel.into(), crate::hash::sha256_hex(bytes));
            self.write(STATE, state.write().as_bytes())?;
            self.inner
                .project
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .state = state;
        }
        // Reported now; the watcher then sees unchanged content and skips it.
        self.emit(Event::FileChanged {
            path: rel.to_string(),
            origin: ChangeOrigin::Qboot,
        });
        Ok(())
    }

    pub(crate) fn reload(&self) {
        if let Err(error) = self.reload_checked() {
            self.emit(Event::Notice {
                level: NoticeLevel::Critical,
                text: error.to_string(),
            });
        }
    }
    fn reload_checked(&self) -> Result<(), CoreError> {
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let project = Project::load(&self.inner.root)?;
        if self.project().catalogue.is_some() && project.catalogue.is_none() {
            return Err(CoreError::Refused(
                "active artefact catalogue authority disappeared".into(),
            ));
        }
        *self
            .inner
            .project
            .write()
            .unwrap_or_else(|e| e.into_inner()) = project;
        self.apply_g11();
        self.bump();
        Ok(())
    }

    /// Run G11 and apply its moves: written to `state.toml` when writable,
    /// otherwise kept in memory so a read-only window still shows them.
    fn apply_g11(&self) -> GateReport {
        let (report, moves) = gates::g11(&self.project());
        if moves.is_empty() {
            return report;
        }
        // Disk first, then memory: what the app shows is always saved.
        let mut state = self.project().state.clone();
        for m in &moves {
            state.get_mut(m.layer).state = m.to;
        }
        state.refresh_phase();
        if !self.inner.read_only
            && let Err(e) = self.write(STATE, state.write().as_bytes())
        {
            self.emit(Event::Notice {
                level: NoticeLevel::Critical,
                text: format!("could not save the layer states: {e}"),
            });
        }
        self.inner
            .project
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .state = state;
        for m in moves {
            self.emit(Event::StateChanged {
                layer: m.layer,
                from: m.from,
                to: m.to,
            });
        }
        report
    }

    pub async fn run(&self, cmd: Command) -> Result<Outcome, CoreError> {
        // Keep stage-sized state on the heap. Callers often compose several
        // commands; their futures must not each embed the largest workflow.
        Box::pin(self.run_command(cmd)).await
    }

    async fn run_command(&self, cmd: Command) -> Result<Outcome, CoreError> {
        // Cancel must stay available while a serialized command awaits a model.
        let _command = if matches!(&cmd, Command::Cancel) {
            None
        } else {
            Some(self.inner.commands.lock().await)
        };
        #[cfg(unix)]
        if !matches!(
            &cmd,
            Command::Cancel
                | Command::PrepareFeatureAssuranceSurface { .. }
                | Command::PrepareFeatureGuardInputs { .. }
                | Command::PrepareFeatureApplicabilityPopulation { .. }
        ) {
            self.recover_publication()?;
        }
        if !matches!(
            &cmd,
            Command::Cancel
                | Command::Reload
                | Command::PrepareFeatureAssuranceSurface { .. }
                | Command::PrepareFeatureGuardInputs { .. }
                | Command::PrepareFeatureApplicabilityPopulation { .. }
        ) && self.project().catalogue.is_some()
        {
            self.reload_checked()?;
        }
        match cmd {
            command @ Command::ProposeFeatureSkillApplicability { .. } => {
                self.propose_feature_skill_applicability(&command).await
            }
            command @ Command::ProposeFeatureGuardApplicability { .. } => {
                self.propose_feature_guard_applicability(&command).await
            }
            command @ Command::PrepareFeatureApplicabilityPopulation { .. } => {
                self.prepare_feature_applicability_population(&command)
            }
            command @ Command::PrepareFeatureGuardInputs { .. } => {
                self.prepare_feature_guard_inputs(&command)
            }
            command @ Command::PrepareFeatureAssuranceSurface { .. } => {
                self.prepare_feature_assurance_surface(&command)
            }
            Command::Reload => {
                self.reload();
                Ok(Outcome::Done)
            }
            Command::Check => {
                self.reload();
                let (g11, _) = gates::g11(&self.project());
                self.emit(Event::GateResult {
                    report: g11.clone(),
                });
                let mut reports = vec![g11];
                // G12 applies once init has written scripts/check.sh (spec/06).
                if self.root().join(gates::CHECK_SCRIPT).is_file() {
                    let engine = self.clone();
                    let timeout = Duration::from_secs(self.project().checks_timeout_s());
                    let g12 = tokio::task::spawn_blocking(move || {
                        let cancel = tokio_util::sync::CancellationToken::new();
                        gates::g12(engine.root(), timeout, &cancel, &mut |stream, line| {
                            engine.emit(Event::CommandOutput {
                                stream,
                                line: line.to_string(),
                            });
                        })
                        .0
                    })
                    .await
                    .map_err(|e| CoreError::Refused(format!("the check runner stopped: {e}")))?;
                    self.emit(Event::GateResult {
                        report: g12.clone(),
                    });
                    reports.push(g12);
                }
                let report_path = if self.inner.read_only {
                    None
                } else {
                    let at = now_rfc3339();
                    let stamp: String = at.chars().filter(char::is_ascii_digit).collect();
                    let rel = format!("{REPORTS}/{}-{}-check.md", &stamp[..8], &stamp[8..14]);
                    self.write(
                        &rel,
                        gates::report_markdown("check", &at, &reports).as_bytes(),
                    )?;
                    self.reload();
                    Some(rel)
                };
                Ok(Outcome::Checked {
                    reports,
                    report_path,
                })
            }
            Command::StartLayer { layer } => self.start_layer(layer),
            Command::RunRound { scope } => self.run_round(&scope).await,
            Command::SetAnswer { scope, qid, answer } => self.set_answer(&scope, &qid, &answer),
            Command::IngestAnswers { scope } => self.ingest(&scope).await,
            Command::CloseInterview { layer, reason } => self.close_interview(layer, reason).await,
            Command::Split => self.split_backlog().await,
            Command::Refine { story, step } => self.refine_story(&story, step).await,
            Command::CloseStoryInterview { story, reason } => {
                self.close_story_interview(&story, reason)
            }
            Command::ReviewBacklog => self.review_backlog(),
            Command::PlanSprint0 => self.plan_sprint0().await,
            Command::ProposeSprint0 => self.propose_sprint0().await,
            Command::ProposeFeatureDesign { story } => self.propose_feature_design(&story).await,
            Command::ProposeFeatureTasks {
                story,
                design_run_id,
                design_hash,
            } => {
                self.propose_feature_tasks(&story, &design_run_id, &design_hash)
                    .await
            }
            Command::ApproveSprint0 { run_id, hash } => self.approve_sprint0(&run_id, &hash),
            Command::ProposeFeatureAssurance {
                story,
                design_run_id,
                design_hash,
                tasks_run_id,
                tasks_hash,
            } => {
                self.propose_feature_assurance(
                    &story,
                    &design_run_id,
                    &design_hash,
                    &tasks_run_id,
                    &tasks_hash,
                )
                .await
            }
            Command::ProposeFeatureAssuranceClassifications {
                story,
                design_run_id,
                design_hash,
                tasks_run_id,
                tasks_hash,
            } => {
                self.propose_feature_assurance_classifications(
                    &story,
                    &design_run_id,
                    &design_hash,
                    &tasks_run_id,
                    &tasks_hash,
                )
                .await
            }
            Command::RunCodeTask { task_id } => self.run_code_task(&task_id).await,
            Command::ReorderStory { story, before } => {
                self.reorder_story(&story, before.as_deref())
            }
            Command::AnswerCategory {
                scope,
                category,
                text,
            } => self.answer_category(&scope, &category, &text),
            Command::ResolveEscalation { run_id, action } => self.resolve(&run_id, action).await,
            Command::Cancel => {
                self.cancel_task();
                Ok(Outcome::Done)
            }
            Command::Playback { layer } => self.draw(layer, false).await,
            Command::Redraw { layer } => self.draw(layer, true).await,
            Command::MarkDiagram {
                layer,
                diagram,
                element,
                note,
            } => self.mark(layer, &diagram, &element, &note),
            Command::Reopen { layer } => self.reopen(layer),
            Command::Draft { layer } => self.draft(layer).await,
            Command::Redraft {
                layer,
                note,
                finding,
            } => self.redraft(layer, note, finding).await,
            Command::AskFinding {
                layer,
                finding,
                artifact,
                expected_run_id,
                expected_finding,
            } => {
                self.ask_finding(
                    layer,
                    finding,
                    artifact,
                    &expected_run_id,
                    &expected_finding,
                )
                .await
            }
            Command::ApprovalGates { layer } => self.approval(layer, false),
            Command::Approve { layer } => self.approval(layer, true),
            Command::ResetPrompts { role } => {
                self.writable()?;
                let done = crate::prompts::reset(self.root(), role.as_deref())?;
                self.bump();
                self.emit(Event::Notice {
                    level: NoticeLevel::Good,
                    text: match role {
                        Some(r) => format!("The {r} prompt is back to its default"),
                        None => format!("{} prompts are back to their defaults", done.len()),
                    },
                });
                Ok(Outcome::Done)
            }
            Command::Recheck { layer } => {
                if self.inner.read_only {
                    return Err(CoreError::ReadOnly);
                }
                let from = self.project().layer_state(layer);
                let to = transition(layer, from, Trigger::Recheck, Guards::default())
                    .map_err(|r| CoreError::Refused(r.reason))?;
                let mut state = self.project().state.clone();
                state.get_mut(layer).state = to;
                state.refresh_phase();
                self.write(STATE, state.write().as_bytes())?;
                self.inner
                    .project
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .state = state;
                self.emit(Event::StateChanged { layer, from, to });
                self.reload();
                Ok(Outcome::Done)
            }
        }
    }

    /// The editor watcher is another command entry point. Recheck after waiting:
    /// a queued change must not restart a review already completed by recovery.
    pub(crate) async fn resume_edited_artifact(
        &self,
        run_id: &str,
        registration: &str,
    ) -> Result<Outcome, CoreError> {
        let _command = self.inner.commands.lock().await;
        #[cfg(unix)]
        self.recover_publication()?;
        if !self
            .inner
            .fixing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run_id)
            .is_some_and(|fix| fix.registration == registration)
        {
            return Ok(Outcome::Done);
        }
        let ledger = crate::review::load_ledger(self.root(), run_id)?;
        if ledger.status != crate::review::ReviewStatus::NeedsHuman {
            self.inner
                .fixing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(run_id);
            return Ok(Outcome::Done);
        }
        let bytes = crate::fsio::require_project(
            self.root(),
            &crate::review::pending_path(run_id),
            32 * 1024 * 1024,
        )?;
        let hash = crate::hash::sha256_hex(&bytes);
        if self
            .inner
            .fixing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run_id)
            .is_some_and(|fix| fix.hash == hash)
        {
            return Ok(Outcome::Done);
        }
        self.resume(ledger, None, Some(bytes)).await
    }

    pub(crate) fn push_activity(&self, text: String) {
        let mut s = self.inner.session.lock().unwrap_or_else(|e| e.into_inner());
        s.insert(
            0,
            ActivityEntry {
                at: now_rfc3339(),
                kind: ActivityKind::RoundCompleted,
                text,
            },
        );
        s.truncate(SESSION_ACTIVITY);
    }
}

/// Paths the watcher ignores: hidden scratch, logs, temp files.
fn ignored(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    let name = rel.rsplit('/').next().unwrap_or("");
    (IGNORED_DIRS.contains(&first)
        && !rel.starts_with(".qboot/state.toml")
        && !(rel.starts_with(".qboot/code/") && rel.ends_with(".toml")))
        || name.starts_with('.') && name.ends_with(".tmp")
        || rel.starts_with(".qboot/log")
        || rel.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn project_writes_and_views_refuse_outside_links() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().expect("project");
        let outside = tempfile::tempdir().expect("outside");
        std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname = 'links'\n")
            .expect("config");
        std::fs::create_dir(dir.path().join("docs")).expect("docs");
        let target = outside.path().join("secret.md");
        std::fs::write(&target, "outside sentinel").expect("sentinel");
        let engine = Engine::open(dir.path(), false).expect("open");
        symlink(&target, dir.path().join("docs/linked.md")).expect("link");
        assert!(engine.write("docs/linked.md", b"overwrite").is_err());
        assert!(engine.project().view("docs/linked.md").is_err());
        symlink(outside.path(), dir.path().join("redirect")).expect("directory link");
        assert!(engine.write("redirect/new.md", b"escape").is_err());
        assert!(!outside.path().join("new.md").exists());
        assert!(engine.write("../escape.md", b"escape").is_err());
        assert_eq!(
            std::fs::read_to_string(&target).expect("sentinel"),
            "outside sentinel"
        );
        engine
            .write("docs/ordinary.md", b"safe")
            .expect("ordinary write");
        assert_eq!(
            engine
                .project()
                .view("docs/ordinary.md")
                .expect("view")
                .text,
            "safe"
        );
    }

    #[cfg(unix)]
    #[test]
    fn pending_notifications_reject_links_and_oversized_files_before_hashing() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().expect("project");
        let outside = tempfile::tempdir().expect("outside");
        std::fs::write(root.path().join("qboot.toml"), "[intake]\nname='watch'\n").expect("config");
        let engine = Engine::open(root.path(), false).expect("open");
        let rel = ".qboot/review/watched.artifact.json";
        let path = engine.root().join(rel);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("review dir");
        std::fs::write(&path, b"{\"inside\":true}").expect("inside");
        engine.on_changes(&BTreeSet::from([path.clone()]));
        assert_eq!(
            engine.project().hashes.get(rel),
            Some(&crate::hash::sha256_hex(b"{\"inside\":true}")),
            "positive control observes the ordinary file"
        );
        std::fs::remove_file(&path).expect("remove");
        let target = outside.path().join("secret.json");
        std::fs::write(&target, b"{\"outside\":true}").expect("secret");
        symlink(&target, &path).expect("link");
        engine.on_changes(&BTreeSet::from([path.clone()]));
        assert_ne!(
            engine.project().hashes.get(rel),
            Some(&crate::hash::sha256_hex(b"{\"outside\":true}")),
            "watching cannot import a hash from outside the project"
        );
        std::fs::remove_file(&path).expect("remove link");
        let file = std::fs::File::create(&path).expect("create");
        file.set_len(32 * 1024 * 1024 + 1).expect("sparse file");
        let before = engine.project().hashes.get(rel).cloned();
        engine.on_changes(&BTreeSet::from([path]));
        assert_eq!(
            engine.project().hashes.get(rel),
            before.as_ref(),
            "an over-budget pending artifact cannot enter the hash cache"
        );
    }

    #[test]
    fn ignores_scratch_and_logs() {
        assert!(ignored(".qboot/log/qboot.log"));
        assert!(ignored(".git/HEAD"));
        assert!(ignored("docs/.vision.md.tmp"));
        assert!(ignored("target/debug/x"));
        assert!(!ignored(".qboot/state.toml"));
        assert!(!ignored("docs/vision.md"));
    }
}
