//! Explicit committed inputs; retained captures alone do not make user messages
//! current. This first journal operation is information-only. Answer projection
//! will use the same commit/recovery point with additional frozen output guards.
use super::*;
const CHECKPOINT: &str = "inputs.json";
const PENDING: &str = "input-pending.json";
const EVENT_BYTES: usize = 16 * 1024;
const JOURNAL_BYTES: usize = 16 * 1024 * 1024;
pub(super) const EVIDENCE_BYTES: usize = 64 * 1024 * 1024;
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    Capture,
    Intent,
    Event,
    Checkpoint,
    Cleanup,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputInventory {
    pub head: Option<String>,
    pub sequence: u64,
    pub capture_head: Option<String>,
    pub capture_sequence: usize,
    pub current: BTreeMap<String, InputEntry>,
    pub requests: BTreeMap<String, InputRequestReceipt>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputEntry {
    pub event_id: String,
    pub receipt_id: String,
    pub content_version: String,
}
impl InputEntry {
    /// This information-only journal has no answer binding. The committed event
    /// remains part of its citation version even when raw content is reused.
    pub fn evidence_version(&self, source_id: &str) -> Result<String, CoreError> {
        super::super::input::typed_input_evidence_version(
            source_id,
            &self.event_id,
            &self.receipt_id,
            &self.content_version,
            None,
        )
        .ok_or_else(|| error("committed input has invalid evidence-version digests"))
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputRequestReceipt {
    pub request_sha256: String,
    pub event_id: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InformationRequest {
    pub request_id: String,
    pub input_id: String,
    pub expected_previous: Option<String>,
    pub raw_sha256: String,
    pub raw_bytes: usize,
}
impl InformationRequest {
    pub fn new(
        request_id: &str,
        input_id: &str,
        expected_previous: Option<&str>,
        raw: &str,
    ) -> Result<Self, CoreError> {
        if !super::super::valid_information_id(request_id)
            || !super::super::valid_information_id(input_id)
            || expected_previous.is_some_and(|h| !digest(h))
            || raw.len() > super::super::MAX_TEXT_BYTES
            || raw.trim().is_empty()
            || raw.contains('\0')
        {
            return Err(error("invalid information request"));
        }
        Ok(Self {
            request_id: request_id.into(),
            input_id: input_id.into(),
            expected_previous: expected_previous.map(str::to_string),
            raw_sha256: sha256_hex(raw.as_bytes()),
            raw_bytes: raw.len(),
        })
    }
    fn sha256(&self) -> Result<String, CoreError> {
        json_hash(&("qboot-information-request-v1", self)).map_err(Into::into)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputEventBody {
    version: u32,
    sequence: u64,
    previous: Option<String>,
    request: InformationRequest,
    request_sha256: String,
    receipt_id: String,
    content_version: String,
    capture_head: String,
    capture_sequence: usize,
    received_at: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputEvent {
    id: String,
    body: InputEventBody,
}
struct ReplayedInputs {
    inventory: InputInventory,
    journal_bytes: usize,
    remaining: usize,
    validated_sizes: BTreeMap<String, usize>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputCheckpoint {
    version: u32,
    head: Option<String>,
    sequence: u64,
    inventory_sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputIntent {
    version: u32,
    before: InputCheckpoint,
    after: InputCheckpoint,
    event: InputEvent,
    authority: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    sha256: String,
    body: T,
}
fn encode<T: Serialize>(body: T) -> Result<Vec<u8>, CoreError> {
    let bytes = serde_json::to_vec(&Envelope {
        sha256: json_hash(&body)?,
        body,
    })
    .map_err(io)?;
    if bytes.len() > EVENT_BYTES {
        return Err(error("input metadata exceeds its byte limit"));
    }
    Ok(bytes)
}
fn decode<T: Serialize + serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, CoreError> {
    let e: Envelope<T> = serde_json::from_slice(bytes).map_err(io)?;
    if json_hash(&e.body)? != e.sha256 {
        return Err(error("input metadata digest mismatch"));
    }
    Ok(e.body)
}
impl InputCheckpoint {
    fn of(inventory: &InputInventory) -> Result<Self, CoreError> {
        Ok(Self {
            version: 1,
            head: inventory.head.clone(),
            sequence: inventory.sequence,
            inventory_sha256: json_hash(inventory)?,
        })
    }
    fn require(&self, inventory: &InputInventory) -> Result<(), CoreError> {
        if self != &Self::of(inventory)? {
            return Err(error("input journal differs from its activated checkpoint"));
        }
        Ok(())
    }
}
/// Initialization only; opening an existing store never creates this anchor.
pub fn initial() -> Result<String, CoreError> {
    String::from_utf8(encode(InputCheckpoint::of(&InputInventory::default())?)?).map_err(io)
}
impl Store {
    #[cfg(test)]
    fn fail_input(&self, stage: Fault) -> Result<(), CoreError> {
        if self.input_fault.get() == Some(stage) {
            self.input_fault.set(None);
            return Err(error(format!(
                "injected input interruption after {stage:?}"
            )));
        }
        Ok(())
    }
    fn require_input_authority(
        &self,
        authority: &BTreeMap<String, String>,
    ) -> Result<(), CoreError> {
        if authority.len() > 4096 {
            return Err(error("input authority population exceeds its limit"));
        }
        let mut remaining = 64 * 1024 * 1024usize;
        for (path, expected) in authority {
            let file =
                crate::fsio::confined::inspect_at(&self.root.0, path, remaining.min(MAX_OBJECT))?;
            if let Some(file) = &file {
                remaining -= file.bytes.len();
            }
            let observed = file
                .as_ref()
                .map(crate::execution::publication::metadata_token)
                .unwrap_or_else(|| "absent".into());
            if observed != *expected {
                return Err(error(format!("input authority {path} changed")));
            }
        }
        Ok(())
    }
    fn input_directory(&self, create: bool) -> Result<Option<Directory>, CoreError> {
        if create {
            return self.base.child("input-events", true).map(Some);
        }
        match openat(
            &self.base.0,
            "input-events",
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
    fn input_checkpoint(&self) -> Result<InputCheckpoint, CoreError> {
        decode(&self.base.read(CHECKPOINT, EVENT_BYTES)?)
    }
    fn input_intent(&self) -> Result<Option<InputIntent>, CoreError> {
        match rustix::fs::statat(&self.base.0, PENDING, AtFlags::SYMLINK_NOFOLLOW) {
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(e) => return Err(io(e)),
            Ok(_) => {}
        }
        let intent: InputIntent = decode(&self.base.read(PENDING, EVENT_BYTES)?)?;
        if intent.version != 1
            || intent.before.sequence.checked_add(1) != Some(intent.after.sequence)
            || intent.event.body.previous != intent.before.head
            || intent.after.head.as_ref() != Some(&intent.event.id)
            || intent.event.body.sequence != intent.after.sequence
            || intent.authority.len() > 4096
            || intent.event.id != json_hash(&intent.event.body)?
        {
            return Err(error("input intent has an invalid transition"));
        }
        Ok(Some(intent))
    }
    fn apply_input_event(
        &self,
        inventory: &mut InputInventory,
        event: &InputEvent,
        remaining: &mut usize,
        validated: &mut BTreeMap<String, usize>,
    ) -> Result<(), CoreError> {
        let body = &event.body;
        if body.version != 1
            || body.sequence
                != inventory
                    .sequence
                    .checked_add(1)
                    .ok_or_else(|| error("input sequence exhausted"))?
            || body.previous != inventory.head
            || event.id != json_hash(body)?
            || body.request_sha256 != body.request.sha256()?
            || inventory.requests.contains_key(&body.request.request_id)
            || body.capture_sequence < inventory.capture_sequence
            || body.capture_sequence == 0
            || body.capture_sequence > self.history.len()
            || self
                .history
                .get(body.capture_sequence - 1)
                .map(|r| r.id.as_str())
                != Some(body.capture_head.as_str())
            || !digest(&body.content_version)
            || body.received_at.len() > 64
            || OffsetDateTime::parse(&body.received_at, &Rfc3339).is_err()
        {
            return Err(error(
                "input event header, request or capture prefix is invalid",
            ));
        }
        let origin = InputOrigin::Information {
            input_id: body.request.input_id.clone(),
        };
        let source_id = json_hash(&origin)?;
        if inventory
            .current
            .get(&source_id)
            .map(|e| e.event_id.as_str())
            != body.request.expected_previous.as_deref()
        {
            return Err(error("input event predecessor is not current"));
        }
        let receipt = self
            .history
            .iter()
            .take(body.capture_sequence)
            .find(|r| r.id == body.receipt_id)
            .ok_or_else(|| error("input references a missing or later source receipt"))?;
        let reference = receipt
            .body
            .text
            .as_ref()
            .filter(|r| r.kind == ExtractionKind::Utf8 && r.version == body.content_version)
            .ok_or_else(|| error("input references no matching UTF-8 content version"))?;
        if receipt.body.origin != origin || receipt.body.original_sha256 != body.request.raw_sha256
        {
            return Err(error("input receipt differs from its request"));
        }
        if !validated.contains_key(&receipt.id) {
            if body.request.raw_bytes > *remaining
                || body.request.raw_bytes > super::super::MAX_TEXT_BYTES
            {
                return Err(error("input replay exceeds its byte budget"));
            }
            let raw = self
                .objects
                .read(&receipt.body.original_sha256, body.request.raw_bytes)?;
            *remaining -= raw.len();
            if raw.len() != body.request.raw_bytes || sha256_hex(&raw) != body.request.raw_sha256 {
                return Err(error("input original bytes differ from their request"));
            }
            let raw_text = std::str::from_utf8(&raw).map_err(io)?;
            if InformationRequest::new(
                &body.request.request_id,
                &body.request.input_id,
                body.request.expected_previous.as_deref(),
                raw_text,
            )? != body.request
            {
                return Err(error("input request is malformed"));
            }
            let bytes = self
                .objects
                .read(&reference.object_sha256, (*remaining).min(MAX_OBJECT))?;
            *remaining -= bytes.len();
            if sha256_hex(&bytes) != reference.object_sha256 {
                return Err(error("input extraction object digest differs"));
            }
            let source: TextSource = serde_json::from_slice(&bytes).map_err(io)?;
            source.verify()?;
            if source.source_id != source_id
                || source.version != body.content_version
                || source.original.as_bytes() != raw
                || source.origin != origin
                || source.received_at != receipt.body.received_at
            {
                return Err(error("input extraction does not belong to its receipt"));
            }
            validated.insert(receipt.id.clone(), raw.len());
        } else if validated.get(&receipt.id).copied() != Some(body.request.raw_bytes)
            || !super::super::valid_information_id(&body.request.request_id)
            || !super::super::valid_information_id(&body.request.input_id)
            || body
                .request
                .expected_previous
                .as_ref()
                .is_some_and(|h| !digest(h))
            || body.request.raw_bytes == 0
            || body.request.raw_bytes > super::super::MAX_TEXT_BYTES
        {
            return Err(error("reused input request has invalid fields"));
        }
        if inventory.requests.len() >= MAX_RECEIPTS
            || (!inventory.current.contains_key(&source_id)
                && inventory.current.len() >= super::super::MAX_CURRENT_SOURCES)
        {
            return Err(error("input journal exceeds its population budget"));
        }
        inventory.current.insert(
            source_id,
            InputEntry {
                event_id: event.id.clone(),
                receipt_id: body.receipt_id.clone(),
                content_version: body.content_version.clone(),
            },
        );
        inventory.requests.insert(
            body.request.request_id.clone(),
            InputRequestReceipt {
                request_sha256: body.request_sha256.clone(),
                event_id: event.id.clone(),
            },
        );
        inventory.head = Some(event.id.clone());
        inventory.sequence = body.sequence;
        inventory.capture_head = Some(body.capture_head.clone());
        inventory.capture_sequence = body.capture_sequence;
        Ok(())
    }
    fn replay_inputs(&self) -> Result<ReplayedInputs, CoreError> {
        let Some(directory) = self.input_directory(false)? else {
            return Ok(ReplayedInputs {
                inventory: InputInventory::default(),
                journal_bytes: 0,
                remaining: self.input_replay_limit.min(EVIDENCE_BYTES),
                validated_sizes: BTreeMap::new(),
            });
        };
        let names = directory.names()?;
        if names.len() > MAX_RECEIPTS {
            return Err(error("input journal exceeds its event population"));
        }
        let mut inventory = InputInventory::default();
        let mut bytes = 0usize;
        let mut remaining = self.input_replay_limit.min(EVIDENCE_BYTES);
        let mut validated = BTreeMap::new();
        for name in names {
            let raw =
                directory.read(&name, EVENT_BYTES.min(JOURNAL_BYTES.saturating_sub(bytes)))?;
            bytes += raw.len();
            let event: InputEvent = serde_json::from_slice(&raw).map_err(io)?;
            if name != format!("{:020}-{}.json", event.body.sequence, event.id) {
                return Err(error("input event filename differs from its content"));
            }
            self.apply_input_event(&mut inventory, &event, &mut remaining, &mut validated)?;
        }
        Ok(ReplayedInputs {
            inventory,
            journal_bytes: bytes,
            remaining,
            validated_sizes: validated,
        })
    }
    pub fn typed_inputs(&self) -> Result<InputInventory, CoreError> {
        self.require_capture_prefix()?;
        if self.input_intent()?.is_some() {
            return Err(error("typed inputs need writable recovery"));
        }
        let checkpoint = self.input_checkpoint()?;
        let replay = self.replay_inputs()?;
        checkpoint.require(&replay.inventory)?;
        Ok(replay.inventory)
    }
    /// Writable recovery finishes only an exact previously frozen operation.
    /// It never activates an absent checkpoint or asks a model for new content.
    pub fn recover_typed_inputs(&self) -> Result<InputInventory, CoreError> {
        self.require_capture_prefix()?;
        Ok(self.recover_inputs()?.inventory)
    }
    fn replace_input_checkpoint(
        &self,
        before: &InputCheckpoint,
        after: &InputCheckpoint,
    ) -> Result<(), CoreError> {
        let name = format!(
            ".inputs-{}-{}",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let result = (|| {
            let mut file = self
                .base
                .file(&name, OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL)?;
            let bytes = encode(after)?;
            file.write_all(&bytes).map_err(io)?;
            file.sync_all().map_err(io)?;
            if self.input_checkpoint()? != *before {
                return Err(error("input checkpoint changed before publication"));
            }
            rustix::fs::renameat(&self.base.0, name.as_str(), &self.base.0, CHECKPOINT)
                .map_err(io)?;
            rustix::fs::fsync(&self.base.0).map_err(io)?;
            if self.base.read(CHECKPOINT, EVENT_BYTES)? != bytes {
                return Err(error("input checkpoint changed during publication"));
            }
            Ok(())
        })();
        match rustix::fs::unlinkat(&self.base.0, name.as_str(), AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(io(e)),
        };
        result
    }
    fn recover_inputs(&self) -> Result<ReplayedInputs, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        let checkpoint = self.input_checkpoint()?;
        let mut replay = self.replay_inputs()?;
        let actual = &mut replay.inventory;
        if let Some(intent) = self.input_intent()? {
            if checkpoint == intent.before && actual.head == intent.before.head {
                intent.before.require(actual)?;
                self.require_input_authority(&intent.authority)?;
                let encoded = serde_json::to_vec(&intent.event).map_err(io)?;
                if encoded.len() > EVENT_BYTES
                    || replay.journal_bytes.saturating_add(encoded.len()) > JOURNAL_BYTES
                {
                    return Err(error("input recovery exceeds its journal budget"));
                }
                let mut next = actual.clone();
                self.apply_input_event(
                    &mut next,
                    &intent.event,
                    &mut replay.remaining,
                    &mut replay.validated_sizes,
                )?;
                intent.after.require(&next)?;
                let directory = self
                    .input_directory(true)?
                    .ok_or_else(|| error("input event directory is missing"))?;
                self.require_capture_prefix()?;
                directory.publish(
                    &format!(
                        "{:020}-{}.json",
                        intent.event.body.sequence, intent.event.id
                    ),
                    &encoded,
                )?;
                #[cfg(test)]
                self.fail_input(Fault::Event)?;
                *actual = next;
                replay.journal_bytes += encoded.len();
            } else if actual.head == intent.after.head
                && (checkpoint == intent.before || checkpoint == intent.after)
            {
                intent.after.require(actual)?;
            } else {
                return Err(error(
                    "input recovery found an unrecorded journal/checkpoint state",
                ));
            }
            if checkpoint == intent.before {
                self.require_input_authority(&intent.authority)?;
                self.require_capture_prefix()?;
                self.replace_input_checkpoint(&checkpoint, &intent.after)?;
                #[cfg(test)]
                self.fail_input(Fault::Checkpoint)?;
            }
            rustix::fs::unlinkat(&self.base.0, PENDING, AtFlags::empty()).map_err(io)?;
            rustix::fs::fsync(&self.base.0).map_err(io)?;
            intent.after.require(actual)?;
            #[cfg(test)]
            self.fail_input(Fault::Cleanup)?;
        } else {
            checkpoint.require(actual)?;
        }
        Ok(replay)
    }
    pub fn commit_information(
        &mut self,
        request: &InformationRequest,
        raw: &str,
        at: &str,
        authority: &BTreeMap<String, String>,
    ) -> Result<(InputRequestReceipt, InputInventory), CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        if InformationRequest::new(
            &request.request_id,
            &request.input_id,
            request.expected_previous.as_deref(),
            raw,
        )? != *request
        {
            return Err(error("request does not match the submitted bytes"));
        }
        self.require_capture_prefix()?;
        let mut replay = self.recover_inputs()?;
        let current = &replay.inventory;
        let request_hash = request.sha256()?;
        if let Some(previous) = current.requests.get(&request.request_id) {
            if previous.request_sha256 != request_hash {
                return Err(error("request ID was already used for different input"));
            }
            return Ok((previous.clone(), current.clone()));
        }
        let origin = InputOrigin::Information {
            input_id: request.input_id.clone(),
        };
        let source_id = json_hash(&origin)?;
        if current.current.get(&source_id).map(|e| e.event_id.as_str())
            != request.expected_previous.as_deref()
        {
            return Err(error("input predecessor changed before submission"));
        }
        if current.requests.len() >= MAX_RECEIPTS {
            return Err(error("input journal event budget is exhausted"));
        }
        self.require_input_authority(authority)?;
        // A new submission has its own event time; identical retained raw text
        // can reuse its first capture rather than fabricating another original.
        let source_at = self
            .history
            .iter()
            .rev()
            .find(|r| {
                r.body.origin == origin
                    && r.body.original_sha256 == request.raw_sha256
                    && r.body
                        .text
                        .as_ref()
                        .is_some_and(|t| t.kind == ExtractionKind::Utf8)
            })
            .map_or(at, |r| r.body.received_at.as_str())
            .to_string();
        let source = TextSource::capture(origin, raw, &source_at)?;
        let receipt = self.capture_text(&source)?;
        #[cfg(test)]
        self.fail_input(Fault::Capture)?;
        let body = InputEventBody {
            version: 1,
            sequence: current
                .sequence
                .checked_add(1)
                .ok_or_else(|| error("input sequence exhausted"))?,
            previous: current.head.clone(),
            request: request.clone(),
            request_sha256: request_hash,
            receipt_id: receipt.id,
            content_version: source.version,
            capture_head: self
                .head()
                .ok_or_else(|| error("capture journal has no head"))?
                .into(),
            capture_sequence: self.history.len(),
            received_at: at.into(),
        };
        let event = InputEvent {
            id: json_hash(&body)?,
            body,
        };
        let encoded = serde_json::to_vec(&event).map_err(io)?;
        if encoded.len() > EVENT_BYTES
            || replay.journal_bytes.saturating_add(encoded.len()) > JOURNAL_BYTES
        {
            return Err(error("input event exceeds its journal budget"));
        }
        let mut after = current.clone();
        self.apply_input_event(
            &mut after,
            &event,
            &mut replay.remaining,
            &mut replay.validated_sizes,
        )?;
        let intent = InputIntent {
            version: 1,
            before: InputCheckpoint::of(current)?,
            after: InputCheckpoint::of(&after)?,
            event,
            authority: authority.clone(),
        };
        self.require_input_authority(authority)?;
        self.base.publish(PENDING, &encode(intent)?)?;
        #[cfg(test)]
        self.fail_input(Fault::Intent)?;
        let committed = self.recover_inputs()?.inventory;
        let result = committed
            .requests
            .get(&request.request_id)
            .ok_or_else(|| error("committed request is missing"))?
            .clone();
        Ok((result, committed))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn activated() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        drop(Store::open_write(root.path()).unwrap());
        std::fs::write(
            root.path().join(".qboot/knowledge/inputs.json"),
            initial().unwrap(),
        )
        .unwrap();
        root
    }
    const AT: &str = "2026-11-06T13:00:00Z";
    #[test]
    fn unrecorded_event_after_an_intent_is_preserved_and_cannot_be_adopted() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        let request = InformationRequest::new("a", "INFO-a", None, "Same input.").unwrap();
        store.input_fault.set(Some(Fault::Intent));
        assert!(
            store
                .commit_information(&request, "Same input.", AT, &BTreeMap::new())
                .is_err()
        );
        let mut foreign = store.input_intent().unwrap().unwrap().event;
        foreign.body.request.request_id = "foreign".into();
        foreign.body.request_sha256 = foreign.body.request.sha256().unwrap();
        foreign.id = json_hash(&foreign.body).unwrap();
        let directory = store.input_directory(true).unwrap().unwrap();
        let name = format!("{:020}-{}.json", foreign.body.sequence, foreign.id);
        let bytes = serde_json::to_vec(&foreign).unwrap();
        directory.publish(&name, &bytes).unwrap();
        let before = store.input_checkpoint().unwrap();
        assert!(store.recover_typed_inputs().is_err());
        assert_eq!(store.input_checkpoint().unwrap(), before);
        assert!(store.input_intent().unwrap().is_some());
        assert_eq!(directory.read(&name, EVENT_BYTES).unwrap(), bytes);
    }
    #[test]
    fn known_missing_or_malformed_input_checkpoints_are_never_recreated() {
        for malformed in [false, true] {
            let root = activated();
            let store = Store::open_write(root.path()).unwrap();
            let path = root.path().join(".qboot/knowledge/inputs.json");
            if malformed {
                std::fs::write(&path, b"{invalid checkpoint").unwrap();
            } else {
                std::fs::remove_file(&path).unwrap();
            }
            assert!(store.recover_typed_inputs().is_err());
            assert!(store.typed_inputs().is_err());
            if malformed {
                assert_eq!(std::fs::read(path).unwrap(), b"{invalid checkpoint");
            } else {
                assert!(!path.exists());
            }
        }
    }
    #[test]
    fn linked_or_special_input_metadata_cannot_redirect_or_block_access() {
        use std::os::unix::fs::symlink;
        let root = activated();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("keep");
        std::fs::write(&target, "retain outside").unwrap();
        let store = Store::open_write(root.path()).unwrap();
        let pending = root.path().join(".qboot/knowledge/input-pending.json");
        symlink(&target, &pending).unwrap();
        assert!(store.typed_inputs().is_err());
        assert!(store.recover_typed_inputs().is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "retain outside");
        std::fs::remove_file(&pending).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&pending)
                .status()
                .unwrap()
                .success()
        );
        assert!(store.typed_inputs().is_err());
        assert!(store.recover_typed_inputs().is_err());
    }
    #[test]
    fn each_interrupted_input_commit_recovers_only_its_recorded_request_once() {
        for fault in [
            Fault::Capture,
            Fault::Intent,
            Fault::Event,
            Fault::Checkpoint,
            Fault::Cleanup,
        ] {
            let root = activated();
            let mut store = Store::open_write(root.path()).unwrap();
            let request =
                InformationRequest::new("a", "INFO-a", None, "Retain this exact message.").unwrap();
            store.input_fault.set(Some(fault));
            assert!(
                store
                    .commit_information(
                        &request,
                        "Retain this exact message.",
                        AT,
                        &BTreeMap::new()
                    )
                    .is_err(),
                "{fault:?}"
            );
            drop(store);
            let readonly = Store::open_read(root.path()).unwrap();
            if matches!(fault, Fault::Intent | Fault::Event | Fault::Checkpoint) {
                assert!(readonly.typed_inputs().is_err());
            } else {
                assert_eq!(
                    readonly.typed_inputs().unwrap().sequence,
                    if fault == Fault::Cleanup { 1 } else { 0 }
                );
            }
            drop(readonly);
            let mut store = Store::open_write(root.path()).unwrap();
            let (committed, view) = store
                .commit_information(
                    &request,
                    "Retain this exact message.",
                    "2026-11-06T13:01:00Z",
                    &BTreeMap::new(),
                )
                .unwrap();
            assert_eq!(view.sequence, 1);
            assert_eq!(view.requests["a"], committed);
            let (again, current) = store
                .commit_information(&request, "Retain this exact message.", AT, &BTreeMap::new())
                .unwrap();
            assert_eq!(again, committed);
            assert_eq!(current, view);
            assert!(
                !root
                    .path()
                    .join(".qboot/knowledge/input-pending.json")
                    .exists()
            );
        }
    }
    #[test]
    fn authority_drift_after_event_preserves_the_old_checkpoint_and_pending_intent() {
        let root = activated();
        let authority_path = root.path().join("authority.txt");
        std::fs::write(&authority_path, "original").unwrap();
        let file = crate::fsio::confined::inspect(root.path(), "authority.txt", 100)
            .unwrap()
            .unwrap();
        let authority = BTreeMap::from([(
            "authority.txt".into(),
            crate::execution::publication::metadata_token(&file),
        )]);
        let mut store = Store::open_write(root.path()).unwrap();
        let before = store.input_checkpoint().unwrap();
        let request = InformationRequest::new("a", "INFO-a", None, "Retained message.").unwrap();
        store.input_fault.set(Some(Fault::Event));
        assert!(
            store
                .commit_information(&request, "Retained message.", AT, &authority)
                .is_err()
        );
        std::fs::write(&authority_path, "foreign").unwrap();
        drop(store);
        assert!(
            Store::open_read(root.path())
                .unwrap()
                .typed_inputs()
                .is_err()
        );
        let mut store = Store::open_write(root.path()).unwrap();
        assert!(
            store
                .commit_information(&request, "Retained message.", AT, &authority)
                .is_err()
        );
        assert_eq!(store.input_checkpoint().unwrap(), before);
        assert!(store.input_intent().unwrap().is_some());
        assert_eq!(std::fs::read_to_string(&authority_path).unwrap(), "foreign");
        std::fs::write(authority_path, "original").unwrap();
        assert_eq!(
            store
                .commit_information(&request, "Retained message.", AT, &authority)
                .unwrap()
                .1
                .sequence,
            1
        );
    }
    #[test]
    fn held_project_descriptor_cannot_be_redirected_by_replacing_its_old_path() {
        let outer = tempfile::tempdir().unwrap();
        let project = outer.path().join("project");
        std::fs::create_dir(&project).unwrap();
        let mut store = Store::open_write(&project).unwrap();
        std::fs::write(
            project.join(".qboot/knowledge/inputs.json"),
            initial().unwrap(),
        )
        .unwrap();
        std::fs::write(project.join("authority.txt"), "held original").unwrap();
        let file = crate::fsio::confined::inspect(&project, "authority.txt", 100)
            .unwrap()
            .unwrap();
        let authority = BTreeMap::from([(
            "authority.txt".into(),
            crate::execution::publication::metadata_token(&file),
        )]);
        let held = outer.path().join("held");
        std::fs::rename(&project, &held).unwrap();
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join("authority.txt"), "replacement").unwrap();
        let request =
            InformationRequest::new("a", "INFO-a", None, "Only the held project.").unwrap();
        assert_eq!(
            store
                .commit_information(&request, "Only the held project.", AT, &authority)
                .unwrap()
                .1
                .sequence,
            1
        );
        assert!(!project.join(".qboot").exists());
        assert_eq!(
            std::fs::read_to_string(project.join("authority.txt")).unwrap(),
            "replacement"
        );
        assert_eq!(
            Store::open_read(&held)
                .unwrap()
                .typed_inputs()
                .unwrap()
                .sequence,
            1
        );
    }
    #[test]
    fn a_new_committed_event_has_a_new_citation_version_even_when_raw_receipt_is_reused() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        let request = InformationRequest::new("a", "INFO-a", None, "Same statement.").unwrap();
        let (first, before) = store
            .commit_information(&request, "Same statement.", AT, &BTreeMap::new())
            .unwrap();
        let request =
            InformationRequest::new("b", "INFO-a", Some(&first.event_id), "Same statement.")
                .unwrap();
        let (_, after) = store
            .commit_information(
                &request,
                "Same statement.",
                "2026-11-06T13:01:00Z",
                &BTreeMap::new(),
            )
            .unwrap();
        let (source_id, a) = before.current.iter().next().unwrap();
        let b = &after.current[source_id];
        assert_eq!(a.receipt_id, b.receipt_id);
        assert_eq!(a.content_version, b.content_version);
        assert_ne!(a.event_id, b.event_id);
        assert_ne!(
            a.evidence_version(source_id).unwrap(),
            b.evidence_version(source_id).unwrap()
        );
    }
    #[test]
    fn admission_cannot_append_an_event_that_exceeds_reopening_budget() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        store.input_replay_limit = 20 * 1024;
        let text = "x".repeat(4096);
        let a = InformationRequest::new("a", "INFO-a", None, &text).unwrap();
        let (_, before) = store
            .commit_information(&a, &text, AT, &BTreeMap::new())
            .unwrap();
        let text = "y".repeat(4096);
        let b = InformationRequest::new("b", "INFO-b", None, &text).unwrap();
        assert!(
            store
                .commit_information(&b, &text, AT, &BTreeMap::new())
                .is_err(),
            "accepted a journal that cannot reopen under its active budget"
        );
        assert_eq!(store.typed_inputs().unwrap(), before);
        assert!(
            !root
                .path()
                .join(".qboot/knowledge/input-pending.json")
                .exists()
        );
    }
    #[test]
    fn repeated_receipts_do_not_allow_a_fabricated_original_byte_count() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        let a = InformationRequest::new("a", "INFO-a", None, "Same input.").unwrap();
        let (first, _) = store
            .commit_information(&a, "Same input.", AT, &BTreeMap::new())
            .unwrap();
        let b =
            InformationRequest::new("b", "INFO-a", Some(&first.event_id), "Same input.").unwrap();
        let (_, mut view) = store
            .commit_information(&b, "Same input.", AT, &BTreeMap::new())
            .unwrap();
        let directory = store.input_directory(false).unwrap().unwrap();
        let name = directory.names().unwrap().pop().unwrap();
        let mut event: InputEvent =
            serde_json::from_slice(&directory.read(&name, EVENT_BYTES).unwrap()).unwrap();
        let old = event.id.clone();
        event.body.request.raw_bytes -= 1;
        event.body.request_sha256 = event.body.request.sha256().unwrap();
        event.id = json_hash(&event.body).unwrap();
        view.head = Some(event.id.clone());
        view.current
            .values_mut()
            .find(|e| e.event_id == old)
            .unwrap()
            .event_id = event.id.clone();
        view.requests.get_mut("b").unwrap().event_id = event.id.clone();
        view.requests.get_mut("b").unwrap().request_sha256 = event.body.request_sha256.clone();
        std::fs::remove_file(root.path().join(".qboot/knowledge/input-events").join(name)).unwrap();
        std::fs::write(
            root.path()
                .join(".qboot/knowledge/input-events")
                .join(format!("{:020}-{}.json", event.body.sequence, event.id)),
            serde_json::to_vec(&event).unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.path().join(".qboot/knowledge/inputs.json"),
            encode(InputCheckpoint::of(&view).unwrap()).unwrap(),
        )
        .unwrap();
        assert!(
            store.typed_inputs().is_err(),
            "rehashed metadata falsely described its retained raw input"
        );
    }
    #[test]
    fn information_events_are_committed_and_idempotency_precedes_later_predecessors() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        let a =
            InformationRequest::new("request-a", "INFO-a", None, "Original information.").unwrap();
        let (first, _) = store
            .commit_information(&a, "Original information.", AT, &BTreeMap::new())
            .unwrap();
        let b = InformationRequest::new(
            "request-b",
            "INFO-a",
            Some(&first.event_id),
            "Corrected information.",
        )
        .unwrap();
        let (_, second) = store
            .commit_information(&b, "Corrected information.", AT, &BTreeMap::new())
            .unwrap();
        let (replayed, current) = store
            .commit_information(&a, "Original information.", AT, &BTreeMap::new())
            .unwrap();
        assert_eq!(replayed, first);
        assert_eq!(current, second);
        assert_eq!(current.sequence, 2);
        drop(store);
        assert_eq!(
            Store::open_read(root.path())
                .unwrap()
                .typed_inputs()
                .unwrap(),
            second
        );
    }
    #[test]
    fn conflicting_request_ids_stale_predecessors_and_unactivated_stores_are_refused() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        let a =
            InformationRequest::new("request-a", "INFO-a", None, "Original information.").unwrap();
        let (_, before) = store
            .commit_information(&a, "Original information.", AT, &BTreeMap::new())
            .unwrap();
        for request in [
            InformationRequest::new("request-a", "INFO-a", None, "Different payload.").unwrap(),
            InformationRequest::new("request-b", "INFO-a", None, "Different payload.").unwrap(),
        ] {
            assert!(
                store
                    .commit_information(&request, "Different payload.", AT, &BTreeMap::new())
                    .is_err()
            );
        }
        assert_eq!(store.typed_inputs().unwrap(), before);
        let other = tempfile::tempdir().unwrap();
        let mut unactivated = Store::open_write(other.path()).unwrap();
        assert!(unactivated.typed_inputs().is_err());
        assert!(
            unactivated
                .commit_information(&a, "Original information.", AT, &BTreeMap::new())
                .is_err()
        );
        assert!(!other.path().join(".qboot/knowledge/inputs.json").exists());
    }
    #[test]
    fn uncommitted_capture_is_not_an_input_and_known_anchor_or_tail_loss_is_detected() {
        let root = activated();
        let mut store = Store::open_write(root.path()).unwrap();
        let source = TextSource::capture(
            InputOrigin::Information {
                input_id: "orphan".into(),
            },
            "Retained but not committed.",
            AT,
        )
        .unwrap();
        store.capture_text(&source).unwrap();
        assert!(store.typed_inputs().unwrap().current.is_empty());
        let request = InformationRequest::new("request-a", "INFO-a", None, "Committed.").unwrap();
        store
            .commit_information(&request, "Committed.", AT, &BTreeMap::new())
            .unwrap();
        drop(store);
        let events = root.path().join(".qboot/knowledge/input-events");
        let file = std::fs::read_dir(&events)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        std::fs::remove_file(file).unwrap();
        assert!(
            Store::open_read(root.path())
                .unwrap()
                .typed_inputs()
                .is_err()
        );
    }
}
