//! A project loaded from its files (spec/04): every parse problem is collected
//! with file:line instead of failing the whole project, and the snapshot the
//! app renders is derived from what was read.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(not(unix))]
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blocks::{self, DocBlock};
use crate::error::{CoreError, ParseError};
use crate::formats::doc::{DocFile, DocKind};
use crate::formats::markers::Marked;
use crate::formats::round::RoundFile;
use crate::formats::stores::{self, Assumptions, Coverage, Notes, Questions, Requirements};
use crate::formats::trace::{id_references, is_id};
use crate::formats::views::HEADER;
use crate::hash::{self, ASSUMPTIONS, REQUIREMENTS};
use crate::ids::Ids;
use crate::snapshot::{
    ActivityEntry, ActivityKind, Coverage as CoverageCounts, Layer, LayerSnapshot, LayerState,
    OpenQuestion, ProjectSnapshot,
};
use crate::state::{StateFile, layer_key};

pub const CONFIG: &str = "qboot.toml";
pub const STATE: &str = ".qboot/state.toml";
pub const IDS: &str = ".qboot/ids.toml";
pub const QUESTIONS: &str = "docs/questions.toml";
pub const REPORTS: &str = "docs/reports";

/// Directories never listed or watched.
pub const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules", ".qboot", "dist"];

/// Where qboot's artifacts live (spec/04 §1). The Files sidebar lists these
/// and the root files below; source code is the editor's business.
pub const ARTIFACT_DIRS: &[&str] = &["docs", "backlog", "sprints", "scripts"];
pub const ROOT_FILES: &[&str] = &[CONFIG, "CONVENTIONS.md", "lessons.md"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FileKind {
    Markdown,
    Toml,
    Json,
    Text,
    Binary,
}

impl FileKind {
    pub fn of(path: &str) -> FileKind {
        let extension = Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "md" | "markdown" => FileKind::Markdown,
            "toml" => FileKind::Toml,
            "json" => FileKind::Json,
            "pdf" | "docx" | "wav" | "mp3" | "m4a" | "mp4" | "mov" | "ogg" | "webm" | "png"
            | "jpg" | "jpeg" | "tif" | "tiff" => FileKind::Binary,
            _ => FileKind::Text,
        }
    }
}

/// State badge shown next to a file in the Files sidebar (spec/09 §5.14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FileBadge {
    None,
    Approved,
    Review,
    Stale,
    Generated,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileEntry {
    /// Relative to the project root, `/`-separated.
    pub path: String,
    pub kind: FileKind,
    pub layer: Option<Layer>,
    pub badge: FileBadge,
}

/// A line in a stale layer that cites something that changed upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ImpactItem {
    pub path: String,
    pub line: u32,
    pub text: String,
    pub ids: Vec<String>,
}

/// A file opened in a viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileView {
    pub path: String,
    pub kind: FileKind,
    /// Metadata only for recognized binary formats; their raw body is never
    /// returned as UTF-8 text. This size is not source provenance or freshness.
    pub binary_bytes: Option<String>,
    /// A generated view (edits are overwritten).
    pub generated: bool,
    pub text: String,
    /// Markdown files that parse: the block model.
    pub blocks: Option<Vec<DocBlock>>,
    /// Why the file does not parse, if it does not.
    pub problem: Option<ParseError>,
}

/// Everything read from a project's files.
#[derive(Debug, Clone, Default)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub intake: toml::Table,
    pub state: StateFile,
    pub catalogue: Option<crate::knowledge::catalogue::Catalogue>,
    pub ids: Ids,
    pub requirements: Requirements,
    pub assumptions: Assumptions,
    pub questions: Questions,
    pub coverage: BTreeMap<Layer, Coverage>,
    pub story_coverage: BTreeMap<String, Coverage>,
    pub backlog: crate::planning::Backlog,
    pub files: Vec<String>,
    /// file → its problem (one per file: the first found).
    pub problems: BTreeMap<String, ParseError>,
    /// Content hash of every listed file and `state.toml` when loaded, so the
    /// watcher can ignore events that changed nothing.
    pub hashes: BTreeMap<String, String>,
}

fn read(root: &Path, rel: &str) -> Option<String> {
    crate::fsio::read_project_text(root, rel).ok().flatten()
}

/// Is `root` a qboot project?
pub fn is_project(root: &Path) -> bool {
    crate::fsio::read_project(root, CONFIG, 1024 * 1024).is_ok_and(|v| v.is_some())
}

/// The project's artifact files (relative, sorted): the root files and
/// everything under the artifact folders, skipping hidden and temp files.
#[cfg(unix)]
pub fn list_files(root: &Path) -> Vec<String> {
    crate::fsio::confined::artifact_files(root).unwrap_or_default()
}

