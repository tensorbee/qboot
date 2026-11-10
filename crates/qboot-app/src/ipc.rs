//! Types and commands crossing the IPC boundary (spec/01 §3.2). Every type here
//! derives `ts_rs::TS`; `tests/bindings.rs` writes them to `app/src/ipc/bindings.gen.ts`.
//!
//! Handlers are thin: they call into prefs/windows helpers or the engine and
//! hold no domain logic.

use std::time::Instant;

use qboot_core::ProjectView;
use qboot_core::config::UiSettings;
use qboot_core::doctor::ModelStatus;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow, Window};
use ts_rs::TS;

use crate::model;
use crate::{prefs, projects, windows};

/// Which kind of window the front end is rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    Welcome,
    /// A project window (the demo project is one, opened read-only).
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Macos,
    Linux,
    Other,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Macos
        } else if cfg!(target_os = "linux") {
            Platform::Linux
        } else {
            Platform::Other
        }
    }
}

/// Pane widths the user set by dragging dividers (spec/09 §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PaneWidths {
    pub sidebar: u16,
    pub inspector: u16,
}

impl Default for PaneWidths {
    fn default() -> Self {
        PaneWidths {
            sidebar: 240,
            inspector: 320,
        }
    }
}

impl PaneWidths {
    pub const SIDEBAR: (u16, u16) = (200, 360);
    pub const INSPECTOR: (u16, u16) = (280, 440);

    pub fn clamped(self) -> PaneWidths {
        PaneWidths {
            sidebar: self.sidebar.clamp(Self::SIDEBAR.0, Self::SIDEBAR.1),
            inspector: self.inspector.clamp(Self::INSPECTOR.0, Self::INSPECTOR.1),
        }
    }
}

/// Everything a window needs to render its first frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Boot {
    pub window: WindowKind,
    pub project: Option<ProjectView>,
    /// Open in another qboot process (banner), or the demo.
    pub read_only: bool,
    /// The built-in demo project.
    pub demo: bool,
    pub version: String,
    pub platform: Platform,
    pub panes: PaneWidths,
    pub ui: UiSettings,
    pub model: ModelStatus,
}

/// Menu items whose action happens in the front end (spec/10 §2). Rust emits
/// these on the `menu` event to the focused window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum MenuAction {
    CommandPalette,
    ToggleSidebar,
    ToggleInspector,
    ToggleTheme,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    KeyboardShortcuts,
    Doctor,
    Calls,
    ExportDiagrams,
    Settings,
    OpenInEditor,
    RevealInFinder,
    ReloadFiles,
    CheckGates,
    Recheck,
    StartLayer,
    RunRound,
    AnalyseAnswers,
    CloseInterview,
    Playback,
    Redraw,
    Draft,
    Approve,
    CancelCall,
    /// Quit and close go through the front end so it can confirm unsent text.
    Quit,
    CloseWindow,
}

