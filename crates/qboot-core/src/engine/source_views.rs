//! Bounded retained-document views. Every call revalidates its observation;
//! cached navigation and displayed hashes do not confer source authority.
use super::*;
use crate::knowledge::{
    UnitAnchor,
    extracted::{BinaryAnchor, ExtractionCoverage},
    scan::SourceFormat,
    store::{ExtractionKind, Inventory, PresenceStatus, Receipt, Store},
};
use serde::{Deserialize, Serialize};

const PAGE: usize = 50;
const HISTORY: usize = 20;
const PREVIEW_BYTES: usize = 64 * 1024;
const PREVIEW_UNITS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SourceViewState {
    Inactive,
    Ready,
    Paused,
    Retained,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SourceCursor {
    pub inventory_head: Option<String>,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SourceSelection {
    pub path: String,
    pub receipt: String,
    pub inventory_head: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SourceRow {
    pub path: String,
    pub receipt: String,
    pub source_id: String,
    pub sha256: String,
    pub format: SourceFormat,
    pub status: Option<PresenceStatus>,
    pub problem: Option<String>,
    /// Present in this observation, not an atomic assertion about today's disk.
    pub observed_present: bool,
    /// Present as an unchanged registered artefact rather than incoming source.
    pub managed_current: bool,
    pub managed_edit: bool,
    pub extraction_attempted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocumentSources {
    pub state: SourceViewState,
    pub reason: Option<String>,
    pub observed_at: Option<String>,
    pub inventory_head: Option<String>,
    pub capture_head: Option<String>,
    pub rows: Vec<SourceRow>,
    pub next: Option<SourceCursor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SourceVersion {
    pub receipt: String,
    pub sha256: String,
    pub received_at: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub sequence: u64,
    pub text_version: Option<String>,
    pub extraction_attempted: bool,
}
impl From<&Receipt> for SourceVersion {
    fn from(r: &Receipt) -> Self {
        Self {
            receipt: r.id.clone(),
            sha256: r.body.original_sha256.clone(),
            received_at: r.body.received_at.clone(),
            sequence: r.body.sequence,
            text_version: r.body.text.as_ref().map(|t| t.version.clone()),
            extraction_attempted: r
                .body
                .text
                .as_ref()
                .is_some_and(|t| matches!(t.kind, ExtractionKind::Binary { .. })),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SourcePreviewUnit {
    pub number: u32,
    pub anchor: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SourcePreview {
    pub status: PresenceStatus,
    pub version: String,
    pub extractor: String,
    pub coverage: String,
    pub notices: Vec<String>,
    pub units: Vec<SourcePreviewUnit>,
    /// Preview truncation is independent of the extractor's Partial outcome.
    pub truncated: bool,
    pub metadata_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocumentSource {
    pub state: SourceViewState,
    pub selection: SourceSelection,
    pub version: SourceVersion,
    pub observed_present: bool,
    pub managed_current: bool,
    pub selected_is_observed: bool,
    pub can_extract: bool,
    pub history: Vec<SourceVersion>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub next_history: Option<u64>,
    pub preview: Option<SourcePreview>,
}

fn refused(text: &str) -> CoreError {
    CoreError::Refused(text.into())
}
impl Engine {
    /// Navigation may resolve a path to its observed version. Extraction still
    /// submits the explicit receipt/head returned in the resulting detail view.
    pub fn document_source_path(&self, path: &str) -> Result<DocumentSource, CoreError> {
        let (_, inventory) = self.source_inventory()?;
        if inventory.managed.contains_key(path) {
            return Err(refused(
                "This file matches its registered version; earlier retained input is available in Sources.",
            ));
        }
        let store = Store::open_read(self.root())?;
        let receipt = if let Some(current) = inventory.documents.get(path) {
            current.receipt.clone()
        } else {
            store
                .document_history(path, inventory.capture_head.as_deref(), None, 1)?
                .0
                .first()
                .map(|r| r.id.clone())
                .ok_or_else(|| refused("no retained document version exists at this path"))?
        };
        self.document_source(
            SourceSelection {
                path: path.into(),
                receipt,
                inventory_head: inventory.head,
            },
            None,
        )
    }
    fn source_inventory(&self) -> Result<(SourceViewState, Inventory), CoreError> {
        let p = Project::load(self.root())?;
        if p.state.project.knowledge_version != Some(1)
            || p.state.project.catalogue_version != Some(1)
        {
            return Err(refused(
                "document tracking has not been activated for this project",
            ));
        }
        if !self.read_only() {
            return self
                .observed_documents()
                .map(|i| (SourceViewState::Ready, i));
        }
        let catalogue = p
            .catalogue
            .as_ref()
            .ok_or_else(|| refused("document ownership is unavailable"))?;
        catalogue.require_current(self.root(), &p.state)?;
        // Read-only windows inspect the anchored retained observation. They do
        // not reconcile disk, repair metadata or claim current presence.
        Ok((
            SourceViewState::Retained,
            Store::open_read(self.root())?.tracked_inventory()?,
        ))
    }
    pub fn document_sources(
        &self,
        cursor: Option<SourceCursor>,
    ) -> Result<DocumentSources, CoreError> {
        let p = Project::load(self.root())?;
        if p.state.project.knowledge_version != Some(1)
            || p.state.project.catalogue_version != Some(1)
        {
            return Ok(DocumentSources {
                state: SourceViewState::Inactive,
                reason: Some("Document tracking has not been activated for this project.".into()),
                observed_at: None,
                inventory_head: None,
                capture_head: None,
                rows: vec![],
                next: None,
            });
        }
        let (state, inventory) = match self.source_inventory() {
            Ok(value) => value,
            Err(error) => {
                return Ok(DocumentSources {
                    state: SourceViewState::Paused,
                    reason: Some(error.to_string()),
                    observed_at: None,
                    inventory_head: None,
                    capture_head: None,
                    rows: vec![],
                    next: None,
                });
            }
        };
        if cursor
            .as_ref()
            .is_some_and(|c| c.inventory_head != inventory.head)
        {
            return Err(refused("source page changed; refresh the list"));
        }
        let store = Store::open_read(self.root())?;
        let page =
            store.document_page(&inventory, cursor.as_ref().map(|c| c.after.as_str()), PAGE)?;
        let rows = page
            .rows
            .into_iter()
            .map(|(path, r)| {
                let present = inventory.documents.get(&path);
                let managed = inventory.managed.contains_key(&path);
                SourceRow {
                    path,
                    receipt: r.id,
                    source_id: r.body.source_id,
                    sha256: r.body.original_sha256,
                    format: r.body.format,
                    status: present.map(|p| p.status.clone()),
                    problem: present.and_then(|p| p.problem.clone()),
                    observed_present: present.is_some() || managed,
                    managed_current: managed,
                    managed_edit: present.is_some_and(|p| p.managed_edit),
                    extraction_attempted: r
                        .body
                        .text
                        .is_some_and(|t| matches!(t.kind, ExtractionKind::Binary { .. })),
                }
            })
            .collect();
        if self.source_inventory()? != (state, inventory.clone()) {
            return Err(refused("sources changed while reading the list"));
        }
        Ok(DocumentSources {
            state,
            reason: None,
            observed_at: inventory.observed_at,
            next: page.next.map(|after| SourceCursor {
                inventory_head: inventory.head.clone(),
                after,
            }),
            inventory_head: inventory.head,
            capture_head: inventory.capture_head,
            rows,
        })
    }
    pub fn document_source(
        &self,
        selection: SourceSelection,
        before: Option<u64>,
    ) -> Result<DocumentSource, CoreError> {
        let (state, inventory) = self.source_inventory()?;
        if selection.inventory_head != inventory.head {
            return Err(refused(
                "selected source observation changed; refresh the list",
            ));
        }
        let store = Store::open_read(self.root())?;
        let receipt = store.document_receipt(
            &selection.path,
            &selection.receipt,
            inventory.capture_head.as_deref(),
        )?;
        let (history, next_history) = store.document_history(
            &selection.path,
            inventory.capture_head.as_deref(),
            before,
            HISTORY,
        )?;
        let current = inventory.documents.get(&selection.path);
        let selected_is_observed = current.is_some_and(|p| p.receipt == receipt.id);
        let attempted = receipt
            .body
            .text
            .as_ref()
            .is_some_and(|t| matches!(t.kind, ExtractionKind::Binary { .. }));
        let preview = preview(&store, &receipt)?;
        if self.source_inventory()? != (state, inventory.clone()) {
            return Err(refused("source changed while reading its retained version"));
        }
        let managed = inventory.managed.contains_key(&selection.path);
        Ok(DocumentSource {
            state,
            selection,
            version: (&receipt).into(),
            observed_present: current.is_some() || managed,
            managed_current: managed,
            selected_is_observed,
            can_extract: state == SourceViewState::Ready
                && selected_is_observed
                && !attempted
                && matches!(receipt.body.format, SourceFormat::Pdf | SourceFormat::Docx),
            history: history.iter().map(Into::into).collect(),
            next_history,
            preview,
        })
    }
}

fn counted(number: usize, noun: &str) -> String {
    format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
}
fn preview(store: &Store, receipt: &Receipt) -> Result<Option<SourcePreview>, CoreError> {
    let Some(reference) = &receipt.body.text else {
        return Ok(None);
    };
    let mut result = SourcePreview {
        status: PresenceStatus::Ready,
        version: reference.version.clone(),
        extractor: String::new(),
        coverage: String::new(),
        notices: vec![],
        units: vec![],
        truncated: false,
        metadata_truncated: false,
    };
    let mut remaining = PREVIEW_BYTES;
    let mut add = |number, anchor: String, text: &str| {
        if result.units.len() == PREVIEW_UNITS || remaining == 0 {
            result.truncated = true;
            return;
        }
        let (prefix, cut) = crate::knowledge::preview::utf8_prefix(text, remaining);
        remaining -= prefix.len();
        result.truncated |= cut;
        let (anchor, cut) = crate::knowledge::preview::utf8_prefix(&anchor, 1024);
        result.metadata_truncated |= cut;
        result.units.push(SourcePreviewUnit {
            number,
            anchor: anchor.into(),
            text: prefix.into(),
        });
    };
    match reference.kind {
        ExtractionKind::Utf8 => {
            let source = store.load_text(&receipt.id, &reference.version)?;
            for unit in &source.units {
                let label = match unit.anchor {
                    UnitAnchor::Lines { first, last } => format!("Lines {first}–{last}"),
                    UnitAnchor::Timestamp {
                        start_ms,
                        end_ms,
                        line,
                    } => format!("{start_ms}–{end_ms} ms · line {line}"),
                };
                add(unit.line, label, &unit.text);
            }
            result.extractor = source.extractor;
            result.coverage = counted(source.units.len(), "retained text unit");
        }
        ExtractionKind::Binary { outcome } => {
            result.status = match outcome {
                crate::knowledge::extracted::ExtractionOutcome::Ready => PresenceStatus::Ready,
                crate::knowledge::extracted::ExtractionOutcome::Partial => PresenceStatus::Partial,
                crate::knowledge::extracted::ExtractionOutcome::ExtractionNeeded => {
                    PresenceStatus::ExtractionNeeded
                }
            };
            let source = store.load_extracted(&receipt.id, &reference.version)?;
            for unit in &source.units {
                let label = match &unit.anchor {
                    BinaryAnchor::PdfPage { page, segment } => {
                        format!("Page {page} · segment {segment}")
                    }
                    BinaryAnchor::DocxParagraph { part, paragraph } => {
                        format!("{part} · paragraph {paragraph}")
                    }
                };
                add(unit.number, label, &unit.text);
            }
            result.extractor = format!("{} {}", source.extractor.name, source.extractor.version);
            result.coverage = match source.coverage {
                ExtractionCoverage::Unknown => "No usable text layer extracted".into(),
                ExtractionCoverage::Pdf {
                    pages,
                    incomplete_pages,
                } => format!(
                    "{} · {}",
                    counted(pages as usize, "page"),
                    counted(incomplete_pages.len(), "incomplete page")
                ),
                ExtractionCoverage::Docx { parts, .. } => format!(
                    "{} · {}",
                    counted(parts.len(), "document part"),
                    counted(
                        parts.iter().filter(|p| !p.complete).count(),
                        "incomplete part"
                    )
                ),
            };
            result.metadata_truncated |= source.notices.len() > 16;
            for notice in source.notices.iter().take(16) {
                let (text, cut) = crate::knowledge::preview::utf8_prefix(notice, 1024);
                result.metadata_truncated |= cut;
                result.notices.push(text.into());
            }
        }
    }
    let (name, cut) = crate::knowledge::preview::utf8_prefix(&result.extractor, 1024);
    result.metadata_truncated |= cut;
    result.extractor = name.into();
    Ok(Some(result))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        init::{self, InitOptions},
        intake::{self, IntakeAnswers, IntakeDefaults},
    };
    use std::fs;
    fn initialized() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let intake = intake::resolve(
            &IntakeAnswers {
                purpose: Some("Retained source views".into()),
                users: vec!["Developer".into()],
                project_type: Some("cli".into()),
                ..Default::default()
            },
            &IntakeDefaults::for_folder("sources"),
        )
        .unwrap();
        init::init(root.path(), &intake, &InitOptions::default()).unwrap();
        fs::create_dir_all(root.path().join("docs/uploads/nested")).unwrap();
        root
    }
    fn ready(engine: &Engine) {
        *engine.inner.watch_health.lock().unwrap() = watch::Health::Ready;
    }
    fn selection(row: &SourceRow, inventory: &DocumentSources) -> SourceSelection {
        SourceSelection {
            path: row.path.clone(),
            receipt: row.receipt.clone(),
            inventory_head: inventory.inventory_head.clone(),
        }
    }
    #[test]
    fn inactive_queries_do_not_create_a_store_or_adopt_legacy_documents() {
        let root = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(root.path()).unwrap();
        let engine = Engine::open(root.path(), true).unwrap();
        let path = root.path().join(".qboot/knowledge");
        assert!(!path.exists());
        assert_eq!(
            engine.document_sources(None).unwrap().state,
            SourceViewState::Inactive
        );
        assert!(!path.exists());
        assert!(!engine.snapshot().document_tracking_enabled);
    }
    #[test]
    fn selected_history_is_retained_across_corrections_removals_and_read_only_reopen() {
        let root = initialized();
        let path = "docs/uploads/nested/source.txt";
        fs::write(root.path().join(path), "Original café.\n").unwrap();
        let engine = Engine::open(root.path(), false).unwrap();
        ready(&engine);
        let mut events = engine.subscribe();
        engine.refresh_document_inventory().unwrap();
        assert!(matches!(
            events.try_recv().unwrap(),
            Event::DocumentsChanged
        ));
        assert!(engine.snapshot().document_tracking_enabled);
        let list = engine.document_sources(None).unwrap();
        assert_eq!(list.state, SourceViewState::Ready);
        assert_eq!(list.rows.len(), 1);
        let first = selection(&list.rows[0], &list);
        let detail = engine.document_source(first.clone(), None).unwrap();
        assert!(detail.selected_is_observed);
        assert!(!detail.can_extract);
        assert_eq!(detail.preview.unwrap().units[0].text, "Original café.");
        fs::write(root.path().join(path), "Corrected café.\n").unwrap();
        engine.inner.knowledge_epoch.changed().unwrap();
        assert_eq!(
            engine.document_sources(None).unwrap().state,
            SourceViewState::Paused
        );
        engine.refresh_document_inventory().unwrap();
        assert!(engine.document_source(first.clone(), None).is_err());
        let list = engine.document_sources(None).unwrap();
        let second = selection(&list.rows[0], &list);
        assert_ne!(second.receipt, first.receipt);
        let old = SourceSelection {
            inventory_head: list.inventory_head.clone(),
            ..first
        };
        let detail = engine.document_source(old.clone(), None).unwrap();
        assert!(!detail.selected_is_observed);
        assert!(detail.observed_present);
        assert_eq!(detail.preview.unwrap().units[0].text, "Original café.");
        assert_eq!(detail.history.len(), 2);
        fs::remove_file(root.path().join(path)).unwrap();
        engine.inner.knowledge_epoch.changed().unwrap();
        engine.refresh_document_inventory().unwrap();
        let list = engine.document_sources(None).unwrap();
        assert!(!list.rows[0].observed_present);
        assert!(list.rows[0].status.is_none());
        let selected = SourceSelection {
            inventory_head: list.inventory_head.clone(),
            ..old
        };
        let detail = engine.document_source(selected.clone(), None).unwrap();
        assert!(!detail.observed_present);
        assert!(!detail.can_extract);
        let readonly = Engine::open(root.path(), true).unwrap();
        assert_eq!(
            readonly.document_sources(None).unwrap().state,
            SourceViewState::Retained
        );
        assert_eq!(
            readonly.document_source(selected, None).unwrap().state,
            SourceViewState::Retained
        );
        assert!(readonly.refresh_document_inventory().is_err());
    }
    #[test]
    fn preview_and_pages_are_bounded_and_capture_tails_are_not_observed_versions() {
        let root = initialized();
        let path = "docs/uploads/nested/000.txt";
        fs::write(root.path().join(path), "é".repeat(PREVIEW_BYTES)).unwrap();
        for i in 1..53 {
            fs::write(
                root.path().join(format!("docs/uploads/nested/{i:03}.txt")),
                "Source line\n",
            )
            .unwrap();
        }
        let engine = Engine::open(root.path(), false).unwrap();
        ready(&engine);
        engine.refresh_document_inventory().unwrap();
        let first = engine.document_sources(None).unwrap();
        assert_eq!(first.rows.len(), PAGE);
        let second = engine.document_sources(first.next.clone()).unwrap();
        assert_eq!(second.rows.len(), 3);
        assert!(second.next.is_none());
        let selection = selection(&first.rows[0], &first);
        let preview = engine
            .document_source(selection.clone(), None)
            .unwrap()
            .preview
            .unwrap();
        assert!(preview.truncated);
        assert!(!preview.metadata_truncated);
        assert_eq!(
            preview.units.iter().map(|u| u.text.len()).sum::<usize>(),
            PREVIEW_BYTES
        );
        assert_eq!(preview.units[0].text, "é".repeat(PREVIEW_BYTES / 2));
        let mut store = Store::open_write(root.path()).unwrap();
        let tail = store
            .capture_text(
                &crate::knowledge::TextSource::capture(
                    crate::knowledge::InputOrigin::Document { path: path.into() },
                    "Not published",
                    "2026-11-06T12:00:00Z",
                )
                .unwrap(),
            )
            .unwrap();
        drop(store);
        let detail = engine.document_source(selection.clone(), None).unwrap();
        assert_eq!(detail.history.len(), 1);
        assert!(
            engine
                .document_source(
                    SourceSelection {
                        receipt: tail.id,
                        ..selection
                    },
                    None
                )
                .is_err()
        );
        fs::write(root.path().join(path), "New source").unwrap();
        engine.inner.knowledge_epoch.changed().unwrap();
        engine.refresh_document_inventory().unwrap();
        assert!(engine.document_sources(first.next).is_err());
    }
    #[test]
    fn restoring_registered_bytes_preserves_history_without_claiming_the_file_was_removed() {
        let root = initialized();
        let path = "docs/intake.md";
        let original = fs::read(root.path().join(path)).unwrap();
        let engine = Engine::open(root.path(), false).unwrap();
        ready(&engine);
        engine.refresh_document_inventory().unwrap();
        fs::write(
            root.path().join(path),
            "Outside edit of the registered intake.\n",
        )
        .unwrap();
        engine.inner.knowledge_epoch.changed().unwrap();
        engine.refresh_document_inventory().unwrap();
        let edited = engine.document_sources(None).unwrap();
        let row = edited.rows.iter().find(|r| r.path == path).unwrap();
        assert!(row.managed_edit);
        let old = row.receipt.clone();
        fs::write(root.path().join(path), &original).unwrap();
        engine.inner.knowledge_epoch.changed().unwrap();
        engine.refresh_document_inventory().unwrap();
        let restored = engine.document_sources(None).unwrap();
        let row = restored.rows.iter().find(|r| r.path == path).unwrap();
        assert!(
            row.observed_present,
            "the registered file exists in the restored observation"
        );
        assert!(row.managed_current);
        let detail = engine
            .document_source(
                SourceSelection {
                    path: path.into(),
                    receipt: old,
                    inventory_head: restored.inventory_head,
                },
                None,
            )
            .unwrap();
        assert!(detail.observed_present);
        assert!(!detail.selected_is_observed);
        assert!(!detail.can_extract);
        assert!(detail.managed_current);
        assert!(engine.document_source_path(path).is_err());
        assert_eq!(fs::read(root.path().join(path)).unwrap(), original);
    }

    #[test]
    fn corrupt_checkpoint_is_paused_without_read_side_repair() {
        let root = initialized();
        let engine = Engine::open(root.path(), false).unwrap();
        ready(&engine);
        engine.refresh_document_inventory().unwrap();
        let path = root.path().join(crate::knowledge::store::checkpoint::PATH);
        fs::write(&path, b"broken anchor").unwrap();
        assert_eq!(
            engine.document_sources(None).unwrap().state,
            SourceViewState::Paused
        );
        assert_eq!(fs::read(path).unwrap(), b"broken anchor");
    }
}