#[cfg(not(unix))]
pub fn list_files(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = ROOT_FILES
        .iter()
        .filter(|f| root.join(f).is_file())
        .map(|f| f.to_string())
        .collect();
    let mut stack: Vec<PathBuf> = ARTIFACT_DIRS.iter().map(|d| root.join(d)).collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if !IGNORED_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    stack.push(p);
                }
            } else if !name.starts_with('.')
                && !name.ends_with(".tmp")
                && let Ok(rel) = p.strip_prefix(root)
            {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

fn layer_named(name: &str) -> Option<Layer> {
    Layer::ALL.into_iter().find(|&l| layer_key(l) == name)
}

/// The layer a path belongs to, when it is a layer artifact or interview file.
pub fn layer_of(path: &str) -> Option<Layer> {
    let seg: Vec<&str> = path.split('/').collect();
    match seg.as_slice() {
        ["docs", "vision.md"] => Some(Layer::Vision),
        ["docs", "architecture.md"] | ["docs", "adr", ..] => Some(Layer::Architecture),
        ["docs", "contracts", ..] | ["docs", "glossary.md"] => Some(Layer::Contracts),
        ["backlog", ..] => Some(Layer::Backlog),
        ["docs", "diagrams" | "interview", "story", ..] => Some(Layer::Backlog),
        ["docs", "diagrams" | "interview", l, ..] => layer_named(l),
        _ => None,
    }
}

/// Generated Markdown views (spec/04 §1).
pub fn is_generated(path: &str, text: Option<&str>) -> bool {
    path.starts_with("docs/reports/") || text.is_some_and(|t| t.starts_with(HEADER.trim_end()))
}

impl Project {
    pub fn load(root: &Path) -> Result<Project, CoreError> {
        Self::load_with(root, || {})
    }
    fn load_with(root: &Path, after_parse: impl FnOnce()) -> Result<Project, CoreError> {
        if !is_project(root) {
            return Err(CoreError::NotAProject(root.display().to_string()));
        }
        let mut p = Project {
            root: root.to_path_buf(),
            ..Project::default()
        };
        let mut problem = |e: ParseError| {
            p.problems.entry(e.path.clone()).or_insert(e);
        };

        let mut absent = BTreeSet::new();
        let mut parse_budget = 64 * 1024 * 1024usize;
        macro_rules! parsed_text {
            ($path:expr) => {{
                let bytes =
                    crate::fsio::read_project(root, $path, parse_budget.min(32 * 1024 * 1024))?;
                let text = bytes
                    .map(|bytes| {
                        parse_budget = parse_budget.saturating_sub(bytes.len());
                        String::from_utf8(bytes)
                            .map_err(|_| CoreError::Refused(format!("{} is not UTF-8", $path)))
                    })
                    .transpose()?;
                if text.is_none() {
                    absent.insert($path.to_string());
                }
                text
            }};
        }
        // qboot.toml: the [intake] table (other tables are config, spec/11).
        let config_text = parsed_text!(CONFIG).ok_or_else(|| {
            CoreError::Refused("project configuration disappeared during loading".into())
        })?;
        p.hashes
            .insert(CONFIG.into(), hash::sha256_hex(config_text.as_bytes()));
        match config_text.parse::<toml::Table>() {
            Ok(t) => {
                p.intake = t
                    .get("intake")
                    .and_then(|v| v.as_table())
                    .cloned()
                    .unwrap_or_default();
            }
            Err(e) => problem(ParseError::from_toml(CONFIG, &config_text, &e)),
        }
        p.name = p
            .intake
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| {
                root.file_name()
                    .map_or_else(|| "project".into(), |n| n.to_string_lossy().to_string())
            });

        if let Some(t) = parsed_text!(STATE) {
            p.hashes
                .insert(STATE.into(), hash::sha256_hex(t.as_bytes()));
            match StateFile::parse(STATE, &t) {
                Ok(s) => p.state = s,
                Err(e) => problem(e),
            }
        }
        if let Some(t) = parsed_text!(IDS) {
            p.hashes.insert(IDS.into(), hash::sha256_hex(t.as_bytes()));
            match Ids::parse(IDS, &t) {
                Ok(ids) => p.ids = ids,
                Err(e) => problem(e),
            }
        }
        macro_rules! store {
            ($field:ident, $path:expr) => {
                if let Some(t) = parsed_text!($path) {
                    p.hashes
                        .insert($path.into(), hash::sha256_hex(t.as_bytes()));
                    match stores::parse($path, &t) {
                        Ok(v) => p.$field = v,
                        Err(e) => problem(e),
                    }
                }
            };
        }
        store!(requirements, REQUIREMENTS);
        store!(assumptions, ASSUMPTIONS);
        store!(questions, QUESTIONS);
        store!(backlog, crate::planning::STORE);
        after_parse();

        #[cfg(unix)]
        {
            p.files = crate::fsio::confined::artifact_files(root)?;
        }
        #[cfg(not(unix))]
        {
            p.files = list_files(root);
        }
        p.catalogue = crate::knowledge::catalogue::Catalogue::load(root, &p.state)?;
        let mut read_budget = 64 * 1024 * 1024usize;
        // Track only the source paths owned by reviewed Sprint 0 cards, rather
        // than treating build outputs as artifacts. This keeps readiness live
        // when accepted source or a frozen test is edited outside qboot.
        let mut code_paths = Vec::new();
        for id in crate::sprint0::task_ids(&p) {
            code_paths.push(crate::code_loop::state_path(&id));
            if let Some(task) = crate::sprint0::task(&p, &id) {
                code_paths.extend(
                    task.files
                        .iter()
                        .map(|path| path.strip_prefix("new:").unwrap_or(path).to_string()),
                );
            }
        }
        for path in code_paths {
            if let Ok(Some(bytes)) =
                crate::fsio::read_project(root, &path, read_budget.min(32 * 1024 * 1024))
            {
                read_budget = read_budget.saturating_sub(bytes.len());
                p.hashes.insert(path, hash::sha256_hex(&bytes));
            }
        }
        let parsed = [
            CONFIG,
            STATE,
            IDS,
            REQUIREMENTS,
            ASSUMPTIONS,
            QUESTIONS,
            crate::planning::STORE,
        ];
        let paths: BTreeSet<_> = p.files.iter().map(String::as_str).chain(parsed).collect();
        for path in paths {
            // References are discovered by the bounded source scanner, not read
            // eagerly by canonical parsing or sidebar rendering.
            if p.catalogue.is_some()
                && path.starts_with("docs/")
                && !p.registered_artifact(path)
                && !parsed.contains(&path)
            {
                continue;
            }
            let bytes = crate::fsio::read_project(root, path, read_budget.min(32 * 1024 * 1024));
            match bytes {
                Ok(Some(bytes)) => {
                    read_budget = read_budget.saturating_sub(bytes.len());
                    let observed = hash::sha256_hex(&bytes);
                    if absent.contains(path)
                        || p.hashes.get(path).is_some_and(|prior| prior != &observed)
                    {
                        return Err(CoreError::Refused(format!(
                            "{path} changed while the project was being parsed"
                        )));
                    }
                    p.hashes.insert(path.into(), observed);
                }
                Ok(None) | Err(_) if p.hashes.contains_key(path) => {
                    return Err(CoreError::Refused(format!(
                        "{path} disappeared or became unreadable while being parsed"
                    )));
                }
                Ok(None) | Err(_) => {}
            }
        }
        for path in p.files.clone() {
            if !p.registered_artifact(&path) {
                continue;
            }
            let Some(text) = read(root, &path) else {
                continue;
            };
            if p.hashes.get(&path) != Some(&hash::sha256_hex(text.as_bytes())) {
                return Err(CoreError::Refused(format!(
                    "{path} changed while its artefact was being parsed"
                )));
            }
            if let Some(e) = p.check_registered_file(&path, &text) {
                p.problems.entry(path.clone()).or_insert(e);
            }
            if !p.registered_artifact(&path) {
                continue;
            }
            if let Some(layer) = path
                .strip_prefix("docs/interview/")
                .and_then(|r| r.strip_suffix("/coverage.toml"))
                .and_then(layer_named)
                && let Ok(c) = stores::parse::<Coverage>(&path, &text)
            {
                p.coverage.insert(layer, c);
            }
            if let Some(id) = path
                .strip_prefix("docs/interview/story/")
                .and_then(|r| r.strip_suffix("/coverage.toml"))
                .filter(|id| crate::planning::numbered(id, "STORY-"))
                && let Ok(c) = stores::parse::<Coverage>(&path, &text)
            {
                p.story_coverage.insert(id.to_string(), c);
            }
        }
        // Existing IDs raise the allocator's marks (never reuse, spec/03 §4).
        let existing: Vec<String> = p
            .requirements
            .items
            .iter()
            .map(|r| r.id.clone())
            .chain(p.assumptions.items.iter().map(|a| a.id.clone()))
            .chain(p.questions.items.iter().map(|q| q.id.clone()))
            .chain(p.backlog.epics.iter().map(|e| e.id.clone()))
            .chain(p.backlog.stories.iter().map(|s| s.id.clone()))
            .chain(p.files.iter().filter_map(|p| {
                p.strip_prefix("backlog/tasks/")
                    .or_else(|| p.strip_prefix("sprints/sprint-0/tasks/"))
                    .and_then(|p| p.strip_suffix(".md"))
                    .map(str::to_owned)
            }))
            .collect();
        p.ids.observe(existing.iter().map(String::as_str));
        Ok(p)
    }

    /// `[checks].timeout_s` (default 600, spec/06 G12).
    pub fn checks_timeout_s(&self) -> u64 {
        u64::from(self.config_u32("checks", "timeout_s", 600))
    }

    /// A positive integer from the project's `qboot.toml`, else `default`.
    pub fn config_bool(&self, section: &str, key: &str, default: bool) -> bool {
        read(&self.root, CONFIG)
            .and_then(|text| text.parse::<toml::Table>().ok())
            .and_then(|table| table.get(section)?.get(key)?.as_bool())
            .unwrap_or(default)
    }

    pub fn config_u32(&self, section: &str, key: &str, default: u32) -> u32 {
        read(&self.root, CONFIG)
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|t| t.get(section)?.get(key)?.as_integer())
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .unwrap_or(default)
    }

    /// A string from the project's `qboot.toml`.
    pub fn config_str(&self, section: &str, key: &str) -> Option<String> {
        read(&self.root, CONFIG)
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|t| t.get(section)?.get(key)?.as_str().map(str::to_string))
    }

    /// A float from the project's `qboot.toml`, else `default`.
    pub fn config_f32(&self, section: &str, key: &str, default: f32) -> f32 {
        read(&self.root, CONFIG)
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|t| {
                let v = t.get(section)?.get(key)?;
                v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
            })
            .map_or(default, |f| f as f32)
    }

    /// `[review].lenses.<artifact>` (spec/15 §9), else the default; unknown
    /// lens names are left out.
    pub fn lenses(&self, artifact: &str) -> Vec<String> {
        const KNOWN: [&str; 11] = [
            "faithfulness",
            "contradiction",
            "gaps",
            "ambiguity",
            "testability",
            "edge_cases",
            "spec_conformance",
            "interface_consistency",
            "scope",
            "completeness",
            "prose",
        ];
        let default: &[&str] = match artifact {
            "operator_questions" => &["faithfulness", "prose"],
            "documents" => &["gaps", "contradiction", "ambiguity", "testability", "prose"],
            "diagrams" => &["faithfulness"],
            "analysis" => &["contradiction"],
            "test_list" => &["edge_cases"],
            "story_set" => &["testability", "scope"],
            "task_cards" => &["completeness"],
            "code" => &["spec_conformance", "edge_cases"],
            "test_code" => &["spec_conformance"],
            _ => &[],
        };
        let configured: Option<Vec<String>> = read(&self.root, CONFIG)
            .and_then(|t| t.parse::<toml::Table>().ok())
            .and_then(|t| {
                let list = t
                    .get("review")?
                    .get("lenses")?
                    .get(artifact)?
                    .as_array()?
                    .clone();
                Some(
                    list.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect(),
                )
            });
        configured
            .unwrap_or_else(|| default.iter().map(|s| s.to_string()).collect())
            .into_iter()
            .filter(|l| KNOWN.contains(&l.as_str()))
            .collect()
    }

    /// IDs that exist and are active (spec/15 §5.1): requirements, assumptions
    /// and questions that are open or answered.
    pub fn active_ids(&self) -> std::collections::BTreeSet<String> {
        let r = self
            .requirements
            .items
            .iter()
            .filter(|r| r.status == "active")
            .map(|r| r.id.clone());
        let a = self
            .assumptions
            .items
            .iter()
            .filter(|a| a.status == "active")
            .map(|a| a.id.clone());
        let q = self
            .questions
            .items
            .iter()
            .filter(|q| q.status == "open" || q.status == "answered")
            .map(|q| q.id.clone());
        r.chain(a).chain(q).chain(self.adr_ids()).collect()
    }

    /// The ADRs that exist (`docs/adr/ADR-NNNN-<slug>.md`), which documents cite.
    pub fn adr_ids(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|f| self.registered_artifact(f))
            .filter_map(|f| f.strip_prefix("docs/adr/"))
            .filter_map(|name| {
                let id = name.get(..8)?;
                crate::formats::trace::is_id(id).then(|| id.to_string())
            })
            .collect()
    }

    pub fn registered_artifact(&self, path: &str) -> bool {
        self.catalogue.as_ref().is_none_or(|c| {
            c.entry(path).is_some_and(|e| !e.retired)
                || self.state.project.artifact_writes.contains_key(path)
        })
    }
    pub fn layer_artifacts(&self, layer: Layer) -> Vec<String> {
        self.catalogue.as_ref().map_or_else(
            || hash::layer_artifacts(&self.root, layer),
            |c| c.layer_artifacts(layer),
        )
    }
    fn path_layer(&self, path: &str) -> Option<Layer> {
        match &self.catalogue {
            None => layer_of(path),
            Some(c) => c.entry(path).and_then(|_| layer_of(path)),
        }
    }
    fn generated(&self, path: &str, text: Option<&str>) -> bool {
        self.catalogue.as_ref().map_or_else(
            || is_generated(path, text),
            |c| {
                c.entry(path)
                    .is_some_and(|e| e.role == crate::knowledge::catalogue::Role::Generated)
            },
        )
    }
    fn check_registered_file(&self, path: &str, text: &str) -> Option<ParseError> {
        if self
            .catalogue
            .as_ref()
            .is_some_and(|c| path.starts_with("docs/") && c.entry(path).is_none())
        {
            None
        } else {
            check_file(path, text)
        }
    }
    pub fn layer_state(&self, layer: Layer) -> LayerState {
        self.state.layer_state(layer)
    }

    /// Artifacts of `layer` whose bytes differ from those recorded at approval.
    /// Without per-file records every artifact counts as changed.
    pub fn changed_artifacts(&self, layer: Layer) -> Vec<String> {
        let record = self.state.get(layer);
        if record.approved_hash.is_none() {
            return Vec::new();
        }
        let now = self.layer_artifacts(layer);
        let all: BTreeSet<&String> = now.iter().chain(record.artifact_hashes.keys()).collect();
        all.into_iter()
            .filter(|a| {
                let current = hash::artifact_bytes(&self.root, a)
                    .ok()
                    .map(|b| hash::sha256_hex(&b));
                record.artifact_hashes.get(*a) != current.as_ref()
                    || record.artifact_hashes.is_empty()
            })
            .cloned()
            .collect()
    }

    /// IDs a changed artifact defines or cites (store entries of that layer, or
    /// every ID referenced in a document).
    fn ids_in(&self, artifact: &str) -> BTreeSet<String> {
        if let Some((store, code)) = artifact.split_once('#') {
            let entries = match store {
                REQUIREMENTS => stores::Entries::entries(&self.requirements),
                ASSUMPTIONS => stores::Entries::entries(&self.assumptions),
                _ => Vec::new(),
            };
            return entries
                .into_iter()
                .filter(|(_, c, _)| c == code)
                .map(|(id, _, _)| id)
                .collect();
        }
        let mut ids: BTreeSet<String> = read(&self.root, artifact)
            .map(|t| id_references(&t).into_iter().map(|(id, _)| id).collect())
            .unwrap_or_default();
        // ADRs, stories and tasks are defined by their file name.
        if let Some(stem) = Path::new(artifact).file_stem().and_then(|s| s.to_str()) {
            let id: String = stem.split('-').take(2).collect::<Vec<_>>().join("-");
            if is_id(&id) {
                ids.insert(id);
            }
        }
        ids
    }

    /// Lines of a stale layer citing an ID defined in a changed upstream file
    /// (spec/03 §8 "Staleness").
    pub fn impact(&self, layer: Layer) -> Vec<ImpactItem> {
        if self.layer_state(layer) != LayerState::Stale {
            return Vec::new();
        }
        let changed: BTreeSet<String> = Layer::ALL
            .into_iter()
            .filter(|&u| u.index() < layer.index())
            .flat_map(|u| self.changed_artifacts(u))
            .flat_map(|a| self.ids_in(&a))
            .collect();
        if changed.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for artifact in self.layer_artifacts(layer) {
            if let Some((store, code)) = artifact.split_once('#') {
                // Store entries of this layer that cite a changed ID.
                let entries = match store {
                    REQUIREMENTS => stores::Entries::entries(&self.requirements),
                    ASSUMPTIONS => stores::Entries::entries(&self.assumptions),
                    _ => Vec::new(),
                };
                let text = read(&self.root, store).unwrap_or_default();
                for (id, _, value) in entries.into_iter().filter(|(_, c, _)| c == code) {
                    let cited: Vec<String> = id_references(&value.to_string())
                        .into_iter()
                        .map(|(i, _)| i)
                        .filter(|i| *i != id && changed.contains(i))
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    if cited.is_empty() {
                        continue;
                    }
                    let line = text
                        .lines()
                        .position(|l| l.trim() == format!("id = \"{id}\""))
                        .map_or(1, |i| u32::try_from(i + 1).unwrap_or(u32::MAX));
                    let summary = value
                        .get("text")
                        .and_then(|t| t.as_str())
                        .unwrap_or_default();
                    out.push(ImpactItem {
                        path: store.to_string(),
                        line,
                        text: format!("{id}: {summary}").chars().take(160).collect(),
                        ids: cited,
                    });
                }
                continue;
            }
            let Some(text) = read(&self.root, &artifact) else {
                continue;
            };
            for (i, line) in text.lines().enumerate() {
                let ids: Vec<String> = id_references(line)
                    .into_iter()
                    .map(|(id, _)| id)
                    .filter(|id| changed.contains(id))
                    .collect();
                if !ids.is_empty() {
                    out.push(ImpactItem {
                        path: artifact.clone(),
                        line: u32::try_from(i + 1).unwrap_or(u32::MAX),
                        text: line.trim().chars().take(160).collect(),
                        ids,
                    });
                }
            }
        }
        out.dedup();
        out
    }

    fn coverage_counts(&self, layer: Layer) -> CoverageCounts {
        let mut c = CoverageCounts::default();
        if let Some(cov) = self.coverage.get(&layer) {
            for k in &cov.categories {
                match k.status.as_str() {
                    "confirmed" => c.confirmed += 1,
                    "assumed" => c.assumed += 1,
                    _ => c.unknown += 1,
                }
            }
        }
        c
    }

    pub fn files(&self) -> Vec<FileEntry> {
        // Each layer's artifacts and changes, computed once (hashing is the cost).
        let artifacts: BTreeMap<Layer, BTreeSet<String>> = Layer::ALL
            .into_iter()
            .map(|l| (l, self.layer_artifacts(l).into_iter().collect()))
            .collect();
        let changed: BTreeMap<Layer, BTreeSet<String>> = Layer::ALL
            .into_iter()
            .filter(|&l| self.layer_state(l) == LayerState::Review)
            .map(|l| (l, self.changed_artifacts(l).into_iter().collect()))
            .collect();
        self.files
            .iter()
            .map(|path| {
                let layer = self.path_layer(path);
                let legacy_text = self
                    .catalogue
                    .is_none()
                    .then(|| read(&self.root, path))
                    .flatten();
                let badge = if self.problems.contains_key(path) {
                    FileBadge::Error
                } else if self.generated(path, legacy_text.as_deref()) {
                    FileBadge::Generated
                } else if let Some(l) =
                    layer.filter(|l| artifacts.get(l).is_some_and(|a| a.contains(path)))
                {
                    match self.layer_state(l) {
                        LayerState::Approved => FileBadge::Approved,
                        LayerState::Stale => FileBadge::Stale,
                        LayerState::Review if changed.get(&l).is_some_and(|c| c.contains(path)) => {
                            FileBadge::Review
                        }
                        _ => FileBadge::None,
                    }
                } else {
                    FileBadge::None
                };
                FileEntry {
                    path: path.clone(),
                    kind: FileKind::of(path),
                    layer,
                    badge,
                }
            })
            .collect()
    }

    /// Activity from files: approvals and gate reports, newest first.
    fn activity(&self) -> Vec<ActivityEntry> {
        let mut out = Vec::new();
        for layer in Layer::ALL {
            let r = self.state.get(layer);
            if let Some(at) = r.approved_at.filter(|_| r.approved_hash.is_some()) {
                out.push(ActivityEntry {
                    at,
                    kind: ActivityKind::Approved,
                    text: format!("{layer} approved"),
                });
            }
        }
        for path in self
            .files
            .iter()
            .filter(|p| p.starts_with("docs/reports/") && self.registered_artifact(p))
        {
            if let Some(entry) = report_activity(path, read(&self.root, path).as_deref()) {
                out.push(entry);
            }
        }
        out.sort_by(|a, b| b.at.cmp(&a.at));
        out
    }

    pub fn snapshot(&self, version: u64, session: &[ActivityEntry]) -> ProjectSnapshot {
        let layers = Layer::ALL
            .into_iter()
            .map(|layer| {
                let r = self.state.get(layer);
                LayerSnapshot {
                    layer,
                    state: r.state,
                    rounds: r.rounds,
                    coverage: self.coverage_counts(layer),
                    approved_at: r.approved_at.clone(),
                    changed: if r.state == LayerState::Review {
                        self.changed_artifacts(layer)
                    } else {
                        Vec::new()
                    },
                    impact: self.impact(layer),
                    overrides: r.overrides.clone(),
                }
            })
            .collect();
        let mut question_views = std::collections::BTreeMap::new();
        let open_questions = self
            .questions
            .items
            .iter()
            .filter(|q| q.status == "open")
            .filter_map(|q| {
                let layer = layer_named(&q.layer)?;
                let scope = q.layer.clone();
                let view = question_views
                    .entry(scope.clone())
                    .or_insert_with(|| crate::interview::view(self, &scope));
                let card = view
                    .questions
                    .iter()
                    .find(|card| card.id == q.id && card.question_fingerprint.is_some())
                    .cloned();
                Some(OpenQuestion {
                    scope,
                    card,
                    id: q.id.clone(),
                    layer,
                    text: q.text.clone(),
                })
            })
            .collect();
        let mut activity: Vec<ActivityEntry> = session.to_vec();
        activity.extend(self.activity());
        activity.sort_by(|a, b| b.at.cmp(&a.at));
        activity.truncate(8);
        ProjectSnapshot {
            document_tracking_enabled: self.state.project.knowledge_version == Some(1)
                && self.state.project.catalogue_version == Some(1),
            sprint0: Some(crate::sprint0::view(self)),
            backlog: (!self.backlog.stories.is_empty()).then(|| crate::planning::view(self)),
            name: self.name.clone(),
            root: self.root.clone(),
            layers,
            sprint0_ready: self.state.project.sprint0_ready
                && crate::sprint0::review_gate(
                    self,
                    self.config_bool("planning", "run_code_loop", true),
                )
                .passed,
            open_questions,
            activity,
            version,
            files: self.files(),
            problems: self.problems.values().cloned().collect(),
            interview: Layer::ALL
                .into_iter()
                .find(|&l| self.layer_state(l) == LayerState::Interviewing)
                .map(|l| crate::interview::view(self, crate::state::layer_key(l))),
            reviews: self
                .state
                .review
                .iter()
                .map(|(artifact, r)| crate::snapshot::ReviewBadge {
                    artifact: artifact.clone(),
                    status: r.status,
                    run_id: r.run_id.clone(),
                    reason: r.reason.clone(),
                })
                .collect(),
            escalations: crate::review::escalations(self),
            prompts: crate::prompts::statuses(&self.root),
            playback: Layer::ALL
                .into_iter()
                .find(|&l| self.layer_state(l) == LayerState::Playback)
                .map(|l| crate::playback::view(self, l)),
            drafting: Layer::ALL
                .into_iter()
                .find(|&l| {
                    matches!(
                        self.layer_state(l),
                        LayerState::Drafting | LayerState::Review
                    ) && crate::gates::draft_key(l).is_some()
                })
                .map(|l| crate::drafting::view(self, l)),
        }
    }

    /// A file for a viewer. `rel` must stay inside the project.
    pub fn view(&self, rel: &str) -> Result<FileView, CoreError> {
        let kind = FileKind::of(rel);
        if kind == FileKind::Binary {
            #[cfg(unix)]
            let bytes = crate::fsio::confined::ordinary_size(&self.root, rel)?
                .ok_or_else(|| CoreError::Refused(format!("{rel} is missing")))?;
            #[cfg(not(unix))]
            return Err(CoreError::Refused(
                "binary metadata viewing is unavailable on this platform".into(),
            ));
            #[cfg(unix)]
            return Ok(FileView {
                path: rel.into(),
                kind,
                binary_bytes: Some(bytes.to_string()),
                generated: false,
                text: String::new(),
                blocks: None,
                problem: None,
            });
        }
        let text = crate::fsio::read_project_text(&self.root, rel)?
            .ok_or_else(|| CoreError::Refused(format!("{rel} is missing")))?;
        let problem = self
            .problems
            .get(rel)
            .cloned()
            .or_else(|| self.check_registered_file(rel, &text));
        let blocks =
            (kind == FileKind::Markdown && problem.is_none()).then(|| blocks::parse(&text));
        Ok(FileView {
            path: rel.to_string(),
            kind,
            binary_bytes: None,
            generated: self.generated(rel, Some(&text)),
            text,
            blocks,
            problem,
        })
    }
}

