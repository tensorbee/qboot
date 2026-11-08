//! Durable presence anchors. A before/after intent precedes the journal commit;
//! recovery accepts only those exact states, never an observed new baseline.
use super::*;
use serde::de::DeserializeOwned;

pub const PATH: &str = ".qboot/knowledge/documents.json";
const NAME: &str = "documents.json";
const PENDING: &str = "documents-pending.json";
const LIMIT: usize = 16 * 1024;
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    Intent,
    Journal,
    Checkpoint,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    version: u32,
    presence_head: Option<String>,
    presence_sequence: u64,
    capture_head: Option<String>,
    capture_sequence: usize,
    inventory_sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    version: u32,
    before: Checkpoint,
    after: Checkpoint,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    sha256: String,
    body: T,
}
fn encode<T: Serialize>(body: T) -> Result<Vec<u8>, CoreError> {
    let sha256 = json_hash(&body)?;
    let bytes = serde_json::to_vec(&Envelope { sha256, body }).map_err(io)?;
    if bytes.len() > LIMIT {
        return Err(error("document checkpoint exceeds its byte limit"));
    }
    Ok(bytes)
}
fn decode<T: Serialize + DeserializeOwned>(bytes: &[u8]) -> Result<T, CoreError> {
    let envelope: Envelope<T> = serde_json::from_slice(bytes).map_err(io)?;
    if envelope.sha256 != json_hash(&envelope.body)? {
        return Err(error("document checkpoint digest mismatch"));
    }
    Ok(envelope.body)
}
impl Checkpoint {
    fn empty() -> Result<Self, CoreError> {
        Ok(Self {
            version: 1,
            presence_head: None,
            presence_sequence: 0,
            capture_head: None,
            capture_sequence: 0,
            inventory_sha256: json_hash(&Inventory::default())?,
        })
    }
    fn of(store: &Store, inventory: &Inventory) -> Result<Self, CoreError> {
        let capture_sequence = match &inventory.capture_head {
            None => 0,
            Some(head) => store
                .history
                .iter()
                .position(|r| &r.id == head)
                .map(|n| n + 1)
                .ok_or_else(|| error("checkpoint capture prefix is missing"))?,
        };
        Ok(Self {
            version: 1,
            presence_head: inventory.head.clone(),
            presence_sequence: inventory.sequence,
            capture_head: inventory.capture_head.clone(),
            capture_sequence,
            inventory_sha256: json_hash(inventory)?,
        })
    }
    fn validate(&self) -> Result<(), CoreError> {
        if self.version != 1
            || !digest(&self.inventory_sha256)
            || self.presence_head.as_ref().is_some_and(|h| !digest(h))
            || self.capture_head.as_ref().is_some_and(|h| !digest(h))
            || self.presence_head.is_none() != (self.presence_sequence == 0)
            || self.capture_head.is_none() != (self.capture_sequence == 0)
            || self.capture_sequence > MAX_RECEIPTS
            || self.presence_sequence > MAX_RECEIPTS as u64
        {
            return Err(error("document checkpoint fields are invalid"));
        }
        Ok(())
    }
    fn require(&self, store: &Store, inventory: &Inventory) -> Result<(), CoreError> {
        self.validate()?;
        if self != &Self::of(store, inventory)? {
            return Err(error(
                "document history differs from its durable checkpoint",
            ));
        }
        // Additional captures retained after an interrupted scan do not become
        // live documents. The anchored prefix must still be present and exact.
        if self.capture_sequence > store.history.len()
            || (self.capture_sequence > 0
                && store.history.get(self.capture_sequence - 1).map(|r| &r.id)
                    != self.capture_head.as_ref())
        {
            return Err(error(
                "document capture checkpoint was truncated or changed",
            ));
        }
        Ok(())
    }
}
pub fn initial() -> Result<String, CoreError> {
    String::from_utf8(encode(Checkpoint::empty()?)?).map_err(io)
}
impl Directory {
    fn remove_checkpoint_intent(&self) -> Result<(), CoreError> {
        rustix::fs::unlinkat(&self.0, PENDING, AtFlags::empty()).map_err(io)?;
        rustix::fs::fsync(&self.0).map_err(io)
    }
    fn replace_checkpoint(&self, before: &Checkpoint, after: &Checkpoint) -> Result<(), CoreError> {
        let temp = format!(
            ".checkpoint-{}-{}",
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let bytes = encode(after)?;
        let result = (|| {
            let mut file = self.file(&temp, OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL)?;
            file.write_all(&bytes).map_err(io)?;
            file.sync_all().map_err(io)?;
            if decode::<Checkpoint>(&self.read(NAME, LIMIT)?)? != *before {
                return Err(error("document checkpoint changed before publication"));
            }
            rustix::fs::renameat(&self.0, temp.as_str(), &self.0, NAME).map_err(io)?;
            rustix::fs::fsync(&self.0).map_err(io)?;
            if self.read(NAME, LIMIT)? != bytes {
                return Err(error("document checkpoint changed during publication"));
            }
            Ok(())
        })();
        match rustix::fs::unlinkat(&self.0, temp.as_str(), AtFlags::empty()) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(io(e)),
        }
        result
    }
}
impl Store {
    fn checkpoint(&self) -> Result<Checkpoint, CoreError> {
        let value: Checkpoint = decode(&self.base.read(NAME, LIMIT)?)?;
        value.validate()?;
        Ok(value)
    }
    fn checkpoint_intent(&self) -> Result<Option<Intent>, CoreError> {
        match self.base.file(PENDING, OFlags::RDONLY) {
            Ok(_) => {}
            Err(_) => {
                // Distinguish absence from links, unreadable files and special entries.
                match rustix::fs::statat(&self.base.0, PENDING, AtFlags::SYMLINK_NOFOLLOW) {
                    Err(rustix::io::Errno::NOENT) => return Ok(None),
                    Ok(_) | Err(_) => {
                        return Err(error("document checkpoint intent is not readable"));
                    }
                }
            }
        }
        let intent: Intent = decode(&self.base.read(PENDING, LIMIT)?)?;
        intent.before.validate()?;
        intent.after.validate()?;
        if intent.version != 1
            || intent.before.presence_sequence.checked_add(1)
                != Some(intent.after.presence_sequence)
            || intent.before.presence_head == intent.after.presence_head
            || intent.before.capture_sequence > intent.after.capture_sequence
        {
            return Err(error("document checkpoint intent has invalid transitions"));
        }
        Ok(Some(intent))
    }
    /// Read-only inspection never repairs metadata or adopts an unanchored tip.
    pub fn tracked_inventory(&self) -> Result<Inventory, CoreError> {
        self.require_capture_prefix()?;
        self.checkpoint_inventory()
    }
    /// Existing exact checkpoint recovery, used only in an isolated restore
    /// verification copy. No fresh scan or source adoption is performed.
    pub(crate) fn recover_transport_checkpoint(&self) -> Result<Inventory, CoreError> {
        self.require_capture_prefix()?;
        self.recover_checkpoint()
    }
    fn checkpoint_inventory(&self) -> Result<Inventory, CoreError> {
        if self.checkpoint_intent()?.is_some() {
            return Err(error("document checkpoint needs writable recovery"));
        }
        let checkpoint = self.checkpoint()?;
        let inventory = self.inventory(checkpoint.presence_head.as_deref())?;
        checkpoint.require(self, &inventory)?;
        Ok(inventory)
    }
    fn recover_checkpoint(&self) -> Result<Inventory, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        let current = self.checkpoint()?;
        if let Some(intent) = self.checkpoint_intent()? {
            let actual = self.inventory(None)?;
            if actual.head == intent.before.presence_head && current == intent.before {
                intent.before.require(self, &actual)?;
            } else if actual.head == intent.after.presence_head
                && (current == intent.before || current == intent.after)
            {
                intent.after.require(self, &actual)?;
                if current == intent.before {
                    self.base.replace_checkpoint(&current, &intent.after)?;
                }
                #[cfg(test)]
                self.checkpoint_fault(Fault::Checkpoint)?;
            } else {
                return Err(error(
                    "document recovery found an unrecorded checkpoint or journal state",
                ));
            }
            self.base.remove_checkpoint_intent()?;
        }
        self.checkpoint_inventory()
    }
    /// `require_authority` checks ownership/approval metadata only. The journal
    /// invokes it under its generation fence; it must not acquire WatchEpoch.
    pub fn refresh_tracked_documents(
        &mut self,
        owned: &BTreeMap<String, String>,
        epoch: &WatchEpoch,
        limits: &crate::knowledge::scan::Limits,
        at: &str,
        require_authority: impl Fn() -> Result<(), CoreError>,
    ) -> Result<Inventory, CoreError> {
        let prior = self.recover_checkpoint()?;
        require_authority()?;
        let before = self.checkpoint()?;
        // Keep the checkpoint writer independent of the mutable Store borrow;
        // it still holds the same descriptor and Store's exclusive writer lock.
        let base = self.base.child(".", false)?;
        #[cfg(test)]
        let fault = self.checkpoint_fault.get();
        self.refresh_documents_with_intent(
            owned,
            epoch,
            limits,
            at,
            || Ok(()),
            |previous, next, capture_sequence| {
                if previous != &prior {
                    return Err(error("document predecessor changed before commit"));
                }
                require_authority()?;
                let after = Checkpoint {
                    version: 1,
                    presence_head: next.head.clone(),
                    presence_sequence: next.sequence,
                    capture_head: next.capture_head.clone(),
                    capture_sequence,
                    inventory_sha256: json_hash(next)?,
                };
                after.validate()?;
                base.publish(
                    PENDING,
                    &encode(Intent {
                        version: 1,
                        before: before.clone(),
                        after,
                    })?,
                )?;
                #[cfg(test)]
                if fault == Some(Fault::Intent) {
                    return Err(error("injected checkpoint failure after intent"));
                }
                Ok(())
            },
        )?;
        #[cfg(test)]
        self.checkpoint_fault(Fault::Journal)?;
        let inventory = self.recover_checkpoint()?;
        require_authority()?;
        Ok(inventory)
    }
    #[cfg(test)]
    fn checkpoint_fault(&self, boundary: Fault) -> Result<(), CoreError> {
        if self.checkpoint_fault.get() == Some(boundary) {
            self.checkpoint_fault.set(None);
            return Err(error("injected document checkpoint interruption"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::knowledge::scan::Limits;
    use std::{cell::Cell, fs};
    const AT: &str = "2026-11-06T12:00:00Z";
    #[test]
    fn cancellation_at_the_final_guard_preserves_the_live_checkpoint() {
        let root = root();
        let mut store = Store::open_write(root.path()).unwrap();
        let before = store.tracked_inventory().unwrap();
        let calls = Cell::new(0usize);
        let cancel = tokio_util::sync::CancellationToken::new();
        let result = store.refresh_tracked_documents(
            &BTreeMap::new(),
            &WatchEpoch::default(),
            &Limits::default(),
            AT,
            || {
                calls.set(calls.get() + 1);
                if calls.get() == 2 {
                    cancel.cancel();
                }
                if cancel.is_cancelled() {
                    return Err(error("cancelled at final guard"));
                }
                Ok(())
            },
        );
        assert!(result.is_err());
        assert_eq!(calls.get(), 2, "did not reach the fenced commit guard");
        assert_eq!(store.tracked_inventory().unwrap(), before);
        assert!(
            !store.current().is_empty(),
            "raw evidence can remain without becoming live"
        );
        drop(store);
        assert_eq!(
            Store::open_read(root.path())
                .unwrap()
                .tracked_inventory()
                .unwrap(),
            before
        );
    }
    fn root() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("docs")).unwrap();
        fs::create_dir_all(root.path().join(".qboot/knowledge")).unwrap();
        fs::write(root.path().join(PATH), initial().unwrap()).unwrap();
        fs::write(root.path().join("docs/a.txt"), "Retained source.\n").unwrap();
        root
    }
    #[test]
    fn reopening_recovers_each_exact_document_checkpoint_boundary() {
        for fault in [Fault::Intent, Fault::Journal, Fault::Checkpoint] {
            let root = root();
            let mut store = Store::open_write(root.path()).unwrap();
            store.checkpoint_fault.set(Some(fault));
            assert!(
                store
                    .refresh_tracked_documents(
                        &BTreeMap::new(),
                        &WatchEpoch::default(),
                        &Limits::default(),
                        AT,
                        || Ok(())
                    )
                    .is_err()
            );
            assert!(
                root.path()
                    .join(".qboot/knowledge/documents-pending.json")
                    .is_file()
            );
            drop(store);
            let mut store = Store::open_write(root.path()).unwrap();
            let result = store
                .refresh_tracked_documents(
                    &BTreeMap::new(),
                    &WatchEpoch::default(),
                    &Limits::default(),
                    AT,
                    || Ok(()),
                )
                .unwrap();
            assert_eq!(result.documents.len(), 1);
            assert_eq!(
                result.sequence, 1,
                "recovery never repeats a committed change"
            );
            assert_eq!(store.current().len(), 1);
            assert!(
                !root
                    .path()
                    .join(".qboot/knowledge/documents-pending.json")
                    .exists()
            );
            assert_eq!(store.tracked_inventory().unwrap(), result);
        }
    }
    #[test]
    fn uncertain_presence_publication_keeps_a_recoverable_exact_intent() {
        for fault in [
            PublishFault::AfterLink,
            PublishFault::AfterSync,
            PublishFault::Cleanup,
        ] {
            let root = root();
            let mut store = Store::open_write(root.path()).unwrap();
            store.presence_fault = Some(fault);
            assert!(
                store
                    .refresh_tracked_documents(
                        &BTreeMap::new(),
                        &WatchEpoch::default(),
                        &Limits::default(),
                        AT,
                        || Ok(())
                    )
                    .is_err()
            );
            drop(store);
            let mut store = Store::open_write(root.path()).unwrap();
            let result = store
                .refresh_tracked_documents(
                    &BTreeMap::new(),
                    &WatchEpoch::default(),
                    &Limits::default(),
                    AT,
                    || Ok(()),
                )
                .unwrap();
            assert_eq!(result.sequence, 1);
            assert_eq!(result.documents.len(), 1);
        }
    }
    #[test]
    fn a_changed_checkpoint_or_foreign_intent_is_preserved_and_never_adopted() {
        let root = root();
        let mut store = Store::open_write(root.path()).unwrap();
        store.checkpoint_fault.set(Some(Fault::Journal));
        assert!(
            store
                .refresh_tracked_documents(
                    &BTreeMap::new(),
                    &WatchEpoch::default(),
                    &Limits::default(),
                    AT,
                    || Ok(())
                )
                .is_err()
        );
        drop(store);
        let path = root.path().join(PATH);
        let foreign = b"{outside edit}";
        fs::write(&path, foreign).unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        assert!(
            store
                .refresh_tracked_documents(
                    &BTreeMap::new(),
                    &WatchEpoch::default(),
                    &Limits::default(),
                    AT,
                    || Ok(())
                )
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), foreign);
        assert!(
            root.path()
                .join(".qboot/knowledge/documents-pending.json")
                .exists()
        );
    }
    #[test]
    fn failed_authority_preserves_liveness_and_read_only_inspection_writes_nothing() {
        let root = root();
        let mut store = Store::open_write(root.path()).unwrap();
        let calls = Cell::new(0);
        assert!(
            store
                .refresh_tracked_documents(
                    &BTreeMap::new(),
                    &WatchEpoch::default(),
                    &Limits::default(),
                    AT,
                    || {
                        calls.set(calls.get() + 1);
                        if calls.get() == 2 {
                            Err(error("authority changed"))
                        } else {
                            Ok(())
                        }
                    }
                )
                .is_err()
        );
        assert!(store.tracked_inventory().unwrap().documents.is_empty());
        assert_eq!(
            store.current().len(),
            1,
            "failed scans can retain evidence without declaring liveness"
        );
        let result = store
            .refresh_tracked_documents(
                &BTreeMap::new(),
                &WatchEpoch::default(),
                &Limits::default(),
                AT,
                || Ok(()),
            )
            .unwrap();
        drop(store);
        let checkpoint = fs::read(root.path().join(PATH)).unwrap();
        let mut read = Store::open_read(root.path()).unwrap();
        assert_eq!(read.tracked_inventory().unwrap(), result);
        assert!(matches!(
            read.refresh_tracked_documents(
                &BTreeMap::new(),
                &WatchEpoch::default(),
                &Limits::default(),
                AT,
                || Ok(())
            ),
            Err(CoreError::ReadOnly)
        ));
        assert_eq!(fs::read(root.path().join(PATH)).unwrap(), checkpoint);
    }
}
