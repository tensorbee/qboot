//! The engine façade (spec/01 §3.1): one per open project window. It owns the
//! loaded project, watches its files, keeps G11 current and streams events.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::error::CoreError;
use crate::fsio::{ProjectLock, WriteTags, write_atomic};
use crate::gates::{self, GateReport};
use crate::project::{ARTIFACT_DIRS, FileView, IGNORED_DIRS, Project, REPORTS, STATE};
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

struct Watchers {
    _native: RecommendedWatcher,
    poll: notify::PollWatcher,
    polled: BTreeSet<PathBuf>,
}

/// How often the artifact files are polled (the 1 s budget of spec/12 M3).
pub const POLL_INTERVAL: Duration = Duration::from_millis(250);

pub(crate) struct Inner {
    root: PathBuf,
    read_only: bool,
    _lock: Option<ProjectLock>,
    pub(crate) project: RwLock<Project>,
    version: AtomicU64,
    events: broadcast::Sender<Event>,
    tags: WriteTags,
    session: Mutex<Vec<ActivityEntry>>,
    watcher: Mutex<Option<Watchers>>,
    /// The last snapshot and the version it was built for.
    cache: Mutex<Option<ProjectSnapshot>>,
    pub(crate) model: RwLock<Option<Arc<qboot_model::Client>>>,
    /// The running model task, for `Cancel`.
    pub(crate) task: Mutex<Option<tokio_util::sync::CancellationToken>>,
    /// Escalations the user is fixing by hand, and where to resume them.
    pub(crate) fixing: Mutex<BTreeMap<String, Option<tokio::runtime::Handle>>>,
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
                cache: Mutex::new(None),
                model: RwLock::new(None),
                task: Mutex::new(None),
                fixing: Mutex::new(BTreeMap::new()),
            }),
        };
        // G11 runs on start (spec/06).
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
        if self.inner.read_only {
            return Err(CoreError::ReadOnly);
        }
        write_atomic(&self.inner.root.join(rel), bytes, Some(&self.inner.tags))?;
        self.inner
            .project
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .hashes
            .insert(rel.to_string(), crate::hash::sha256_hex(bytes));
        // Reported now; the watcher then sees unchanged content and skips it.
        self.emit(Event::FileChanged {
            path: rel.to_string(),
            origin: ChangeOrigin::Qboot,
        });
        Ok(())
    }

    pub(crate) fn reload(&self) {
        match Project::load(&self.inner.root) {
            Ok(p) => {
                *self
                    .inner
                    .project
                    .write()
                    .unwrap_or_else(|e| e.into_inner()) = p
            }
            Err(e) => self.emit(Event::Notice {
                level: NoticeLevel::Critical,
                text: e.to_string(),
            }),
        }
        self.apply_g11();
        self.bump();
        self.ensure_polled();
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
        match cmd {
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
            Command::CloseInterview { layer, reason } => self.close_interview(layer, reason),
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
            } => self.ask_finding(layer, finding, artifact),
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

    /// Start watching the project's files. Changes are debounced, tagged as
    /// external or qboot's own, reloaded and checked by G11.
    pub fn watch(&self) -> Result<(), CoreError> {
        let io = |e: notify::Error| CoreError::Io {
            path: self.inner.root.display().to_string(),
            message: e.to_string(),
        };
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let handler = |tx: mpsc::Sender<PathBuf>| {
            move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res
                    && !matches!(event.kind, notify::EventKind::Access(_))
                {
                    for p in event.paths {
                        let _ = tx.send(p);
                    }
                }
            }
        };
        // The OS watcher is the fast path, but its latency is not bounded
        // (FSEvents was measured at 30 ms–5 s under load). Polling the
        // artifact files every 250 ms bounds it; duplicates are dropped by
        // content hash in `on_changes`.
        let mut native = notify::recommended_watcher(handler(tx.clone())).map_err(io)?;
        native
            .watch(&self.inner.root, RecursiveMode::Recursive)
            .map_err(io)?;
        let poll = notify::PollWatcher::new(
            handler(tx),
            // Compare contents: the poller's mtimes have one-second resolution,
            // so two edits within a second would otherwise look like one.
            notify::Config::default()
                .with_poll_interval(POLL_INTERVAL)
                .with_compare_contents(true),
        )
        .map_err(io)?;
        *self.inner.watcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(Watchers {
            _native: native,
            poll,
            polled: BTreeSet::new(),
        });
        self.ensure_polled();
        let weak: Weak<Inner> = Arc::downgrade(&self.inner);
        std::thread::Builder::new()
            .name("qboot-watch".into())
            .spawn(move || watch_loop(&rx, &weak))
            .map_err(|e| CoreError::Io {
                path: "watcher thread".into(),
                message: e.to_string(),
            })?;
        Ok(())
    }

    /// Poll the project root (new folders), each artifact folder that exists
    /// and `state.toml`. Called again after reloads to pick up new folders.
    fn ensure_polled(&self) {
        let root = &self.inner.root;
        let mut guard = self.inner.watcher.lock().unwrap_or_else(|e| e.into_inner());
        let Some(w) = guard.as_mut() else { return };
        let mut targets = vec![
            (root.clone(), RecursiveMode::NonRecursive),
            (root.join(STATE), RecursiveMode::NonRecursive),
        ];
        for dir in ARTIFACT_DIRS {
            targets.push((root.join(dir), RecursiveMode::Recursive));
        }
        for (path, mode) in targets {
            if path.exists() && !w.polled.contains(&path) {
                match w.poll.watch(&path, mode) {
                    Ok(()) => {
                        w.polled.insert(path);
                    }
                    Err(e) => tracing::warn!("polling {}: {e}", path.display()),
                }
            }
        }
    }

    /// Process changed absolute paths (the watcher calls this; tests may too).
    pub fn on_changes(&self, paths: &BTreeSet<PathBuf>) {
        let root = &self.inner.root;
        tracing::debug!(?paths, root = %root.display(), "watcher batch");
        let mut changed = Vec::new();
        for abs in paths {
            let Ok(rel) = abs.strip_prefix(root) else {
                continue;
            };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            if rel_s.starts_with(crate::review::REVIEW_DIR) && rel_s.ends_with(".artifact.json") {
                // "Fix it myself": the user saved the escalated artifact.
                let current = std::fs::read(abs).ok().map(|b| crate::hash::sha256_hex(&b));
                if current.is_some() && self.project().hashes.get(&rel_s) != current.as_ref() {
                    if let Some(h) = current {
                        self.inner
                            .project
                            .write()
                            .unwrap_or_else(|e| e.into_inner())
                            .hashes
                            .insert(rel_s.clone(), h);
                    }
                    self.on_pending_changed(&rel_s);
                }
                continue;
            }
            if ignored(&rel_s) || abs.is_dir() {
                continue;
            }
            // Unchanged content (metadata events, replays of old events).
            let current = std::fs::read(abs).ok().map(|b| crate::hash::sha256_hex(&b));
            if self.project().hashes.get(&rel_s) == current.as_ref() {
                continue;
            }
            let origin = if self.inner.tags.is_ours(abs) {
                ChangeOrigin::Qboot
            } else {
                ChangeOrigin::External
            };
            changed.push((rel_s, origin));
        }
        if changed.is_empty() {
            return;
        }
        let at = now_rfc3339();
        for (path, origin) in &changed {
            if *origin == ChangeOrigin::External && path != STATE {
                let mut s = self.inner.session.lock().unwrap_or_else(|e| e.into_inner());
                s.insert(
                    0,
                    ActivityEntry {
                        at: at.clone(),
                        kind: ActivityKind::ExternalEdit,
                        text: format!("{path} edited outside qboot"),
                    },
                );
                s.truncate(SESSION_ACTIVITY);
            }
            self.emit(Event::FileChanged {
                path: path.clone(),
                origin: *origin,
            });
        }
        // Our own writes already updated memory; reload only for outside edits.
        if changed.iter().any(|(_, o)| *o == ChangeOrigin::External) {
            self.reload();
        }
    }
}

/// Paths the watcher ignores: hidden scratch, logs, temp files.
fn ignored(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    let name = rel.rsplit('/').next().unwrap_or("");
    (IGNORED_DIRS.contains(&first) && !rel.starts_with(".qboot/state.toml"))
        || name.starts_with('.') && name.ends_with(".tmp")
        || rel.starts_with(".qboot/log")
        || rel.is_empty()
}

fn watch_loop(rx: &mpsc::Receiver<PathBuf>, inner: &Weak<Inner>) {
    while let Ok(first) = rx.recv() {
        let mut batch = BTreeSet::from([first]);
        let deadline = Instant::now() + DEBOUNCE;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(p) => {
                    batch.insert(p);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        let Some(inner) = inner.upgrade() else { return };
        Engine { inner }.on_changes(&batch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