/// `root/rel`, refusing absolute paths and `..` (the front end names files).
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, CoreError> {
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(CoreError::Refused(format!(
            "{rel} is not a path inside the project"
        )));
    }
    Ok(root.join(p))
}

/// Parse a file by its location; `Some(problem)` if it does not parse.
pub fn check_file(path: &str, text: &str) -> Option<ParseError> {
    let seg: Vec<&str> = path.split('/').collect();
    let result: Result<(), ParseError> = match seg.as_slice() {
        ["docs", "interview", .., f] if f.starts_with("round-") || *f == "adhoc.md" => {
            RoundFile::parse(path, text).map(|_| ())
        }
        ["docs", "interview", .., "coverage.toml"] => {
            stores::parse::<Coverage>(path, text).map(|_| ())
        }
        ["docs", "diagrams", .., f] if f.ends_with(".notes.toml") => {
            stores::parse::<Notes>(path, text).map(|_| ())
        }
        ["docs", "diagrams", .., f] if f.ends_with(".json") => {
            serde_json::from_str::<qboot_diagram::Envelope>(text)
                .map_err(|e| {
                    ParseError::new(
                        "store.parse.diagram",
                        path,
                        u32::try_from(e.line()).unwrap_or(1),
                        format!("not a diagram file: {e}"),
                    )
                })
                .and_then(
                    |env| match qboot_diagram::validate::check(&env.diagram).first() {
                        Some(p) => Err(ParseError::new(
                            "store.parse.diagram",
                            path,
                            1,
                            format!("{}: {}", p.path, p.message),
                        )),
                        None => Ok(()),
                    },
                )
        }
        ["docs", "vision.md" | "architecture.md"] | ["docs", "contracts", _] => {
            DocFile::parse(path, text, DocKind::Layer).map(|_| ())
        }
        ["backlog", "stories", _] => DocFile::parse(path, text, DocKind::Story).map(|_| ()),
        ["backlog", "tasks", _] => DocFile::parse(path, text, DocKind::Task).map(|_| ()),
        ["backlog", "backlog.toml"] => {
            stores::parse::<crate::planning::Backlog>(path, text).map(|_| ())
        }
        ["docs", "requirements.toml"] => stores::parse::<Requirements>(path, text).map(|_| ()),
        ["docs", "assumptions.toml"] => stores::parse::<Assumptions>(path, text).map(|_| ()),
        ["docs", "questions.toml"] => stores::parse::<Questions>(path, text).map(|_| ()),
        [.., f] if f.ends_with(".toml") => text
            .parse::<toml::Table>()
            .map(|_| ())
            .map_err(|e| ParseError::from_toml(path, text, &e)),
        [.., f] if f.ends_with(".json") => serde_json::from_str::<serde_json::Value>(text)
            .map(|_| ())
            .map_err(|e| {
                ParseError::new(
                    "store.parse.json",
                    path,
                    u32::try_from(e.line()).unwrap_or(1),
                    e.to_string(),
                )
            }),
        // Other Markdown: markers, when present, must still be well formed.
        [.., f] if f.ends_with(".md") && !is_generated(path, Some(text)) => {
            Marked::parse(path, text).map(|_| ())
        }
        _ => Ok(()),
    };
    result.err()
}

