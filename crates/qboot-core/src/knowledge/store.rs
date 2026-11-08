//! Immutable source objects and a receipt journal. Publishing a receipt is the
//! commit point; unreferenced objects/temporary files are not accepted sources.
//! Hash chains are tamper-evident against an expected head, not authentication.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Dir, FlockOperation, Mode, OFlags, openat},
};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::{
    InputOrigin, TextSource, json_hash,
    scan::{SourceFile, SourceFormat},
};
use crate::{
    error::{CoreError, ParseError},
    hash::sha256_hex,
};

pub mod checkpoint;
mod documents;
mod extraction;
pub(crate) mod generations;
pub mod inputs;
pub use documents::DocumentReceiptPage;
mod presence;
mod question_pairs;
pub use presence::{DocumentPresence, Inventory, PresenceStatus, WatchEpoch, WatchStamp};

const MAX_OBJECT: usize = 32 * 1024 * 1024;
const MAX_RECEIPT: usize = 16 * 1024;
const MAX_RECEIPTS: usize = 4096;
const MAX_REPLAY_BYTES: usize = 256 * 1024 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn error(message: impl Into<String>) -> CoreError {
    ParseError::new("knowledge.store.integrity", ".qboot/knowledge", 1, message).into()
}
fn io(error: impl std::fmt::Display) -> CoreError {
    self::error(error.to_string())
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum PublishFault {
    AfterLink,
    AfterSync,
    Cleanup,
}

struct Directory(
    OwnedFd,
    #[cfg(test)] std::cell::Cell<Option<PublishFault>>,
    #[cfg(test)] std::cell::Cell<Option<usize>>,
);
impl Directory {
    fn new(fd: OwnedFd) -> Self {
        Self(
            fd,
            #[cfg(test)]
            std::cell::Cell::new(None),
            #[cfg(test)]
            std::cell::Cell::new(None),
        )
    }
    #[cfg(test)]
    fn fault(&self, stage: PublishFault) -> Result<(), CoreError> {
        if self.1.get() == Some(stage) {
            self.1.set(None);
            return Err(error("injected publication failure"));
        }
        Ok(())
    }
    fn root(root: &Path) -> Result<Self, CoreError> {
        rustix::fs::open(
            root,
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map(Self::new)
        .map_err(io)
    }
    fn child(&self, name: &str, create: bool) -> Result<Self, CoreError> {
        if create {
            match rustix::fs::mkdirat(&self.0, name, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
                Ok(()) => rustix::fs::fsync(&self.0).map_err(io)?,
                Err(rustix::io::Errno::EXIST) => {}
                Err(e) => return Err(io(e)),
            }
        }
        openat(
            &self.0,
            name,
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map(Self::new)
        .map_err(io)
    }
    fn file(&self, name: &str, flags: OFlags) -> Result<File, CoreError> {
        let fd = openat(
            &self.0,
            name,
            flags | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(io)?;
        let file = File::from(fd);
        if !file.metadata().map_err(io)?.is_file() {
            return Err(error("store entry is not an ordinary file"));
        }
        Ok(file)
    }
    fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, CoreError> {
        let file = self.file(name, OFlags::RDONLY)?;
        if file.metadata().map_err(io)?.len() > limit as u64 {
            return Err(error("stored object exceeds its read budget"));
        }
        #[cfg(test)]
        if let Some(left) = self.2.take() {
            if left == 0 {
                let mut byte = [0u8; 1];
                let read = file.take(1).read(&mut byte).map_err(io)?;
                return Err(error(format!(
                    "injected partial object read after {read} bytes"
                )));
            }
            self.2.set(Some(left - 1));
        }
        let mut bytes = Vec::new();
        file.take((limit as u64).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(io)?;
        if bytes.len() > limit {
            return Err(error("stored object grew beyond its read budget"));
        }
        Ok(bytes)
    }
    fn publish(&self, name: &str, bytes: &[u8]) -> Result<(), CoreError> {
        let mut attempts = 0;
        let (temp, mut file) = loop {
            let temp = format!(
                ".pending-{}-{}",
                std::process::id(),
                TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
            );
            match openat(
                &self.0,
                temp.as_str(),
                OFlags::WRONLY
                    | OFlags::CREATE
                    | OFlags::EXCL
                    | OFlags::NOFOLLOW
                    | OFlags::NONBLOCK
                    | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR,
            ) {
                Ok(fd) => break (temp, File::from(fd)),
                Err(rustix::io::Errno::EXIST) if attempts < 32 => attempts += 1,
                Err(e) => return Err(io(e)),
            }
        };
        let result = (|| {
            file.write_all(bytes).map_err(io)?;
            file.sync_all().map_err(io)?;
            match rustix::fs::linkat(&self.0, temp.as_str(), &self.0, name, AtFlags::empty()) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(e) => return Err(io(e)),
            }
            #[cfg(test)]
            self.fault(PublishFault::AfterLink)?;
            // Verify both an existing immutable-name collision and the bytes
            // just published. No destination is ever truncated or replaced.
            if self.read(name, bytes.len())? != bytes {
                return Err(error("immutable object or receipt collision"));
            }
            rustix::fs::fsync(&self.0).map_err(io)?;
            #[cfg(test)]
            self.fault(PublishFault::AfterSync)?;
            Ok(())
        })();
        #[cfg(test)]
        self.fault(PublishFault::Cleanup)?;
        let cleanup = rustix::fs::unlinkat(&self.0, temp.as_str(), AtFlags::empty()).map_err(io);
        result?;
        cleanup?;
        rustix::fs::fsync(&self.0).map_err(io)
    }
    fn names(&self) -> Result<Vec<String>, CoreError> {
        let mut names = Vec::new();
        let reader = Dir::read_from(&self.0).map_err(io)?;
        for entry in reader {
            let entry = entry.map_err(io)?;
            let name = entry.file_name().to_str().map_err(io)?;
            if matches!(name, "." | "..") {
                continue;
            }
            names.push(name.to_string());
            if names.len() > MAX_RECEIPTS * 2 {
                return Err(error("receipt directory exceeds its entry budget"));
            }
        }
        names.retain(|name| !name.starts_with(".pending-"));
        names.sort();
        if names.len() > MAX_RECEIPTS {
            return Err(error("source history exceeds its receipt budget"));
        }
        Ok(names)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextReference {
    #[serde(default, skip_serializing_if = "ExtractionKind::is_utf8")]
    pub kind: ExtractionKind,
    pub object_sha256: String,
    pub version: String,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtractionKind {
    #[default]
    Utf8,
    Binary {
        outcome: super::extracted::ExtractionOutcome,
    },
}
impl ExtractionKind {
    fn is_utf8(&self) -> bool {
        matches!(self, Self::Utf8)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptBody {
    pub sequence: u64,
    pub previous: Option<String>,
    pub source_id: String,
    pub origin: InputOrigin,
    pub received_at: String,
    pub original_sha256: String,
    pub format: SourceFormat,
    pub text: Option<TextReference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub id: String,
    pub body: ReceiptBody,
}

impl Receipt {
    fn name(&self) -> String {
        format!("{:020}-{}.json", self.body.sequence, self.id)
    }
    pub(super) fn verify(&self) -> Result<(), CoreError> {
        if !self.body.origin.valid()
            || self.body.source_id != json_hash(&self.body.origin)?
            || !digest(&self.body.original_sha256)
            || self.id != json_hash(&self.body)?
            || self.body.received_at.len() > 64
            || OffsetDateTime::parse(&self.body.received_at, &Rfc3339).is_err()
            || self.body.text.as_ref().is_some_and(|t| {
                !digest(&t.object_sha256)
                    || !digest(&t.version)
                    || (matches!(t.kind, ExtractionKind::Binary { .. })
                        && !matches!(self.body.format, SourceFormat::Pdf | SourceFormat::Docx))
            })
        {
            return Err(error("invalid source receipt or provenance hash"));
        }
        Ok(())
    }
}

struct WriterLock(File);
impl Drop for WriterLock {
    fn drop(&mut self) {
        // A fork can briefly inherit the open description before CLOEXEC runs.
        // Closing only this fd would then leave the parent's lock held. Release
        // our lock explicitly; a later writer uses a different open description.
        if let Err(e) = rustix::fs::flock(&self.0, FlockOperation::Unlock) {
            tracing::warn!("releasing knowledge writer lock: {e}");
        }
    }
}

#[derive(Clone, Copy)]
enum PrefixValidation {
    Full,
    Tip,
}
struct CaptureBatch<'a> {
    store: &'a mut Store,
}
impl CaptureBatch<'_> {
    fn capture_text(&mut self, source: &TextSource) -> Result<Receipt, CoreError> {
        self.store
            .capture_text_checked(source, PrefixValidation::Tip)
    }
    fn capture_document(&mut self, source: &SourceFile, at: &str) -> Result<Receipt, CoreError> {
        self.store
            .capture_document_checked(source, at, PrefixValidation::Tip)
    }
    fn received_at(&self, source_id: &str, source: &SourceFile, fallback: &str) -> String {
        self.store
            .history
            .iter()
            .rev()
            .find(|r| r.body.source_id == source_id)
            .filter(|r| r.body.original_sha256 == source.sha256 && r.body.format == source.format)
            .map(|r| r.body.received_at.as_str())
            .unwrap_or(fallback)
            .to_string()
    }
    fn scan(
        &self,
        limits: &super::scan::Limits,
        owned: &BTreeMap<String, String>,
    ) -> super::scan::Scan {
        super::scan::scan_at(&self.store.root.0, limits, owned)
    }
    fn finish(self) -> Result<(), CoreError> {
        self.store.require_capture_prefix()
    }
}
pub struct Store {
    root: Directory,
    base: Directory,
    presence_receipt_limit: usize,
    presence_event_limit: usize,
    presence_replay_limit: usize,
    presence_head: Option<String>,
    input_replay_limit: usize,
    #[cfg(test)]
    prefix_checks: std::cell::Cell<usize>,
    #[cfg(test)]
    presence_fault: Option<PublishFault>,
    #[cfg(test)]
    checkpoint_fault: std::cell::Cell<Option<checkpoint::Fault>>,
    #[cfg(test)]
    input_fault: std::cell::Cell<Option<inputs::Fault>>,
    objects: Directory,
    receipts: Directory,
    history: Vec<Receipt>,
    _writer: Option<WriterLock>,
    poisoned: bool,
    replay_bytes: usize,
    known_objects: BTreeSet<String>,
    replay_limit: usize,
    receipt_limit: usize,
}

impl Store {
    /// Referenced retained bytes, after the ordinary journal verifier succeeded.
    /// This reports closure only; it grants no write or restoration authority.
    pub(crate) fn transport_references(&self) -> BTreeSet<String> {
        let mut paths = BTreeSet::new();
        for receipt in &self.history {
            paths.insert(format!(".qboot/knowledge/receipts/{}", receipt.name()));
            paths.insert(format!(
                ".qboot/knowledge/objects/{}",
                receipt.body.original_sha256
            ));
            if let Some(text) = &receipt.body.text {
                paths.insert(format!(".qboot/knowledge/objects/{}", text.object_sha256));
            }
        }
        paths
    }
    pub fn open_read(root: &Path) -> Result<Self, CoreError> {
        Self::open(root, false)
    }
    pub fn open_write(root: &Path) -> Result<Self, CoreError> {
        crate::restoration::ensure_clear(root)?;
        Self::open(root, true)
    }
    fn open(root: &Path, write: bool) -> Result<Self, CoreError> {
        let project = Directory::root(root)?;
        let base = project.child(".qboot", write)?.child("knowledge", write)?;
        let writer = if write {
            let file = base.file("lock", OFlags::RDWR | OFlags::CREATE)?;
            rustix::fs::flock(&file, FlockOperation::NonBlockingLockExclusive)
                .map_err(|_| error("knowledge store already has a writer"))?;
            Some(WriterLock(file))
        } else {
            None
        };
        let mut store = Self {
            objects: base.child("objects", write)?,
            receipts: base.child("receipts", write)?,
            root: project,
            base,
            presence_receipt_limit: MAX_RECEIPTS,
            presence_event_limit: presence::EVENT_LIMIT,
            presence_replay_limit: presence::REPLAY_LIMIT,
            presence_head: None,
            input_replay_limit: inputs::EVIDENCE_BYTES,
            #[cfg(test)]
            prefix_checks: std::cell::Cell::new(0),
            #[cfg(test)]
            presence_fault: None,
            #[cfg(test)]
            checkpoint_fault: std::cell::Cell::new(None),
            #[cfg(test)]
            input_fault: std::cell::Cell::new(None),
            history: Vec::new(),
            _writer: writer,
            poisoned: false,
            replay_bytes: 0,
            known_objects: BTreeSet::new(),
            replay_limit: MAX_REPLAY_BYTES,
            receipt_limit: MAX_RECEIPTS,
        };
        store.replay()?;
        if write {
            store.presence_head = store.inventory(None)?.head;
        }
        // Read-only historical evidence remains inspectable when the separate
        // presence index is damaged; inventory() still reports that damage.
        Ok(store)
    }
    /// Snapshot at open/last successful capture, not a live filesystem query.
    pub fn head(&self) -> Option<&str> {
        self.history.last().map(|r| r.id.as_str())
    }
    /// Reopen and revalidate before using this snapshot to accept a proposal.
    pub fn current(&self) -> Vec<&Receipt> {
        let mut current = BTreeMap::new();
        for receipt in &self.history {
            current.insert(&receipt.body.source_id, receipt);
        }
        current.into_values().collect()
    }
    pub fn load_original(&self, expected_sha256: &str) -> Result<Vec<u8>, CoreError> {
        if !digest(expected_sha256) {
            return Err(error("invalid source object hash"));
        }
        let bytes = self.objects.read(expected_sha256, MAX_OBJECT)?;
        if sha256_hex(&bytes) != expected_sha256 {
            return Err(error("retained source object hash mismatch"));
        }
        Ok(bytes)
    }
    pub fn load_text(
        &self,
        expected_receipt: &str,
        expected_version: &str,
    ) -> Result<TextSource, CoreError> {
        let receipt = self
            .history
            .iter()
            .find(|r| r.id == expected_receipt)
            .ok_or_else(|| error("expected source receipt does not exist"))?;
        self.check_receipt(receipt)?;
        let reference = receipt
            .body
            .text
            .as_ref()
            .filter(|r| r.version == expected_version)
            .ok_or_else(|| error("expected text version is not attached to this receipt"))?;
        self.text_for(receipt, &self.load_original(&reference.object_sha256)?)
    }
    fn check_receipt(&self, expected: &Receipt) -> Result<(), CoreError> {
        let bytes = self.receipts.read(&expected.name(), MAX_RECEIPT)?;
        let actual: Receipt = serde_json::from_slice(&bytes).map_err(io)?;
        actual.verify()?;
        if actual != *expected {
            return Err(error("source receipt changed since the store was opened"));
        }
        Ok(())
    }
    fn text_for(&self, receipt: &Receipt, bytes: &[u8]) -> Result<TextSource, CoreError> {
        if receipt.body.text.as_ref().is_none_or(|r| !r.kind.is_utf8()) {
            return Err(error(
                "this receipt does not contain a UTF-8 source extraction",
            ));
        }
        let text: TextSource = serde_json::from_slice(bytes).map_err(io)?;
        text.verify()?;
        let reference = receipt
            .body
            .text
            .as_ref()
            .ok_or_else(|| error("receipt has no extraction"))?;
        if text.source_id != receipt.body.source_id
            || text.version != reference.version
            || text.origin != receipt.body.origin
            || text.original_sha256 != receipt.body.original_sha256
            || text.received_at != receipt.body.received_at
        {
            return Err(error(
                "extracted text does not belong to this captured source",
            ));
        }
        Ok(text)
    }
    fn replay(&mut self) -> Result<(), CoreError> {
        self.replay_with(|_| Ok(()))
    }
    fn replay_with(
        &mut self,
        mut before_parse: impl FnMut(&str) -> Result<(), CoreError>,
    ) -> Result<(), CoreError> {
        let mut consumed = 0usize;
        let mut checked = BTreeSet::new();
        for name in self.receipts.names()? {
            let bytes = self.receipts.read(&name, MAX_RECEIPT)?;
            consumed = consumed.saturating_add(bytes.len());
            if consumed > MAX_REPLAY_BYTES {
                return Err(error("source history exceeds its replay budget"));
            }
            let receipt: Receipt = serde_json::from_slice(&bytes).map_err(io)?;
            receipt.verify()?;
            if name != receipt.name()
                || receipt.body.sequence != self.history.len() as u64 + 1
                || receipt.body.previous.as_deref() != self.head()
            {
                return Err(error(
                    "source history has a gap, fork or incorrect predecessor",
                ));
            }
            for hash in std::iter::once(&receipt.body.original_sha256)
                .chain(receipt.body.text.as_ref().map(|t| &t.object_sha256))
            {
                if checked.insert(hash.clone()) {
                    let bytes = self.objects.read(
                        hash,
                        MAX_OBJECT.min(MAX_REPLAY_BYTES.saturating_sub(consumed)),
                    )?;
                    consumed = consumed.saturating_add(bytes.len());
                    if consumed > MAX_REPLAY_BYTES || sha256_hex(&bytes) != *hash {
                        return Err(error("missing, altered or over-budget source object"));
                    }
                }
            }
            if let Some(reference) = &receipt.body.text {
                // Parsing is bounded as well as raw-object verification. Charge
                // repeated text references too, so history cannot amplify work.
                before_parse(&reference.object_sha256)?;
                let bytes = self.objects.read(
                    &reference.object_sha256,
                    MAX_OBJECT.min(MAX_REPLAY_BYTES.saturating_sub(consumed)),
                )?;
                consumed = consumed.saturating_add(bytes.len());
                if consumed > MAX_REPLAY_BYTES {
                    return Err(error("source history exceeds its extraction replay budget"));
                }
                if sha256_hex(&bytes) != reference.object_sha256 {
                    return Err(error("extraction object changed before replay parsing"));
                }
                match reference.kind {
                    ExtractionKind::Utf8 => {
                        self.text_for(&receipt, &bytes)?;
                    }
                    ExtractionKind::Binary { .. } => {
                        let raw = self.objects.read(
                            &receipt.body.original_sha256,
                            MAX_OBJECT.min(MAX_REPLAY_BYTES.saturating_sub(consumed)),
                        )?;
                        consumed = consumed.saturating_add(raw.len());
                        if consumed > MAX_REPLAY_BYTES {
                            return Err(error("binary extraction replay exceeds its budget"));
                        }
                        self.extracted_for(&receipt, &bytes, &raw)?;
                    }
                }
            }
            self.history.push(receipt);
        }
        self.replay_bytes = consumed;
        self.known_objects = checked;
        Ok(())
    }
    fn require_capture_prefix(&self) -> Result<(), CoreError> {
        #[cfg(test)]
        self.prefix_checks
            .set(self.prefix_checks.get().saturating_add(1));
        if self.receipts.names()? != self.history.iter().map(Receipt::name).collect::<Vec<_>>() {
            return Err(error(
                "capture predecessor changed; reopen only against the expected head",
            ));
        }
        for receipt in &self.history {
            self.check_receipt(receipt)?;
        }
        for object in &self.known_objects {
            self.load_original(object)?;
        }
        Ok(())
    }
    fn capture_batch(&mut self) -> Result<CaptureBatch<'_>, CoreError> {
        self.require_capture_prefix()?;
        Ok(CaptureBatch { store: self })
    }
    pub fn capture_text(&mut self, source: &TextSource) -> Result<Receipt, CoreError> {
        self.capture_text_checked(source, PrefixValidation::Full)
    }
    fn capture_text_checked(
        &mut self,
        source: &TextSource,
        validation: PrefixValidation,
    ) -> Result<Receipt, CoreError> {
        source.verify()?;
        let format = match &source.origin {
            InputOrigin::Document { path } => SourceFormat::of(path),
            _ => SourceFormat::Text,
        };
        let text = serde_json::to_vec(source).map_err(io)?;
        self.capture(
            source.origin.clone(),
            source.original.as_bytes(),
            format,
            &source.received_at,
            Some((&text, source.version.as_str(), ExtractionKind::Utf8)),
            validation,
        )
    }
    pub fn capture_document(
        &mut self,
        source: &SourceFile,
        received_at: &str,
    ) -> Result<Receipt, CoreError> {
        self.capture_document_checked(source, received_at, PrefixValidation::Full)
    }
    fn capture_document_checked(
        &mut self,
        source: &SourceFile,
        received_at: &str,
        validation: PrefixValidation,
    ) -> Result<Receipt, CoreError> {
        if source.original.len() > MAX_OBJECT || sha256_hex(&source.original) != source.sha256 {
            return Err(error("document capture does not match its observed bytes"));
        }
        self.capture(
            InputOrigin::Document {
                path: source.path.clone(),
            },
            &source.original,
            source.format,
            received_at,
            None,
            validation,
        )
    }
    fn capture(
        &mut self,
        origin: InputOrigin,
        original: &[u8],
        format: SourceFormat,
        received_at: &str,
        text: Option<(&[u8], &str, ExtractionKind)>,
        validation: PrefixValidation,
    ) -> Result<Receipt, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        if self.poisoned {
            return Err(error(
                "source publication was interrupted; reopen the store before writing",
            ));
        }
        if !origin.valid()
            || original.len() > MAX_OBJECT
            || text.is_some_and(|(bytes, _, _)| bytes.len() > MAX_OBJECT)
            || received_at.len() > 64
            || OffsetDateTime::parse(received_at, &Rfc3339).is_err()
        {
            return Err(error("invalid or oversized source capture"));
        }
        match validation {
            PrefixValidation::Full => self.require_capture_prefix()?,
            PrefixValidation::Tip => {
                if let Some(tip) = self.history.last() {
                    self.check_receipt(tip)?;
                }
            }
        }
        let source_id = json_hash(&origin)?;
        let original_sha256 = sha256_hex(original);
        let reference = text.map(|(bytes, version, kind)| TextReference {
            kind,
            object_sha256: sha256_hex(bytes),
            version: version.into(),
        });
        if let Some(current) = self
            .history
            .iter()
            .rev()
            .find(|r| r.body.source_id == source_id)
            && current.body.original_sha256 == original_sha256
            && current.body.format == format
            && (reference.is_none()
                || current.body.text.as_ref().map(|t| (&t.version, t.kind))
                    == reference.as_ref().map(|t| (&t.version, t.kind)))
        {
            self.check_receipt(current)?;
            self.load_original(&current.body.original_sha256)?;
            if let Some(t) = &current.body.text {
                match t.kind {
                    ExtractionKind::Utf8 => {
                        self.load_text(&current.id, &t.version)?;
                    }
                    ExtractionKind::Binary { .. } => {
                        self.load_extracted(&current.id, &t.version)?;
                    }
                }
            }
            return Ok(current.clone());
        }
        if self.history.len() >= self.receipt_limit {
            return Err(error("source history exceeds its receipt budget"));
        }
        let body = ReceiptBody {
            sequence: self.history.len() as u64 + 1,
            previous: self.head().map(str::to_string),
            source_id,
            origin,
            received_at: received_at.into(),
            original_sha256,
            format,
            text: reference,
        };
        let receipt = Receipt {
            id: json_hash(&body)?,
            body,
        };
        receipt.verify()?;
        let bytes = serde_json::to_vec(&receipt).map_err(io)?;
        if bytes.len() > MAX_RECEIPT {
            return Err(error("source receipt exceeds its byte budget"));
        }
        // Admit only history that can be replayed after reopening. Replay hashes
        // each unique object once and also parses each receipt's attached text.
        let mut known = self.known_objects.clone();
        let mut projected = self.replay_bytes.saturating_add(bytes.len());
        if known.insert(receipt.body.original_sha256.clone()) {
            projected = projected.saturating_add(original.len());
        }
        if let Some((data, _, kind)) = text {
            let hash = sha256_hex(data);
            if known.insert(hash) {
                projected = projected.saturating_add(data.len());
            }
            projected = projected.saturating_add(data.len());
            if matches!(kind, ExtractionKind::Binary { .. }) {
                projected = projected.saturating_add(original.len());
            }
        }
        if projected > self.replay_limit {
            return Err(error(
                "capture would exceed the source history replay budget",
            ));
        }
        self.objects
            .publish(&receipt.body.original_sha256, original)?;
        if let Some((data, _, _)) = text {
            self.objects.publish(&sha256_hex(data), data)?;
        }
        if let Err(e) = self.receipts.publish(&receipt.name(), &bytes) {
            // The final link may already exist. A stale handle must not publish
            // another receipt with the same sequence and create a fork.
            self.poisoned = true;
            return Err(e);
        }
        self.history.push(receipt.clone());
        self.replay_bytes = projected;
        self.known_objects = known;
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]
    use super::*;
    fn source(text: &str) -> TextSource {
        TextSource::capture(
            InputOrigin::Information {
                input_id: "INPUT-001".into(),
            },
            text,
            "2026-11-05T16:00:00Z",
        )
        .unwrap()
    }

    #[test]
    fn dropping_the_writer_unlocks_even_if_a_spawn_inherited_its_descriptor() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open_write(root.path()).unwrap();
        let inherited = rustix::io::dup(&store._writer.as_ref().unwrap().0).unwrap();
        drop(store);
        let next = Store::open_write(root.path()).expect("the parent released its writer lock");
        assert!(
            Store::open_write(root.path()).is_err(),
            "the new writer still owns the lock"
        );
        drop(inherited);
        assert!(
            Store::open_write(root.path()).is_err(),
            "closing the old descriptor cannot unlock the new writer"
        );
        drop(next);
    }

    #[test]
    fn post_publication_errors_poison_the_writer_and_reopening_does_not_fork() {
        for stage in [
            PublishFault::AfterLink,
            PublishFault::AfterSync,
            PublishFault::Cleanup,
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut store = Store::open_write(root.path()).unwrap();
            store.receipts.1.set(Some(stage));
            assert!(store.capture_text(&source("Five steps.")).is_err());
            assert!(store.poisoned);
            assert!(store.capture_text(&source("Six steps.")).is_err());
            drop(store);
            let mut store = Store::open_write(root.path()).unwrap();
            assert_eq!(store.current().len(), 1);
            let next = store.capture_text(&source("Six steps.")).unwrap();
            assert_eq!(next.body.sequence, 2);
            drop(store);
            assert_eq!(Store::open_read(root.path()).unwrap().history.len(), 2);
        }
    }

    #[test]
    fn admission_preserves_replayability_and_capacity_does_not_block_idempotence() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let first = store.capture_text(&source("Five steps.")).unwrap();
        store.receipt_limit = 1;
        assert_eq!(store.capture_text(&source("Five steps.")).unwrap(), first);
        assert!(store.capture_text(&source("Six steps.")).is_err());
        store.receipt_limit = MAX_RECEIPTS;
        store.replay_limit = store.replay_bytes;
        assert!(store.capture_text(&source("Six steps.")).is_err());
        assert_eq!(store.history.len(), 1);
        drop(store);
        let store = Store::open_read(root.path()).unwrap();
        assert_eq!(store.current()[0].id, first.id);
        assert!(store.replay_bytes <= MAX_REPLAY_BYTES);
    }

    #[test]
    fn an_object_without_a_receipt_is_uncommitted_and_can_be_reused_after_a_crash() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open_write(root.path()).unwrap();
        let text = source("Five steps.");
        store
            .objects
            .publish(&text.original_sha256, text.original.as_bytes())
            .unwrap();
        drop(store);
        let mut reopened = Store::open_write(root.path()).unwrap();
        assert!(reopened.current().is_empty());
        assert_eq!(reopened.capture_text(&text).unwrap().body.sequence, 1);
    }
}
