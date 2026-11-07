//! Presence is a separate commit point from retaining source evidence. Engine
//! integration must supply trusted ownership and raw watcher generations.
use super::*;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchStamp {
    session: String,
    generation: u64,
}

pub struct WatchEpoch {
    session: String,
    generation: Mutex<Option<u64>>,
}
impl Default for WatchEpoch {
    fn default() -> Self {
        Self {
            session: format!("knowledge-watch-{}", qboot_model::CallId::new().0),
            generation: Mutex::new(Some(0)),
        }
    }
}
impl WatchEpoch {
    pub fn stamp(&self) -> Result<WatchStamp, CoreError> {
        let generation = (*self
            .generation
            .lock()
            .map_err(|_| error("watch generation is poisoned"))?)
        .ok_or_else(|| error("watch generation is exhausted"))?;
        Ok(WatchStamp {
            session: self.session.clone(),
            generation,
        })
    }
    pub fn require_unchanged(&self, stamp: &WatchStamp) -> Result<(), CoreError> {
        if self.stamp()? != *stamp {
            return Err(error(
                "watch observation changed; revalidate sources before acceptance",
            ));
        }
        Ok(())
    }

    /// Called at the raw relevant event/overflow boundary, before debounce.
    pub fn changed(&self) -> Result<(), CoreError> {
        let mut value = self
            .generation
            .lock()
            .map_err(|_| error("watch generation is poisoned"))?;
        *value = value.and_then(|n| n.checked_add(1));
        if value.is_none() {
            return Err(error("watch generation is exhausted"));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PresenceStatus {
    Ready,
    Partial,
    ExtractionNeeded,
    Unsupported,
    InvalidText,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentPresence {
    pub receipt: String,
    pub source_id: String,
    pub sha256: String,
    pub format: SourceFormat,
    pub status: PresenceStatus,
    pub problem: Option<String>,
    pub managed_edit: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub head: Option<String>,
    pub sequence: u64,
    pub capture_head: Option<String>,
    pub ownership_sha256: Option<String>,
    pub watch_session: Option<String>,
    pub generation: Option<u64>,
    pub observed_at: Option<String>,
    pub documents: BTreeMap<String, DocumentPresence>,
    pub managed: BTreeMap<String, String>,
}

pub(super) const EVENT_LIMIT: usize = 4 * 1024 * 1024;
pub(super) const REPLAY_LIMIT: usize = 64 * 1024 * 1024;
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeBody {
    version: u32,
    sequence: u64,
    previous: Option<String>,
    capture_head: Option<String>,
    ownership_sha256: String,
    session: String,
    generation: u64,
    observed_at: String,
    upserts: BTreeMap<String, DocumentPresence>,
    removed: BTreeMap<String, String>,
    managed: BTreeMap<String, String>,
    inventory_sha256: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    id: String,
    body: ChangeBody,
}
fn inventory_hash(
    documents: &BTreeMap<String, DocumentPresence>,
    managed: &BTreeMap<String, String>,
) -> Result<String, CoreError> {
    Ok(json_hash(&(documents, managed))?)
}
fn document_path(path: &str) -> bool {
    InputOrigin::Document { path: path.into() }.valid()
}
fn observed(scan: &crate::knowledge::scan::Scan) -> BTreeMap<String, (String, bool)> {
    scan.files
        .iter()
        .map(|f| (f.path.clone(), (f.sha256.clone(), f.managed_edit)))
        .collect()
}
impl Store {
    fn presence_directory(&self, create: bool) -> Result<Option<Directory>, CoreError> {
        if create {
            return self.base.child("presence", true).map(Some);
        }
        match openat(
            &self.base.0,
            "presence",
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => Ok(Some(Directory::new(fd))),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(e) => Err(io(e)),
        }
    }
    fn validate_presence(
        &self,
        path: &str,
        entry: &DocumentPresence,
        prefix: usize,
        receipts: &BTreeMap<&str, (usize, &Receipt)>,
    ) -> Result<(), CoreError> {
        let (_, receipt) = receipts
            .get(entry.receipt.as_str())
            .filter(|(n, _)| *n < prefix)
            .ok_or_else(|| error("presence references a missing or later capture receipt"))?;
        let binary_status = receipt.body.text.as_ref().and_then(|t| match t.kind {
            ExtractionKind::Utf8 => None,
            ExtractionKind::Binary { outcome } => Some(match outcome {
                super::super::extracted::ExtractionOutcome::Ready => PresenceStatus::Ready,
                super::super::extracted::ExtractionOutcome::Partial => PresenceStatus::Partial,
                super::super::extracted::ExtractionOutcome::ExtractionNeeded => {
                    PresenceStatus::ExtractionNeeded
                }
            }),
        });
        if receipt.body.origin != (InputOrigin::Document { path: path.into() })
            || receipt.body.source_id != entry.source_id
            || receipt.body.original_sha256 != entry.sha256
            || receipt.body.format != entry.format
            || binary_status.as_ref().is_some_and(|s| s != &entry.status)
            || (entry.status == PresenceStatus::Partial && binary_status.is_none())
            || (entry.status == PresenceStatus::Ready
                && binary_status.is_none()
                && (receipt.body.text.is_none()
                    || !matches!(
                        entry.format,
                        SourceFormat::Markdown | SourceFormat::Text | SourceFormat::Transcript
                    )))
            || entry.problem.as_ref().is_some_and(|p| p.len() > 2048)
            || (entry.status == PresenceStatus::InvalidText
                && entry.problem.as_ref().is_none_or(|p| p.is_empty()))
        {
            return Err(error("document presence differs from its capture receipt"));
        }
        Ok(())
    }
    /// Recorded snapshot, not a query of today's filesystem. Acceptance must
    /// independently revalidate its source receipt/head and current document bytes.
    pub fn inventory(&self, expected_head: Option<&str>) -> Result<Inventory, CoreError> {
        if self.poisoned {
            return Err(error(
                "presence publication was interrupted; reopen before using its inventory",
            ));
        }
        let Some(dir) = self.presence_directory(false)? else {
            if expected_head.is_some() {
                return Err(error("expected presence history is missing"));
            }
            return Ok(Inventory::default());
        };
        let receipts: BTreeMap<_, _> = self
            .history
            .iter()
            .enumerate()
            .map(|(n, r)| (r.id.as_str(), (n, r)))
            .collect();
        let mut state = Inventory::default();
        let mut bytes = 0usize;
        let mut previous_prefix = 0usize;
        let mut latest = BTreeMap::new();
        let names = dir.names()?;
        if names.len() > self.presence_receipt_limit.min(MAX_RECEIPTS) {
            return Err(error("presence history exceeds its event budget"));
        }
        for name in names {
            let raw = dir.read(
                &name,
                self.presence_event_limit.min(EVENT_LIMIT).min(
                    self.presence_replay_limit
                        .min(REPLAY_LIMIT)
                        .saturating_sub(bytes),
                ),
            )?;
            bytes = bytes.saturating_add(raw.len());
            if bytes > self.presence_replay_limit.min(REPLAY_LIMIT) {
                return Err(error("presence history exceeds its replay budget"));
            }
            let change: Change = serde_json::from_slice(&raw).map_err(io)?;
            let body = &change.body;
            if change.id != json_hash(body)?
                || name != format!("{:020}-{}.json", body.sequence, change.id)
                || body.version != 1
                || body.sequence != state.sequence + 1
                || body.previous != state.head
                || !digest(&body.ownership_sha256)
                || body.session.is_empty()
                || body.session.len() > 128
                || !body
                    .session
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || body.observed_at.len() > 64
                || OffsetDateTime::parse(&body.observed_at, &Rfc3339).is_err()
                || (state.watch_session.as_ref() == Some(&body.session)
                    && state.generation.is_none_or(|n| n > body.generation))
                || body.upserts.keys().any(|p| body.removed.contains_key(p))
                || body.managed.keys().any(|p| !document_path(p))
                || body.managed.values().any(|h| !digest(h))
            {
                return Err(error(
                    "presence history has an invalid header, gap, fork or fingerprint",
                ));
            }
            let prefix = match &body.capture_head {
                Some(head) => receipts
                    .get(head.as_str())
                    .map(|(n, _)| n + 1)
                    .ok_or_else(|| error("presence capture-journal prefix is missing"))?,
                None => 0,
            };
            if prefix < previous_prefix {
                return Err(error("presence history moved its capture prefix backwards"));
            }
            for receipt in &self.history[previous_prefix..prefix] {
                latest.insert(receipt.body.source_id.as_str(), receipt.id.as_str());
            }
            for (path, previous) in &body.removed {
                if state
                    .documents
                    .get(path)
                    .is_none_or(|d| &d.receipt != previous)
                {
                    return Err(error("removal differs from the previously present receipt"));
                }
                state.documents.remove(path);
            }
            for (path, entry) in &body.upserts {
                self.validate_presence(path, entry, prefix, &receipts)?;
                state.documents.insert(path.clone(), entry.clone());
            }
            if state.documents.values().any(|entry| {
                latest.get(entry.source_id.as_str()).copied() != Some(entry.receipt.as_str())
            }) {
                return Err(error(
                    "presence revived a superseded source receipt within its capture prefix",
                ));
            }
            if state.documents.len() + body.managed.len() > super::super::MAX_CURRENT_SOURCES
                || state.documents.keys().any(|p| body.managed.contains_key(p))
                || body.inventory_sha256 != inventory_hash(&state.documents, &body.managed)?
            {
                return Err(error(
                    "presence inventory has an invalid population or digest",
                ));
            }
            state.head = Some(change.id);
            state.sequence = body.sequence;
            state.capture_head = body.capture_head.clone();
            state.ownership_sha256 = Some(body.ownership_sha256.clone());
            state.watch_session = Some(body.session.clone());
            state.generation = Some(body.generation);
            state.observed_at = Some(body.observed_at.clone());
            state.managed = body.managed.clone();
            previous_prefix = prefix;
        }
        if expected_head.is_some_and(|h| state.head.as_deref() != Some(h)) {
            return Err(error("presence history differs from its expected head"));
        }
        Ok(state)
    }
    /// The caller supplies engine-derived ownership, never source-file markers.
    /// WatchEpoch must receive raw relevant events/overflows before debounce.
    /// This observation fence is not an atomic filesystem snapshot.
    pub fn refresh_documents(
        &mut self,
        owned: &BTreeMap<String, String>,
        epoch: &WatchEpoch,
        limits: &crate::knowledge::scan::Limits,
        at: &str,
    ) -> Result<Inventory, CoreError> {
        self.refresh_documents_with(owned, epoch, limits, at, || Ok(()))
    }
    /// Across reopening, an external anchor is required to detect tail loss.
    /// Here None explicitly means that no presence commit should exist yet.
    pub fn refresh_documents_at(
        &mut self,
        expected_presence_head: Option<&str>,
        owned: &BTreeMap<String, String>,
        epoch: &WatchEpoch,
        limits: &crate::knowledge::scan::Limits,
        at: &str,
    ) -> Result<Inventory, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        let anchored = self.inventory(expected_presence_head)?;
        if anchored.head.as_deref() != expected_presence_head {
            return Err(error(
                "presence history differs from the expected empty head",
            ));
        }
        self.refresh_documents(owned, epoch, limits, at)
    }
    fn refresh_documents_with(
        &mut self,
        owned: &BTreeMap<String, String>,
        epoch: &WatchEpoch,
        limits: &crate::knowledge::scan::Limits,
        at: &str,
        before_commit: impl FnOnce() -> Result<(), CoreError>,
    ) -> Result<Inventory, CoreError> {
        self.refresh_documents_with_intent(
            owned,
            epoch,
            limits,
            at,
            before_commit,
            |_, _, _| Ok(()),
        )
    }
    pub(super) fn refresh_documents_with_intent(
        &mut self,
        owned: &BTreeMap<String, String>,
        epoch: &WatchEpoch,
        limits: &crate::knowledge::scan::Limits,
        at: &str,
        before_commit: impl FnOnce() -> Result<(), CoreError>,
        before_publish: impl FnOnce(&Inventory, &Inventory, usize) -> Result<(), CoreError>,
    ) -> Result<Inventory, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        if self.poisoned {
            return Err(error(
                "source publication was interrupted; reopen before reconciling",
            ));
        }
        if owned.len() > super::super::MAX_CURRENT_SOURCES
            || owned.iter().any(|(p, h)| !document_path(p) || !digest(h))
            || at.len() > 64
            || OffsetDateTime::parse(at, &Rfc3339).is_err()
        {
            return Err(error("invalid ownership snapshot or observation time"));
        }
        let ceiling = crate::knowledge::scan::Limits::default();
        let bounded = crate::knowledge::scan::Limits {
            max_entries: limits.max_entries.min(ceiling.max_entries),
            max_depth: limits.max_depth.min(ceiling.max_depth),
            max_file_bytes: limits.max_file_bytes.min(ceiling.max_file_bytes),
            max_total_bytes: limits.max_total_bytes.min(ceiling.max_total_bytes),
        };
        let limits = &bounded;
        let start = (*epoch
            .generation
            .lock()
            .map_err(|_| error("watch generation is poisoned"))?)
        .ok_or_else(|| error("watch generation is exhausted"))?;
        let previous = self.inventory(self.presence_head.as_deref())?;
        if previous.head != self.presence_head {
            return Err(error(
                "presence predecessor changed since the store was opened",
            ));
        }
        let scan = crate::knowledge::scan::scan_at(&self.root.0, limits, owned);
        if !scan.complete || !scan.problems.is_empty() {
            return Err(error(
                "document scan is incomplete; the live inventory was preserved",
            ));
        }
        if scan.files.len() + scan.managed_paths.len() > super::super::MAX_CURRENT_SOURCES {
            return Err(error("document inventory exceeds its source budget"));
        }
        let mut batch = self.capture_batch()?;
        let mut documents = BTreeMap::new();
        for source in &scan.files {
            let origin = InputOrigin::Document {
                path: source.path.clone(),
            };
            let source_id = json_hash(&origin)?;
            let received_at = batch.received_at(&source_id, source, at);
            let mut problem = None;
            let (receipt, status) = match source.format {
                SourceFormat::Markdown | SourceFormat::Text | SourceFormat::Transcript => {
                    let extracted = std::str::from_utf8(&source.original)
                        .map_err(|e| e.to_string())
                        .and_then(|text| {
                            if source.format == SourceFormat::Transcript {
                                let format = if source.path.to_ascii_lowercase().ends_with(".srt") {
                                    super::super::transcript::Format::Srt
                                } else {
                                    super::super::transcript::Format::Vtt
                                };
                                TextSource::capture_transcript(
                                    origin.clone(),
                                    text,
                                    &received_at,
                                    format,
                                )
                                .map_err(|e| e.to_string())
                            } else {
                                TextSource::capture(origin.clone(), text, &received_at)
                                    .map_err(|e| e.to_string())
                            }
                        });
                    match extracted {
                        Ok(text) => (batch.capture_text(&text)?, PresenceStatus::Ready),
                        Err(message) => {
                            problem = Some(message.chars().take(512).collect());
                            (
                                batch.capture_document(source, at)?,
                                PresenceStatus::InvalidText,
                            )
                        }
                    }
                }
                SourceFormat::Pdf | SourceFormat::Docx => {
                    let receipt = batch.capture_document(source, at)?;
                    let status =
                        receipt
                            .body
                            .text
                            .as_ref()
                            .map_or(PresenceStatus::ExtractionNeeded, |t| {
                                match t.kind {
                            ExtractionKind::Utf8 => PresenceStatus::ExtractionNeeded,
                            ExtractionKind::Binary { outcome } => match outcome {
                                super::super::extracted::ExtractionOutcome::Ready => {
                                    PresenceStatus::Ready
                                }
                                super::super::extracted::ExtractionOutcome::Partial => {
                                    PresenceStatus::Partial
                                }
                                super::super::extracted::ExtractionOutcome::ExtractionNeeded => {
                                    PresenceStatus::ExtractionNeeded
                                }
                            },
                        }
                            });
                    (receipt, status)
                }
                SourceFormat::ExtractionNeeded => (
                    batch.capture_document(source, at)?,
                    PresenceStatus::ExtractionNeeded,
                ),
                SourceFormat::Unsupported => (
                    batch.capture_document(source, at)?,
                    PresenceStatus::Unsupported,
                ),
            };
            documents.insert(
                source.path.clone(),
                DocumentPresence {
                    receipt: receipt.id,
                    source_id: receipt.body.source_id,
                    sha256: source.sha256.clone(),
                    format: source.format,
                    status,
                    problem,
                    managed_edit: source.managed_edit,
                },
            );
        }
        before_commit()?;
        let confirmed = batch.scan(limits, owned);
        if !confirmed.complete
            || !confirmed.problems.is_empty()
            || observed(&confirmed) != observed(&scan)
            || confirmed.managed_paths != scan.managed_paths
        {
            return Err(error(
                "document observations changed; retry without changing the live inventory",
            ));
        }
        let _fence = epoch
            .generation
            .lock()
            .map_err(|_| error("watch generation is poisoned"))?;
        if *_fence != Some(start) {
            return Err(error(
                "watch generation changed; live inventory was preserved",
            ));
        }
        // Full validation bounds the batch before any returned live inventory.
        // Per-document calls verify their touched records and current tip.
        batch.finish()?;
        if self.inventory(previous.head.as_deref())? != previous {
            return Err(error("presence predecessor changed during reconciliation"));
        }
        let ownership_sha256 = json_hash(owned)?;
        if previous.documents == documents
            && previous.managed == scan.managed_paths
            && previous.ownership_sha256.as_ref() == Some(&ownership_sha256)
        {
            return Ok(previous);
        }
        let upserts = documents
            .iter()
            .filter(|(p, d)| previous.documents.get(*p) != Some(*d))
            .map(|(p, d)| (p.clone(), d.clone()))
            .collect();
        let removed = previous
            .documents
            .iter()
            .filter(|(p, _)| !documents.contains_key(*p))
            .map(|(p, d)| (p.clone(), d.receipt.clone()))
            .collect();
        let body = ChangeBody {
            version: 1,
            sequence: previous
                .sequence
                .checked_add(1)
                .ok_or_else(|| error("presence sequence is exhausted"))?,
            previous: previous.head.clone(),
            capture_head: self.head().map(str::to_owned),
            ownership_sha256,
            session: epoch.session.clone(),
            generation: start,
            observed_at: at.into(),
            upserts,
            removed,
            managed: scan.managed_paths.clone(),
            inventory_sha256: inventory_hash(&documents, &scan.managed_paths)?,
        };
        let change = Change {
            id: json_hash(&body)?,
            body,
        };
        let encoded = serde_json::to_vec(&change).map_err(io)?;
        let directory = self
            .presence_directory(true)?
            .ok_or_else(|| error("presence directory is missing"))?;
        let names = directory.names()?;
        let mut projected = encoded.len();
        for name in &names {
            projected = projected.saturating_add(directory.read(name, EVENT_LIMIT)?.len());
            if projected > self.presence_replay_limit.min(REPLAY_LIMIT) {
                return Err(error("presence history would exceed its replay budget"));
            }
        }
        if names.len() >= self.presence_receipt_limit.min(MAX_RECEIPTS)
            || encoded.len() > self.presence_event_limit.min(EVENT_LIMIT)
            || projected > self.presence_replay_limit.min(REPLAY_LIMIT)
        {
            return Err(error("presence event exceeds its journal admission budget"));
        }
        let name = format!("{:020}-{}.json", change.body.sequence, change.id);
        let expected = Inventory {
            head: Some(change.id.clone()),
            sequence: change.body.sequence,
            capture_head: change.body.capture_head.clone(),
            ownership_sha256: Some(change.body.ownership_sha256.clone()),
            watch_session: Some(change.body.session.clone()),
            generation: Some(change.body.generation),
            observed_at: Some(change.body.observed_at.clone()),
            documents,
            managed: scan.managed_paths,
        };
        before_publish(&previous, &expected, self.history.len())?;
        #[cfg(test)]
        if let Some(fault) = self.presence_fault.take() {
            directory.1.set(Some(fault));
        }
        if let Err(e) = directory.publish(&name, &encoded) {
            self.poisoned = true;
            return Err(e);
        }
        match self.inventory(expected.head.as_deref()) {
            Ok(actual) if actual == expected => {
                self.presence_head = actual.head.clone();
                Ok(actual)
            }
            Ok(_) => {
                self.poisoned = true;
                Err(error(
                    "committed presence differs from its recorded inventory",
                ))
            }
            Err(e) => {
                self.poisoned = true;
                Err(e)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::fs;
    const AT: &str = "2026-11-05T21:00:00Z";
    fn project() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("docs/notes.txt"), "First version.").unwrap();
        root
    }
    #[test]
    fn changed_watch_generation_retains_captures_but_never_commits_stale_liveness() {
        let root = project();
        let epoch = WatchEpoch::default();
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        let capture_head = store.head().map(str::to_owned);
        fs::write(root.path().join("docs/notes.txt"), "Second version.").unwrap();
        let result =
            store.refresh_documents_with(&BTreeMap::new(), &epoch, &Limits::default(), AT, || {
                epoch.changed()
            });
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("generation changed")
        );
        assert_ne!(store.head(), capture_head.as_deref());
        assert_eq!(store.inventory(first.head.as_deref()).unwrap(), first);
        let capture_head = store.head().map(str::to_owned);
        let retried = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        assert_ne!(retried.head, first.head);
        assert_eq!(
            store.head(),
            capture_head.as_deref(),
            "retry reuses previously retained captures"
        );
        assert_eq!(
            store
                .load_original(&first.documents["docs/notes.txt"].sha256)
                .unwrap(),
            b"First version."
        );
    }
    #[test]
    fn unreported_changes_and_incomplete_confirmation_cannot_remove_known_sources() {
        for incomplete in [false, true] {
            let root = project();
            let epoch = WatchEpoch::default();
            let mut store = Store::open_write(root.path()).unwrap();
            let first = store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap();
            fs::remove_file(root.path().join("docs/notes.txt")).unwrap();
            let result = store.refresh_documents_with(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                AT,
                || {
                    if incomplete {
                        std::os::unix::fs::symlink("notes.txt", root.path().join("docs/link.txt"))
                            .unwrap();
                    } else {
                        fs::write(
                            root.path().join("docs/notes.txt"),
                            "Recreated before commit.",
                        )
                        .unwrap();
                    }
                    Ok(())
                },
            );
            assert!(result.is_err());
            assert_eq!(store.inventory(first.head.as_deref()).unwrap(), first);
        }
    }
    #[test]
    fn interrupted_presence_publication_requires_reopen_and_replays_exactly_once() {
        for fault in [
            PublishFault::AfterLink,
            PublishFault::AfterSync,
            PublishFault::Cleanup,
        ] {
            let root = project();
            let epoch = WatchEpoch::default();
            let mut store = Store::open_write(root.path()).unwrap();
            store.presence_fault = Some(fault);
            assert!(
                store
                    .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                    .is_err()
            );
            assert!(store.inventory(None).is_err());
            assert!(
                store
                    .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                    .is_err()
            );
            drop(store);
            let mut reopened = Store::open_write(root.path()).unwrap();
            let recovered = reopened.inventory(None).unwrap();
            assert_eq!(recovered.sequence, 1);
            assert_eq!(recovered.documents.len(), 1);
            let captures = reopened.head().map(str::to_owned);
            let repeated = reopened
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap();
            assert_eq!(repeated, recovered);
            assert_eq!(reopened.head(), captures.as_deref());
        }
    }
    #[test]
    fn rehashed_foreign_receipts_and_impossible_removals_are_refused() {
        for foreign in [false, true] {
            let root = project();
            let epoch = WatchEpoch::default();
            let mut store = Store::open_write(root.path()).unwrap();
            let source = TextSource::capture(
                InputOrigin::Information {
                    input_id: "INPUT-foreign".into(),
                },
                "Foreign source.",
                AT,
            )
            .unwrap();
            let foreign_receipt = store.capture_text(&source).unwrap();
            let first = store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap();
            let dir = store.presence_directory(false).unwrap().unwrap();
            let original_name = dir.names().unwrap().pop().unwrap();
            let mut change: Change =
                serde_json::from_slice(&dir.read(&original_name, EVENT_LIMIT).unwrap()).unwrap();
            if foreign {
                let entry = change.body.upserts.get_mut("docs/notes.txt").unwrap();
                entry.receipt = foreign_receipt.id;
                entry.source_id = foreign_receipt.body.source_id;
                entry.sha256 = foreign_receipt.body.original_sha256;
                change.body.inventory_sha256 =
                    inventory_hash(&change.body.upserts, &change.body.managed).unwrap();
            } else {
                change
                    .body
                    .removed
                    .insert("docs/never-present.txt".into(), "unobserved receipt".into());
            }
            change.id = json_hash(&change.body).unwrap();
            let new_name = format!("{:020}-{}.json", change.body.sequence, change.id);
            fs::remove_file(
                root.path()
                    .join(".qboot/knowledge/presence")
                    .join(original_name),
            )
            .unwrap();
            fs::write(
                root.path().join(".qboot/knowledge/presence").join(new_name),
                serde_json::to_vec(&change).unwrap(),
            )
            .unwrap();
            assert!(store.inventory(first.head.as_deref()).is_err());
            assert!(
                store.inventory(None).is_err(),
                "recomputing an integrity hash cannot grant capture/removal authority"
            );
        }
    }
    #[test]
    fn missing_tail_is_detected_with_an_expected_head_and_generation_exhaustion_stops() {
        let root = project();
        let epoch = WatchEpoch::default();
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        fs::remove_file(root.path().join("docs/notes.txt")).unwrap();
        let second = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        let dir = store.presence_directory(false).unwrap().unwrap();
        let last = dir.names().unwrap().pop().unwrap();
        fs::remove_file(root.path().join(".qboot/knowledge/presence").join(last)).unwrap();
        assert!(store.inventory(second.head.as_deref()).is_err());
        assert_eq!(store.inventory(first.head.as_deref()).unwrap(), first);
        *epoch.generation.lock().unwrap() = Some(u64::MAX);
        assert!(epoch.changed().is_err());
        assert!(epoch.changed().is_err());
        assert!(
            store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .is_err()
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod admission_tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::fs;
    const AT: &str = "2026-11-05T21:00:00Z";
    #[test]
    fn journal_admission_is_bounded_and_capacity_does_not_break_idempotence() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("docs/a.txt"), "First version.").unwrap();
        let epoch = WatchEpoch::default();
        let mut store = Store::open_write(root.path()).unwrap();
        store.presence_event_limit = 32;
        assert!(
            store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .is_err()
        );
        assert_eq!(store.inventory(None).unwrap(), Inventory::default());
        let capture = store.head().map(str::to_owned);
        store.presence_event_limit = EVENT_LIMIT;
        store.presence_receipt_limit = 1;
        let first = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        assert_eq!(store.head(), capture.as_deref());
        assert_eq!(
            store.history.len(),
            1,
            "valid synchronous text extraction needs one capture receipt"
        );
        assert_eq!(
            store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap(),
            first
        );
        fs::write(root.path().join("docs/a.txt"), "Second version.").unwrap();
        epoch.changed().unwrap();
        assert!(
            store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .is_err()
        );
        assert_eq!(store.inventory(first.head.as_deref()).unwrap(), first);
        store.presence_receipt_limit = MAX_RECEIPTS;
        let second = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        assert_eq!(second.sequence, 2);
        store.presence_replay_limit = 32;
        assert!(store.inventory(second.head.as_deref()).is_err());
    }
    #[test]
    fn ownership_version_changes_are_recorded_and_observation_stamps_cannot_cross_epochs() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let epoch = WatchEpoch::default();
        let stamp = epoch.stamp().unwrap();
        let first = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        assert!(first.documents.is_empty());
        let owned = BTreeMap::from([(
            "docs/not-yet-present.md".into(),
            sha256_hex(b"registered expected bytes"),
        )]);
        let changed = store
            .refresh_documents(&owned, &epoch, &Limits::default(), AT)
            .unwrap();
        assert_ne!(first.head, changed.head);
        assert_ne!(first.ownership_sha256, changed.ownership_sha256);
        epoch.require_unchanged(&stamp).unwrap();
        epoch.changed().unwrap();
        assert!(epoch.require_unchanged(&stamp).is_err());
        assert!(WatchEpoch::default().require_unchanged(&stamp).is_err());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod supersession_tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::fs;
    #[test]
    fn rehashing_cannot_revive_a_superseded_capture_inside_the_recorded_prefix() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        let path = root.path().join("docs/notes.txt");
        fs::write(&path, "First version.").unwrap();
        let epoch = WatchEpoch::default();
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                "2026-11-05T21:00:00Z",
            )
            .unwrap();
        fs::write(path, "Second version.").unwrap();
        epoch.changed().unwrap();
        store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                "2026-11-05T21:01:00Z",
            )
            .unwrap();
        let dir = store.presence_directory(false).unwrap().unwrap();
        let name = dir.names().unwrap().pop().unwrap();
        let mut change: Change =
            serde_json::from_slice(&dir.read(&name, EVENT_LIMIT).unwrap()).unwrap();
        change.body.upserts.insert(
            "docs/notes.txt".into(),
            first.documents["docs/notes.txt"].clone(),
        );
        change.body.inventory_sha256 =
            inventory_hash(&change.body.upserts, &change.body.managed).unwrap();
        change.id = json_hash(&change.body).unwrap();
        fs::remove_file(root.path().join(".qboot/knowledge/presence").join(name)).unwrap();
        fs::write(
            root.path()
                .join(".qboot/knowledge/presence")
                .join(format!("{:020}-{}.json", change.body.sequence, change.id)),
            serde_json::to_vec(&change).unwrap(),
        )
        .unwrap();
        assert!(
            store.inventory(None).is_err(),
            "the full recorded capture prefix already superseded this exact source receipt"
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod predecessor_tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::fs;
    #[test]
    fn refresh_cannot_adopt_a_truncated_presence_tail_as_a_new_baseline() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        let path = root.path().join("docs/notes.txt");
        fs::write(&path, "First version.").unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let epoch = WatchEpoch::default();
        store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                "2026-11-05T21:00:00Z",
            )
            .unwrap();
        fs::write(path, "Second version.").unwrap();
        epoch.changed().unwrap();
        let second = store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                "2026-11-05T21:01:00Z",
            )
            .unwrap();
        let dir = store.presence_directory(false).unwrap().unwrap();
        let names = dir.names().unwrap();
        let tail = names.last().unwrap();
        fs::remove_file(root.path().join(".qboot/knowledge/presence").join(tail)).unwrap();
        assert!(store.inventory(second.head.as_deref()).is_err());
        assert!(
            store
                .refresh_documents(
                    &BTreeMap::new(),
                    &epoch,
                    &Limits::default(),
                    "2026-11-05T21:02:00Z"
                )
                .is_err(),
            "a known lost presence tail cannot be silently replaced by a newly observed branch"
        );
        assert_eq!(dir.names().unwrap().len(), 1);
        drop(store);
        let mut reopened = Store::open_write(root.path()).unwrap();
        assert!(
            reopened
                .refresh_documents_at(
                    second.head.as_deref(),
                    &BTreeMap::new(),
                    &epoch,
                    &Limits::default(),
                    "2026-11-05T21:02:00Z"
                )
                .is_err(),
            "a caller-supplied anchor also rejects tail loss across reopening"
        );
        assert!(
            reopened
                .refresh_documents_at(
                    None,
                    &BTreeMap::new(),
                    &epoch,
                    &Limits::default(),
                    "2026-11-05T21:02:00Z"
                )
                .is_err(),
            "an explicit empty anchor cannot adopt an existing history"
        );
        assert_eq!(dir.names().unwrap().len(), 1);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prefix_advance_tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::fs;
    #[test]
    fn advancing_a_capture_prefix_also_revalidates_entries_not_in_the_delta() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("docs/a.txt"), "First A.").unwrap();
        let epoch = WatchEpoch::default();
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                "2026-11-05T21:00:00Z",
            )
            .unwrap();
        fs::write(root.path().join("docs/a.txt"), "Second A.").unwrap();
        fs::write(root.path().join("docs/b.txt"), "New B.").unwrap();
        epoch.changed().unwrap();
        store
            .refresh_documents(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                "2026-11-05T21:01:00Z",
            )
            .unwrap();
        let dir = store.presence_directory(false).unwrap().unwrap();
        let name = dir.names().unwrap().pop().unwrap();
        let mut change: Change =
            serde_json::from_slice(&dir.read(&name, EVENT_LIMIT).unwrap()).unwrap();
        change.body.upserts.remove("docs/a.txt");
        let mut documents = first.documents;
        documents.extend(change.body.upserts.clone());
        change.body.inventory_sha256 = inventory_hash(&documents, &change.body.managed).unwrap();
        change.id = json_hash(&change.body).unwrap();
        fs::remove_file(root.path().join(".qboot/knowledge/presence").join(name)).unwrap();
        fs::write(
            root.path()
                .join(".qboot/knowledge/presence")
                .join(format!("{:020}-{}.json", change.body.sequence, change.id)),
            serde_json::to_vec(&change).unwrap(),
        )
        .unwrap();
        assert!(store.inventory(None).is_err());
    }
    #[test]
    fn a_damaged_presence_index_does_not_erase_access_to_retained_evidence() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("docs/a.txt"), "Retain the original.").unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let inventory = store
            .refresh_documents(
                &BTreeMap::new(),
                &WatchEpoch::default(),
                &Limits::default(),
                "2026-11-05T21:00:00Z",
            )
            .unwrap();
        let name = store
            .presence_directory(false)
            .unwrap()
            .unwrap()
            .names()
            .unwrap()
            .pop()
            .unwrap();
        fs::write(
            root.path().join(".qboot/knowledge/presence").join(name),
            b"damaged",
        )
        .unwrap();
        drop(store);
        assert!(Store::open_write(root.path()).is_err());
        let audit = Store::open_read(root.path()).unwrap();
        assert_eq!(
            audit
                .load_original(&inventory.documents["docs/a.txt"].sha256)
                .unwrap(),
            b"Retain the original."
        );
        assert!(audit.inventory(inventory.head.as_deref()).is_err());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod batch_tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::fs;
    const AT: &str = "2026-11-05T21:00:00Z";
    #[test]
    fn an_unchanged_refresh_validates_history_twice_not_once_per_document() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        for n in 0..32 {
            let text = TextSource::capture(
                InputOrigin::Information {
                    input_id: format!("INPUT-{n:03}"),
                },
                &format!("Retained evidence {n}. {}", "x".repeat(4096)),
                AT,
            )
            .unwrap();
            store.capture_text(&text).unwrap();
        }
        for n in 0..16 {
            fs::write(
                root.path().join(format!("docs/{n:03}.txt")),
                format!("Document {n}."),
            )
            .unwrap();
        }
        let epoch = WatchEpoch::default();
        store.prefix_checks.set(0);
        let first = store
            .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
            .unwrap();
        assert_eq!(
            store.prefix_checks.get(),
            2,
            "one complete check before the batch and one before presence commit"
        );
        let captures = store.head().map(str::to_owned);
        store.prefix_checks.set(0);
        assert_eq!(
            store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap(),
            first
        );
        assert_eq!(
            store.prefix_checks.get(),
            2,
            "unchanged documents must not multiply full-history reads"
        );
        assert_eq!(store.head(), captures.as_deref());
        store.prefix_checks.set(0);
        let info = TextSource::capture(
            InputOrigin::Information {
                input_id: "INPUT-final".into(),
            },
            "Standalone capture.",
            AT,
        )
        .unwrap();
        store.capture_text(&info).unwrap();
        assert_eq!(
            store.prefix_checks.get(),
            1,
            "standalone append retains full validation"
        );
    }
    #[test]
    fn a_batch_still_rejects_predecessor_damage_before_committing_presence() {
        for object in [false, true] {
            let root = tempfile::tempdir().unwrap();
            fs::create_dir(root.path().join("docs")).unwrap();
            fs::write(root.path().join("docs/a.txt"), "First A.").unwrap();
            let mut store = Store::open_write(root.path()).unwrap();
            let epoch = WatchEpoch::default();
            let first = store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap();
            let receipt = store.history[0].clone();
            let receipt_path = if object {
                root.path()
                    .join(".qboot/knowledge/objects")
                    .join(&receipt.body.original_sha256)
            } else {
                root.path()
                    .join(".qboot/knowledge/receipts")
                    .join(receipt.name())
            };
            let original = fs::read(&receipt_path).unwrap();
            fs::write(root.path().join("docs/a.txt"), "Second A.").unwrap();
            epoch.changed().unwrap();
            let result = store.refresh_documents_with(
                &BTreeMap::new(),
                &epoch,
                &Limits::default(),
                AT,
                || {
                    fs::write(&receipt_path, b"outside edit during batch").unwrap();
                    Ok(())
                },
            );
            assert!(result.is_err());
            assert_eq!(
                store.inventory(first.head.as_deref()).unwrap(),
                first,
                "retained captures do not make an unverified batch live"
            );
            fs::write(receipt_path, original).unwrap();
            let retried = store
                .refresh_documents(&BTreeMap::new(), &epoch, &Limits::default(), AT)
                .unwrap();
            assert_ne!(retried.head, first.head);
        }
    }
}