/// `docs/reports/20261026-091402-check.md` → an activity entry.
fn report_activity(path: &str, text: Option<&str>) -> Option<ActivityEntry> {
    let name = Path::new(path).file_stem()?.to_str()?;
    let (date, rest) = name.split_once('-')?;
    let (time, command) = rest.split_once('-')?;
    if date.len() != 8 || time.len() != 6 {
        return None;
    }
    let at = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &date[..4],
        &date[4..6],
        &date[6..],
        &time[..2],
        &time[2..4],
        &time[4..]
    );
    let text = text.unwrap_or_default();
    let summary = text
        .lines()
        .find_map(|l| l.strip_prefix("Summary: "))
        .unwrap_or(command)
        .to_string();
    // Check reports say `passed`; review reports `accepted` or `overridden`.
    let passed = text.lines().any(|l| {
        matches!(
            l.trim(),
            "Result: passed" | "Result: accepted" | "Result: overridden"
        )
    });
    Some(ActivityEntry {
        at,
        kind: if passed {
            ActivityKind::GatePassed
        } else {
            ActivityKind::GateFailed
        },
        text: summary,
    })
}

/// What the Welcome window shows for a recent project, read without opening it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectPeek {
    pub path: String,
    pub name: String,
    /// The first layer not approved, and its state.
    pub layer: Option<Layer>,
    pub state: Option<LayerState>,
    /// The folder is gone or is no longer a qboot project.
    pub missing: bool,
}

