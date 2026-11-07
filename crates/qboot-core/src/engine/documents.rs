//! Reconcile documents after a debounced watcher batch, using evidenced
//! ownership. Captures do not approve design or trigger a model call here.
use super::*;
use crate::knowledge::{
    scan::Limits,
    store::{Inventory, Store, WatchStamp},
};

pub(super) struct Observation {
    inventory: Inventory,
    stamp: WatchStamp,
}
impl Engine {
    fn require_document_watch(&self) -> Result<(), CoreError> {
        if *self
            .inner
            .watch_health
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            != watch::Health::Ready
        {
            return Err(CoreError::Refused(
                "document watching is not ready; the last inventory was preserved".into(),
            ));
        }
        Ok(())
    }
    /// A bounded reconciliation, never a claim of an atomic filesystem snapshot.
    /// New projects opt in during initialization; legacy adoption is separate.
    pub fn refresh_document_inventory(&self) -> Result<Inventory, CoreError> {
        self.writable()?;
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.require_document_watch()?;
        let project = Project::load(self.root())?;
        if project.state.project.knowledge_version != Some(1) {
            return Err(CoreError::Refused(
                "document tracking has not been activated for this project".into(),
            ));
        }
        let catalogue = project.catalogue.as_ref().ok_or_else(|| {
            CoreError::Refused("document tracking requires evidenced artefact ownership".into())
        })?;
        catalogue.require_current(self.root(), &project.state)?;
        let owned = catalogue
            .managed_hashes()
            .into_iter()
            .filter(|(path, _)| path.starts_with("docs/"))
            .collect();
        let stamp = self.inner.knowledge_epoch.stamp()?;
        let mut store = Store::open_write(self.root())?;
        let inventory = store.refresh_tracked_documents(
            &owned,
            &self.inner.knowledge_epoch,
            &Limits::default(),
            &now_rfc3339(),
            // The store holds its epoch fence while checking this closure.
            // Do not acquire watcher health or epoch locks here.
            || catalogue.require_current(self.root(), &project.state),
        )?;
        catalogue.require_current(self.root(), &project.state)?;
        self.inner.knowledge_epoch.require_unchanged(&stamp)?;
        self.require_document_watch()?;
        *self
            .inner
            .documents
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Observation {
            inventory: inventory.clone(),
            stamp,
        });
        self.bump();
        self.emit(Event::DocumentsChanged);
        Ok(inventory)
    }
    /// Last stable observation, with live watcher/authority/history guards.
    /// Proposal acceptance must still rescan and revalidate its exact sources.
    pub fn observed_documents(&self) -> Result<Inventory, CoreError> {
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.require_document_watch()?;
        let observed = self
            .inner
            .documents
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let observed = observed
            .as_ref()
            .ok_or_else(|| CoreError::Refused("documents have not been reconciled".into()))?;
        self.inner
            .knowledge_epoch
            .require_unchanged(&observed.stamp)?;
        let project = Project::load(self.root())?;
        let catalogue = project
            .catalogue
            .as_ref()
            .ok_or_else(|| CoreError::Refused("document ownership is unavailable".into()))?;
        catalogue.require_current(self.root(), &project.state)?;
        let owned: BTreeMap<_, _> = catalogue
            .managed_hashes()
            .into_iter()
            .filter(|(path, _)| path.starts_with("docs/"))
            .collect();
        let bytes = serde_json::to_vec(&owned).map_err(|e| CoreError::Refused(e.to_string()))?;
        if observed.inventory.ownership_sha256.as_deref()
            != Some(crate::hash::sha256_hex(&bytes).as_str())
        {
            return Err(CoreError::Refused(
                "document ownership changed; reconcile again".into(),
            ));
        }
        let store = Store::open_read(self.root())?;
        if store.tracked_inventory()? != observed.inventory {
            return Err(CoreError::Refused(
                "document history changed after observation".into(),
            ));
        }
        self.inner
            .knowledge_epoch
            .require_unchanged(&observed.stamp)?;
        Ok(observed.inventory.clone())
    }
    /// One bounded extraction job at a time. No publication or store lock is
    /// held while the child parses; all evidence is revalidated before attaching
    /// its result to the live document inventory. The app supplies the trusted
    /// bundled worker, never an executable nominated by project content.
    pub async fn extract_document(
        &self,
        path: &str,
        worker: &crate::knowledge::extractor::PinnedWorker,
        policy: &crate::knowledge::extractor::Policy,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Inventory, CoreError> {
        self.writable()?;
        let inventory = self.observed_documents()?;
        let entry = inventory.documents.get(path).ok_or_else(|| {
            CoreError::Refused("document is not in the observed inventory".into())
        })?;
        self.extract_selected_document(
            &super::source_views::SourceSelection {
                path: path.into(),
                receipt: entry.receipt.clone(),
                inventory_head: inventory.head,
            },
            worker,
            policy,
            cancel,
        )
        .await
    }
    /// The IPC-facing operation binds admission to the version the user selected.
    pub async fn extract_selected_document(
        &self,
        selection: &super::source_views::SourceSelection,
        worker: &crate::knowledge::extractor::PinnedWorker,
        policy: &crate::knowledge::extractor::Policy,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Result<Inventory, CoreError> {
        self.writable()?;
        let _job = self
            .inner
            .document_job
            .try_acquire()
            .map_err(|_| CoreError::Refused("another document extraction is running".into()))?;
        let inventory = self.observed_documents()?;
        let stamp = self.inner.knowledge_epoch.stamp()?;
        if self.observed_documents()? != inventory {
            return Err(CoreError::Refused(
                "documents changed before extraction".into(),
            ));
        }
        let entry = inventory.documents.get(&selection.path).ok_or_else(|| {
            CoreError::Refused("document is not in the observed inventory".into())
        })?;
        if selection.inventory_head != inventory.head || selection.receipt != entry.receipt {
            return Err(CoreError::Refused(
                "selected document version changed; refresh before extracting".into(),
            ));
        }
        let project = Project::load(self.root())?;
        let catalogue = project
            .catalogue
            .as_ref()
            .ok_or_else(|| CoreError::Refused("document ownership is unavailable".into()))?;
        catalogue.require_current(self.root(), &project.state)?;
        let (receipt, raw) = Store::open_read(self.root())?.binary_input(&entry.receipt)?;
        let source = worker
            .extract(&receipt, &raw, policy, cancel.clone())
            .await?;
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if cancel.is_cancelled() {
            return Err(CoreError::Refused(
                "document extraction was cancelled".into(),
            ));
        }
        self.require_document_watch()?;
        self.inner.knowledge_epoch.require_unchanged(&stamp)?;
        catalogue.require_current(self.root(), &project.state)?;
        let owned = catalogue
            .managed_hashes()
            .into_iter()
            .filter(|(path, _)| path.starts_with("docs/"))
            .collect();
        let mut store = Store::open_write(self.root())?;
        if store.tracked_inventory()? != inventory {
            return Err(CoreError::Refused(
                "document history changed during extraction".into(),
            ));
        }
        // Captures retain evidence first. Only the fenced, twice-scanned and
        // checkpointed presence commit below can make it a live extracted source.
        store.capture_extracted(&source, &source.extractor)?;
        let next = store.refresh_tracked_documents(
            &owned,
            &self.inner.knowledge_epoch,
            &Limits::default(),
            &now_rfc3339(),
            || {
                // Cancellation is admitted at this final publication guard.
                // Once a commit passes it, finish its checkpoint/cache consistently.
                if cancel.is_cancelled() {
                    return Err(CoreError::Refused(
                        "document extraction was cancelled before publication".into(),
                    ));
                }
                catalogue.require_current(self.root(), &project.state)
            },
        )?;
        catalogue.require_current(self.root(), &project.state)?;
        self.inner.knowledge_epoch.require_unchanged(&stamp)?;
        self.require_document_watch()?;
        *self
            .inner
            .documents
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Observation {
            inventory: next.clone(),
            stamp,
        });
        self.bump();
        self.emit(Event::DocumentsChanged);
        Ok(next)
    }
    pub(super) fn reconcile_watched_documents(&self, paths: &BTreeSet<PathBuf>, full: bool) {
        if self.read_only() || self.project().state.project.knowledge_version != Some(1) {
            return;
        }
        let relevant = full
            || paths.iter().any(|path| {
                path == self.root()
                    || self.root().starts_with(path)
                    || path
                        .strip_prefix(self.root())
                        .is_ok_and(|rel| rel.starts_with("docs") || rel == Path::new(STATE))
            });
        if relevant && let Err(error) = self.refresh_document_inventory() {
            self.emit(Event::Notice {
                level: NoticeLevel::Warning,
                text: format!("Document tracking paused: {error}"),
            });
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        init::{self, InitOptions},
        intake::{self, IntakeAnswers, IntakeDefaults},
        knowledge::store::checkpoint,
    };
    use std::fs;
    fn initialized() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let intake = intake::resolve(
            &IntakeAnswers {
                purpose: Some("Document reconciliation".into()),
                users: vec!["Developer".into()],
                project_type: Some("cli".into()),
                ..Default::default()
            },
            &IntakeDefaults::for_folder("documents"),
        )
        .unwrap();
        init::init(root.path(), &intake, &InitOptions::default()).unwrap();
        fs::create_dir_all(root.path().join("docs/uploads/nested")).unwrap();
        fs::write(
            root.path().join("docs/uploads/nested/source.txt"),
            "Original statement.\n",
        )
        .unwrap();
        root
    }
    fn ready(engine: &Engine) {
        *engine.inner.watch_health.lock().unwrap() = watch::Health::Ready;
    }
    #[test]
    fn engine_tracking_preserves_originals_and_invalidates_stale_observations() {
        let root = initialized();
        let engine = Engine::open(root.path(), false).unwrap();
        assert!(
            engine.refresh_document_inventory().is_err(),
            "no observation before watcher readiness"
        );
        ready(&engine);
        let first = engine.refresh_document_inventory().unwrap();
        assert_eq!(first.documents.len(), 1);
        assert!(first.managed.contains_key("docs/intake.md"));
        let source = "docs/uploads/nested/source.txt";
        assert_eq!(engine.observed_documents().unwrap(), first);
        let path = engine.root().join(source);
        fs::write(&path, "Corrected statement.\n").unwrap();
        engine.on_changes(&BTreeSet::from([path.clone()]));
        assert!(engine.observed_documents().is_err());
        let next = engine.refresh_document_inventory().unwrap();
        assert_ne!(
            first.documents[source].receipt,
            next.documents[source].receipt
        );
        assert_eq!(
            Store::open_read(root.path())
                .unwrap()
                .load_original(&first.documents[source].sha256)
                .unwrap(),
            b"Original statement.\n"
        );
        fs::remove_file(&path).unwrap();
        engine.on_changes(&BTreeSet::from([path]));
        assert!(
            engine
                .refresh_document_inventory()
                .unwrap()
                .documents
                .is_empty()
        );
        assert_eq!(
            fs::read_to_string(root.path().join("docs/intake.md")).unwrap(),
            engine.view("docs/intake.md").unwrap().text
        );
    }
    #[test]
    fn framework_writes_do_not_recursively_become_sources_and_ownership_changes_invalidate_cache() {
        let root = initialized();
        let engine = Engine::open(root.path(), false).unwrap();
        ready(&engine);
        let first = engine.refresh_document_inventory().unwrap();
        engine
            .write("docs/wiki/index.md", b"Framework synthesis.\n")
            .unwrap();
        assert!(engine.observed_documents().is_err());
        let next = engine.refresh_document_inventory().unwrap();
        assert_eq!(next.documents, first.documents);
        assert!(next.managed.contains_key("docs/wiki/index.md"));
        fs::write(root.path().join("docs/wiki/index.md"), "Outside edit.\n").unwrap();
        engine.on_changes(&BTreeSet::from([engine.root().join("docs/wiki/index.md")]));
        let edited = engine.refresh_document_inventory().unwrap();
        assert!(edited.documents["docs/wiki/index.md"].managed_edit);
    }
    #[test]
    fn degraded_read_only_or_missing_checkpoint_cannot_refresh_or_adopt_history() {
        let root = initialized();
        let engine = Engine::open(root.path(), false).unwrap();
        ready(&engine);
        let first = engine.refresh_document_inventory().unwrap();
        *engine.inner.watch_health.lock().unwrap() = watch::Health::Degraded("overflow".into());
        assert!(engine.refresh_document_inventory().is_err());
        assert!(engine.observed_documents().is_err());
        assert_eq!(
            Store::open_read(root.path())
                .unwrap()
                .tracked_inventory()
                .unwrap(),
            first
        );
        let readonly = Engine::open(root.path(), true).unwrap();
        ready(&readonly);
        assert!(matches!(
            readonly.refresh_document_inventory(),
            Err(CoreError::ReadOnly)
        ));
        ready(&engine);
        fs::remove_file(root.path().join(checkpoint::PATH)).unwrap();
        assert!(engine.refresh_document_inventory().is_err());
        assert!(!root.path().join(checkpoint::PATH).exists());
    }
    #[test]
    fn native_watcher_reconciles_nested_sources_and_removals_without_a_model() {
        let root = initialized();
        let engine = Engine::open(root.path(), false).unwrap();
        engine.watch().unwrap();
        let wait = |present: bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                if let Ok(inventory) = engine.observed_documents()
                    && inventory
                        .documents
                        .contains_key("docs/uploads/nested/source.txt")
                        == present
                {
                    return inventory;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "native document reconciliation timed out"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let first = wait(true);
        fs::remove_file(root.path().join("docs/uploads/nested/source.txt")).unwrap();
        let removed = wait(false);
        assert_ne!(first.head, removed.head);
        assert_eq!(
            Store::open_read(root.path())
                .unwrap()
                .load_original(&first.documents["docs/uploads/nested/source.txt"].sha256)
                .unwrap(),
            b"Original statement.\n"
        );
    }
}