/// Error shape for every command (spec/01 §4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl IpcError {
    pub(crate) fn new(code: &str, err: impl std::fmt::Display) -> IpcError {
        IpcError {
            code: code.into(),
            message: err.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
}

/// Process start, for the cold-start measurement (spec/09 §11).
pub static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

#[tauri::command]
pub fn boot(app: AppHandle, window: Window) -> Boot {
    let kind = windows::kind(window.label());
    let found = projects::snapshot_for(&app, window.label());
    let (read_only, demo) = found.as_ref().map_or((false, false), |(_, r, d)| (*r, *d));
    Boot {
        window: kind,
        read_only,
        demo,
        project: found.map(|(s, _, _)| ProjectView::from(s)),
        version: env!("CARGO_PKG_VERSION").into(),
        platform: Platform::current(),
        panes: prefs::load().panes,
        ui: model::load_for(&app, window.label()).settings.ui,
        model: model::current_status(&app, window.label()),
    }
}

/// The front end painted its first frame: show the window (created hidden, so
/// there is no empty-window flash) and log the cold-start time.
#[tauri::command]
pub fn frontend_ready(window: WebviewWindow) {
    if !window.is_visible().unwrap_or(true) {
        if let Err(e) = window.show().and_then(|()| window.set_focus()) {
            tracing::warn!("showing {}: {e}", window.label());
        }
        if let Some(start) = STARTED.get() {
            tracing::info!(
                window = window.label(),
                "first frame {} ms after process start",
                start.elapsed().as_millis()
            );
        }
    }
}

#[tauri::command]
pub fn open_demo(app: AppHandle) -> Result<(), IpcError> {
    projects::open_demo(&app)
}

#[tauri::command]
pub fn set_pane_widths(panes: PaneWidths) -> Result<(), IpcError> {
    prefs::update(|p| p.panes = panes.clamped()).map_err(|e| IpcError::new("app.prefs", e))
}

#[tauri::command]
pub fn set_zoom(window: WebviewWindow, factor: f64) -> Result<(), IpcError> {
    window
        .set_zoom(factor.clamp(0.85, 1.4))
        .map_err(|e| IpcError::new("app.window", e))
}

#[tauri::command]
pub fn close_window(window: Window) -> Result<(), IpcError> {
    window.destroy().map_err(|e| IpcError::new("app.window", e))
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub fn open_log_folder(app: AppHandle) -> Result<(), IpcError> {
    crate::open_log_folder(&app).map_err(|e| IpcError::new("app.opener", e))
}

/// Front-end console errors, error-boundary reports and unhandled rejections.
#[tauri::command]
pub fn log_frontend(window: Window, level: LogLevel, message: String) {
    let label = window.label();
    match level {
        LogLevel::Error => tracing::error!(target: "webview", window = label, "{message}"),
        LogLevel::Warn => tracing::warn!(target: "webview", window = label, "{message}"),
        LogLevel::Info => tracing::info!(target: "webview", window = label, "{message}"),
    }
}

/// Emit a menu action to the focused window.
pub fn emit_menu(app: &AppHandle, action: MenuAction) {
    use tauri::Emitter;
    let target = app
        .webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false));
    if let Some(w) = target
        && let Err(e) = w.emit("menu", action)
    {
        tracing::warn!("menu event: {e}");
    }
}