pub fn peek(root: &Path) -> ProjectPeek {
    let fallback = root.file_name().map_or_else(
        || root.display().to_string(),
        |n| n.to_string_lossy().to_string(),
    );
    if !is_project(root) {
        return ProjectPeek {
            path: root.display().to_string(),
            name: fallback,
            layer: None,
            state: None,
            missing: true,
        };
    }
    let name = read(root, CONFIG)
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| {
            t.get("intake")
                .and_then(|i| i.get("name"))
                .and_then(|n| n.as_str())
                .map(str::to_string)
        })
        .unwrap_or(fallback);
    let state = read(root, STATE)
        .and_then(|t| StateFile::parse(STATE, &t).ok())
        .unwrap_or_default();
    let layer = Layer::ALL
        .into_iter()
        .find(|&l| state.layer_state(l) != LayerState::Approved);
    ProjectPeek {
        path: root.display().to_string(),
        name,
        layer,
        state: layer.map(|l| state.layer_state(l)),
        missing: false,
    }
}

/// `[ui].editor` (spec/10 §4) as argv: `{path}` and `{line}` substituted,
/// double quotes group words. `None` when the template is empty.
pub fn editor_argv(template: &str, path: &str, line: u32) -> Option<Vec<String>> {
    let mut argv = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in template.trim().chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !word.is_empty() {
                    argv.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        argv.push(word);
    }
    if argv.is_empty() {
        return None;
    }
    let line = line.max(1).to_string();
    Some(
        argv.into_iter()
            .map(|w| w.replace("{path}", path).replace("{line}", &line))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsed_bytes_and_absence_cannot_be_rebound_to_a_later_read() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join(CONFIG);
        std::fs::write(&config, "[intake]\nname='original'\n").unwrap();
        let stable = Project::load_with(root.path(), || {}).unwrap();
        assert_eq!(stable.name, "original");
        assert!(
            Project::load_with(root.path(), || {
                std::fs::write(&config, "[intake]\nname='changed'\n").unwrap();
            })
            .is_err()
        );
        let requirements = root.path().join(REQUIREMENTS);
        std::fs::create_dir_all(requirements.parent().unwrap()).unwrap();
        assert!(
            Project::load_with(root.path(), || {
                std::fs::write(&requirements, "# Created after parsing an absent store.\n")
                    .unwrap();
            })
            .is_err()
        );
        assert!(
            Project::load_with(root.path(), || {
                std::fs::remove_file(&requirements).unwrap();
            })
            .is_err()
        );
    }

    #[test]
    fn editor_templates() {
        assert_eq!(
            editor_argv("code -g {path}:{line}", "/p/a b.md", 12),
            Some(vec!["code".into(), "-g".into(), "/p/a b.md:12".into()])
        );
        assert_eq!(
            editor_argv("open -a \"Sublime Text\" {path}", "/p/x.md", 0),
            Some(vec![
                "open".into(),
                "-a".into(),
                "Sublime Text".into(),
                "/p/x.md".into()
            ])
        );
        assert_eq!(editor_argv("  ", "/p", 1), None);
    }

    #[test]
    fn layer_of_paths() {
        assert_eq!(layer_of("docs/vision.md"), Some(Layer::Vision));
        assert_eq!(
            layer_of("docs/adr/ADR-0001-x.md"),
            Some(Layer::Architecture)
        );
        assert_eq!(
            layer_of("docs/interview/contracts/round-01.md"),
            Some(Layer::Contracts)
        );
        assert_eq!(
            layer_of("docs/diagrams/story/STORY-001/a.json"),
            Some(Layer::Backlog)
        );
        assert_eq!(layer_of("CONVENTIONS.md"), None);
    }

    #[test]
    fn safe_join_refuses_escapes() {
        let root = Path::new("/p");
        assert!(safe_join(root, "docs/a.md").is_ok());
        assert!(safe_join(root, "../a.md").is_err());
        assert!(safe_join(root, "/etc/passwd").is_err());
    }
}