/// Types exported to TypeScript, in dependency order.
pub fn typescript_declarations() -> Vec<String> {
    use qboot_core::*;
    use qboot_core::{blocks, config, doctor, engine, gates, project};
    let cfg = ts_rs::Config::default();
    vec![
        Layer::decl(&cfg),
        LayerState::decl(&cfg),
        Coverage::decl(&cfg),
        LayerSnapshot::decl(&cfg),
        OpenQuestion::decl(&cfg),
        ActivityKind::decl(&cfg),
        ActivityEntry::decl(&cfg),
        NextStep::decl(&cfg),
        ProjectSnapshot::decl(&cfg),
        ProjectView::decl(&cfg),
        qboot_core::restoration::Action::decl(&cfg),
        qboot_core::restoration::Preview::decl(&cfg),
        projects::RestorationSelection::decl(&cfg),
        WindowKind::decl(&cfg),
        Platform::decl(&cfg),
        PaneWidths::decl(&cfg),
        Boot::decl(&cfg),
        MenuAction::decl(&cfg),
        IpcError::decl(&cfg),
        LogLevel::decl(&cfg),
        config::Section::decl(&cfg),
        config::ChoiceOption::decl(&cfg),
        config::Kind::decl(&cfg),
        config::SettingValue::decl(&cfg),
        config::Source::decl(&cfg),
        config::Severity::decl(&cfg),
        config::Diagnostic::decl(&cfg),
        config::ReducedMotion::decl(&cfg),
        config::UiSettings::decl(&cfg),
        config::SettingField::decl(&cfg),
        config::SettingsView::decl(&cfg),
        qboot_model::probe::CheckId::decl(&cfg),
        qboot_model::probe::CheckStatus::decl(&cfg),
        doctor::SettingChange::decl(&cfg),
        doctor::DoctorCheck::decl(&cfg),
        doctor::DoctorReport::decl(&cfg),
        doctor::Health::decl(&cfg),
        doctor::ModelStatus::decl(&cfg),
        qboot_core::error::ParseError::decl(&cfg),
        qboot_core::state::Override::decl(&cfg),
        project::FileKind::decl(&cfg),
        project::FileBadge::decl(&cfg),
        project::FileEntry::decl(&cfg),
        project::ImpactItem::decl(&cfg),
        project::ProjectPeek::decl(&cfg),
        blocks::Inline::decl(&cfg),
        blocks::DocBlock::decl(&cfg),
        project::FileView::decl(&cfg),
        qboot_core::knowledge::scan::SourceFormat::decl(&cfg),
        qboot_core::knowledge::store::PresenceStatus::decl(&cfg),
        engine::source_views::SourceViewState::decl(&cfg),
        engine::source_views::SourceCursor::decl(&cfg),
        engine::source_views::SourceSelection::decl(&cfg),
        engine::source_views::SourceRow::decl(&cfg),
        engine::source_views::SourceVersion::decl(&cfg),
        engine::source_views::SourcePreviewUnit::decl(&cfg),
        engine::source_views::SourcePreview::decl(&cfg),
        engine::source_views::DocumentSources::decl(&cfg),
        engine::source_views::DocumentSource::decl(&cfg),
        projects::SourceServiceView::decl(&cfg),
        gates::GateSeverity::decl(&cfg),
        gates::Location::decl(&cfg),
        gates::GateItem::decl(&cfg),
        gates::GateReport::decl(&cfg),
        engine::ChangeOrigin::decl(&cfg),
        engine::NoticeLevel::decl(&cfg),
        engine::Event::decl(&cfg),
        engine::Command::decl(&cfg),
        qboot_core::context::SlotUsage::decl(&cfg),
        qboot_core::interview::AnswerKind::decl(&cfg),
        qboot_core::interview::QuestionCard::decl(&cfg),
        qboot_core::interview::CategoryView::decl(&cfg),
        qboot_core::interview::InterviewView::decl(&cfg),
        qboot_core::interview::SummaryItem::decl(&cfg),
        qboot_core::interview::SupersededItem::decl(&cfg),
        qboot_core::interview::CoverageChange::decl(&cfg),
        qboot_core::interview::RoundSummary::decl(&cfg),
        qboot_core::review::ReviewState::decl(&cfg),
        qboot_core::review::StopReason::decl(&cfg),
        qboot_core::review::ReviewStatus::decl(&cfg),
        qboot_core::review::question_assessment::AssessmentRecord::decl(&cfg),
        qboot_core::review::question_assessment::SplitReview::decl(&cfg),
        qboot_core::review::FeatureCritic::decl(&cfg),
        qboot_core::review::CriticRefinement::decl(&cfg),
        qboot_core::review::CriticFieldCorrection::decl(&cfg),
        qboot_core::review::applicability_meaning::EvidenceSupportRecord::decl(&cfg),
        qboot_core::review::applicability_meaning::Record::decl(&cfg),
        qboot_core::review::AttemptRecord::decl(&cfg),
        qboot_core::review::Escalation::decl(&cfg),
        qboot_core::review::Progress::decl(&cfg),
        qboot_core::snapshot::ReviewBadge::decl(&cfg),
        qboot_core::conduct::ModelActivity::decl(&cfg),
        qboot_core::conduct::EscalationAction::decl(&cfg),
        qboot_core::prompts::PromptStatus::decl(&cfg),
        qboot_diagram::geom::GridPoint::decl(&cfg),
        qboot_diagram::geom::GridRect::decl(&cfg),
        qboot_diagram::geom::Shape::decl(&cfg),
        qboot_diagram::geom::Head::decl(&cfg),
        qboot_diagram::geom::Tag::decl(&cfg),
        qboot_diagram::geom::Label::decl(&cfg),
        qboot_diagram::geom::WidgetKind::decl(&cfg),
        qboot_diagram::geom::StyleClass::decl(&cfg),
        qboot_diagram::geom::Item::decl(&cfg),
        qboot_diagram::geom::Form::decl(&cfg),
        qboot_diagram::geom::LegendLine::decl(&cfg),
        qboot_diagram::geom::Layout::decl(&cfg),
        qboot_diagram::diff::Change::decl(&cfg),
        qboot_diagram::diff::ElementChange::decl(&cfg),
        qboot_core::playback::NotDrawn::decl(&cfg),
        qboot_core::playback::DiagramInfo::decl(&cfg),
        qboot_core::playback::PlaybackView::decl(&cfg),
        qboot_core::playback::NoteView::decl(&cfg),
        qboot_core::playback::ElementInfo::decl(&cfg),
        qboot_core::playback::DiagramView::decl(&cfg),
        qboot_core::planning::StoryStatus::decl(&cfg),
        qboot_core::planning::StorySummary::decl(&cfg),
        qboot_core::planning::BacklogView::decl(&cfg),
        qboot_core::planning::RefineStep::decl(&cfg),
        qboot_core::planning::Acceptance::decl(&cfg),
        qboot_core::planning::PlannedTest::decl(&cfg),
        qboot_core::planning::TaskView::decl(&cfg),
        qboot_core::planning::WireframeView::decl(&cfg),
        qboot_core::planning::StoryView::decl(&cfg),
        qboot_core::execution::DesignInputs::decl(&cfg),
        qboot_core::execution::TaskInputs::decl(&cfg),
        qboot_core::code_loop::TaskState::decl(&cfg),
        qboot_core::sprint0::Sprint0Task::decl(&cfg),
        qboot_core::sprint0::Sprint0View::decl(&cfg),
        qboot_core::calls::CallSummary::decl(&cfg),
        qboot_core::calls::CallList::decl(&cfg),
        qboot_core::calls::CallAttempt::decl(&cfg),
        qboot_core::calls::CallDetail::decl(&cfg),
        qboot_core::export::DiagramExport::decl(&cfg),
        crate::notifications::NotificationScreen::decl(&cfg),
        qboot_core::review::Severity::decl(&cfg),
        qboot_core::evidence::Verdict::decl(&cfg),
        qboot_core::operator_question::OperatorQuestion::decl(&cfg),
        qboot_core::review::FindingRecord::decl(&cfg),
        qboot_core::review::LensResult::decl(&cfg),
        qboot_core::review::ReviewPanel::decl(&cfg),
        qboot_core::drafting::MarkKind::decl(&cfg),
        qboot_core::drafting::GutterMark::decl(&cfg),
        qboot_core::drafting::DocumentView::decl(&cfg),
        qboot_core::drafting::DocInfo::decl(&cfg),
        qboot_core::drafting::DraftingView::decl(&cfg),
        engine::Outcome::decl(&cfg),
        qboot_core::ids::Ids::decl(&cfg),
        qboot_core::sprint0::proposal::ProposalView::decl(&cfg),
        qboot_core::sprint0::proposal::PreviewFile::decl(&cfg),
        projects::ContextTarget::decl(&cfg),
        qboot_core::runner::process::Stream::decl(&cfg),
        qboot_core::intake::IntakeOption::decl(&cfg),
        qboot_core::intake::IntakeInput::decl(&cfg),
        qboot_core::intake::IntakeQuestion::decl(&cfg),
        qboot_core::intake::Checks::decl(&cfg),
        qboot_core::intake::IntakeAnswers::decl(&cfg),
        qboot_core::intake::IntakeDefaults::decl(&cfg),
        qboot_core::intake::IntakeError::decl(&cfg),
        qboot_core::intake::Intake::decl(&cfg),
        crate::init::IntakeCheck::decl(&cfg),
        qboot_core::init::GitOutcome::decl(&cfg),
        qboot_core::init::InitReport::decl(&cfg),
        crate::init::InitStart::decl(&cfg),
        crate::init::InitOutput::decl(&cfg),
    ]
}
