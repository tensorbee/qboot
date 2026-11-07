//! Native invalidation plus a bounded metadata-only fallback. No callback holds
//! Inner strongly; neither the queue nor a debounce batch can grow without bound.
use super::*;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    sync::{
        Weak,
        atomic::AtomicBool,
        mpsc::{self, SyncSender, TrySendError},
    },
    time::Instant,
};
mod census;
const QUEUE: usize = 256;
const BATCH: usize = 4096;
const FILE_BYTES: usize = 32 * 1024 * 1024;
const BATCH_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) enum Health {
    #[default]
    NotWatching,
    Starting,
    Ready,
    Degraded(String),
}

// This budgets notification comparisons, separately from Project loading and
// source scanning. An incomplete read can consume its whole admitted allowance.
struct Reads {
    remaining: usize,
}
impl Reads {
    fn read(&mut self, root: &Path, rel: &str) -> Result<Option<Vec<u8>>, CoreError> {
        let limit = self.remaining.min(FILE_BYTES);
        if limit == 0 {
            return Err(CoreError::Refused(
                "file notification comparison budget exhausted".into(),
            ));
        }
        let result = crate::fsio::read_project(root, rel, limit);
        let used = match &result {
            Ok(Some(bytes)) => bytes.len(),
            Ok(None) => 0,
            Err(_) => limit,
        };
        self.remaining = self.remaining.saturating_sub(used);
        result
    }
}

#[derive(Debug)]
enum Message {
    Path(PathBuf),
    Rescan,
}
struct Signal {
    root: PathBuf,
    epoch: Arc<crate::knowledge::store::WatchEpoch>,
    full: AtomicBool,
    health: Arc<Mutex<Health>>,
}
impl Signal {
    fn changed(&self) {
        if let Err(error) = self.epoch.changed() {
            tracing::warn!(%error,"document observation invalidated");
        }
    }
    fn path(&self, path: &Path) {
        if path
            .strip_prefix(&self.root)
            .is_ok_and(|rel| rel.as_os_str().is_empty() || rel.starts_with("docs"))
            || self.root.starts_with(path)
        {
            self.changed();
        }
    }
    fn rescan(&self, tx: &SyncSender<Message>) {
        *self.health.lock().unwrap_or_else(|e| e.into_inner()) =
            Health::Degraded("native watcher requested a rescan".into());
        self.full.store(true, Ordering::SeqCst);
        self.changed();
        let _ = tx.try_send(Message::Rescan);
    }
    fn enqueue(&self, tx: &SyncSender<Message>, path: PathBuf) {
        self.path(&path);
        if path == self.root || self.root.starts_with(&path) {
            self.full.store(true, Ordering::SeqCst);
        }
        match tx.try_send(Message::Path(path)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.rescan(tx),
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
}
pub(super) struct Watchers {
    _native: RecommendedWatcher,
}
fn handler(
    tx: SyncSender<Message>,
    signal: Arc<Signal>,
) -> impl FnMut(notify::Result<notify::Event>) + Send + 'static {
    move |result| {
        let event = match result {
            Ok(event) => event,
            Err(_) => {
                signal.rescan(&tx);
                return;
            }
        };
        if event.need_rescan() {
            signal.rescan(&tx);
        }
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        if event.paths.is_empty() || event.paths.len() > BATCH {
            signal.rescan(&tx);
            return;
        }
        for path in event.paths {
            signal.enqueue(&tx, path);
        }
    }
}
impl Engine {
    pub fn watch(&self) -> Result<(), CoreError> {
        let mut slot = self.inner.watcher.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let signal = Arc::new(Signal {
            root: self.root().to_path_buf(),
            epoch: self.inner.knowledge_epoch.clone(),
            full: AtomicBool::new(false),
            health: self.inner.watch_health.clone(),
        });
        *signal.health.lock().unwrap_or_else(|e| e.into_inner()) = Health::Starting;
        // Never recursively subscribe to a directory reached through a link.
        let mut native = RecommendedWatcher::new(
            handler(tx, signal.clone()),
            notify::Config::default().with_follow_symlinks(false),
        )
        .map_err(|e| CoreError::Io {
            path: self.root().display().to_string(),
            message: e.to_string(),
        })?;
        signal.changed();
        native
            .watch(self.root(), RecursiveMode::Recursive)
            .map_err(|e| CoreError::Io {
                path: self.root().display().to_string(),
                message: e.to_string(),
            })?;
        let weak = Arc::downgrade(&self.inner);
        std::thread::Builder::new()
            .name("qboot-watch".into())
            .spawn(move || watch_loop(rx, weak, signal))
            .map_err(|e| CoreError::Io {
                path: "watcher thread".into(),
                message: e.to_string(),
            })?;
        *slot = Some(Watchers { _native: native });
        Ok(())
    }
    /// Direct notifications use the same raw observation boundary as native events.
    pub fn on_changes(&self, paths: &BTreeSet<PathBuf>) {
        for path in paths {
            if (path
                .strip_prefix(self.root())
                .is_ok_and(|rel| rel.as_os_str().is_empty() || rel.starts_with("docs"))
                || self.root().starts_with(path))
                && let Err(error) = self.inner.knowledge_epoch.changed()
            {
                tracing::warn!(%error, "document observation invalidated");
            }
        }
        self.process_changes(paths, true);
    }
    fn process_changes(&self, paths: &BTreeSet<PathBuf>, invalidate: bool) {
        self.process_changes_with_budget(paths, invalidate, BATCH_BYTES);
    }
    fn process_changes_with_budget(
        &self,
        paths: &BTreeSet<PathBuf>,
        invalidate: bool,
        budget: usize,
    ) {
        let mut reads = Reads { remaining: budget };
        let root = &self.inner.root;
        tracing::debug!(?paths, root = %root.display(), "watcher batch");
        let mut changed = Vec::new();
        let mut structural = false;
        for abs in paths {
            let Ok(rel) = abs.strip_prefix(root) else {
                continue;
            };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            if rel_s.starts_with(crate::review::REVIEW_DIR) && rel_s.ends_with(".artifact.json") {
                // "Fix it myself": the user saved the escalated artifact.
                let current = match reads.read(root, &rel_s) {
                    Ok(bytes) => bytes.map(|b| crate::hash::sha256_hex(&b)),
                    Err(error) => {
                        self.inner
                            .project
                            .write()
                            .unwrap_or_else(|e| e.into_inner())
                            .hashes
                            .remove(&rel_s);
                        self.emit(Event::Notice {
                            level: NoticeLevel::Warning,
                            text: format!("Cannot inspect {rel_s}: {error}"),
                        });
                        continue;
                    }
                };
                if let Some(hash) = current {
                    self.inner
                        .project
                        .write()
                        .unwrap_or_else(|e| e.into_inner())
                        .hashes
                        .insert(rel_s.clone(), hash);
                    // Active repair scheduling uses its own baseline, never
                    // this advisory cache. The per-run worker coalesces events.
                    self.on_pending_changed(&rel_s);
                }
                continue;
            }
            if ignored(&rel_s) {
                continue;
            }
            structural |= invalidate;
            if crate::fsio::confined::is_directory(root, &rel_s).unwrap_or(false) {
                continue;
            }

            // Unchanged content (metadata events, replays of old events).
            let current = match reads.read(root, &rel_s) {
                Ok(bytes) => bytes.map(|b| crate::hash::sha256_hex(&b)),
                Err(error) => {
                    self.emit(Event::Notice {
                        level: NoticeLevel::Warning,
                        text: format!("Cannot inspect {rel_s}: {error}"),
                    });
                    changed.push((rel_s, ChangeOrigin::External));
                    continue;
                }
            };
            if self.project().hashes.get(&rel_s) == current.as_ref() {
                continue;
            }
            let origin = if current
                .as_ref()
                .is_some_and(|hash| self.inner.tags.matches_hash(abs, hash))
            {
                ChangeOrigin::Qboot
            } else {
                ChangeOrigin::External
            };
            changed.push((rel_s, origin));
        }
        if changed.is_empty() {
            if structural {
                self.reload();
            }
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
        if structural || changed.iter().any(|(_, o)| *o == ChangeOrigin::External) {
            self.reload();
        }
    }
}

fn add_path(paths: &mut BTreeSet<PathBuf>, path: PathBuf, signal: &Signal) {
    signal.path(&path);
    if paths.len() < BATCH {
        paths.insert(path);
    } else {
        signal.full.store(true, Ordering::SeqCst);
        signal.changed();
    }
}
// Only a complete census can replace the baseline or restore readiness. A
// watcher epoch alone never proves completeness or current source ownership.
fn observe(
    previous: &mut Option<census::Census>,
    paths: &mut BTreeSet<PathBuf>,
    signal: &Signal,
    result: Result<census::Census, CoreError>,
) {
    match result {
        Ok(current) => {
            if let Some(old) = previous.as_ref() {
                for path in old.keys().chain(current.keys()).collect::<BTreeSet<_>>() {
                    if old.get(path) != current.get(path) {
                        add_path(paths, signal.root.join(path), signal);
                    }
                }
            } else {
                signal.changed();
                add_path(paths, signal.root.join("docs"), signal);
            }
            *previous = Some(current);
            *signal.health.lock().unwrap_or_else(|e| e.into_inner()) = Health::Ready;
        }
        Err(error) => {
            let degraded = Health::Degraded(error.to_string());
            let mut health = signal.health.lock().unwrap_or_else(|e| e.into_inner());
            if *health != degraded {
                signal.full.store(true, Ordering::SeqCst);
                signal.changed();
            }
            *health = degraded;
            // Keep the last complete map; errors cannot manufacture removals.
        }
    }
}
fn watch_loop(rx: mpsc::Receiver<Message>, weak: Weak<Inner>, signal: Arc<Signal>) {
    let mut previous: Option<census::Census> = None;
    let mut paths = BTreeSet::new();
    let mut deadline: Option<Instant> = None;
    let mut poll = Instant::now();
    loop {
        let now = Instant::now();
        if now >= poll {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let fixing = inner
                .fixing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned()
                .collect();
            observe(
                &mut previous,
                &mut paths,
                &signal,
                census::capture(&signal.root, &fixing),
            );
            poll = Instant::now() + POLL_INTERVAL;
            if (!paths.is_empty() || signal.full.load(Ordering::SeqCst)) && deadline.is_none() {
                deadline = Some(Instant::now() + DEBOUNCE);
            }
        }
        if deadline.is_some_and(|at| Instant::now() >= at) {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Engine { inner };
            let full = signal.full.swap(false, Ordering::SeqCst);
            if full {
                engine.reload();
                engine.emit(Event::Notice{level:NoticeLevel::Warning,text:"File watching requested a full rescan. Document observations were invalidated.".into()});
            }
            engine.process_changes(&paths, true);
            engine.reconcile_watched_documents(&paths, full);
            paths.clear();
            deadline = None;
        }
        let until = deadline.map_or(poll, |at| at.min(poll));
        let wait = until.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(message) => {
                match message {
                    Message::Path(path) => {
                        if paths.len() < BATCH {
                            paths.insert(path);
                        } else {
                            signal.full.store(true, Ordering::SeqCst);
                            signal.changed();
                        }
                    }
                    Message::Rescan => {}
                }
                if deadline.is_none() {
                    deadline = Some(Instant::now() + DEBOUNCE);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn signal(root: &Path) -> Arc<Signal> {
        Arc::new(Signal {
            root: root.into(),
            epoch: Arc::default(),
            full: AtomicBool::new(false),
            health: Arc::default(),
        })
    }
    #[test]
    fn raw_notifications_invalidate_before_debounce_and_overflow_fails_closed() {
        let signal = signal(Path::new("/project"));
        let (tx, rx) = mpsc::sync_channel(1);
        let mut callback = handler(tx, signal.clone());
        let stamp = signal.epoch.stamp().unwrap();
        callback(Ok(
            notify::Event::new(notify::EventKind::Any).add_path("/project/docs/a.md".into())
        ));
        assert!(signal.epoch.require_unchanged(&stamp).is_err());
        assert!(!signal.full.load(Ordering::SeqCst));
        // The first event still occupies the queue; this callback cannot block.
        let stamp = signal.epoch.stamp().unwrap();
        callback(Ok(
            notify::Event::new(notify::EventKind::Any).add_path("/project/src/lib.rs".into())
        ));
        assert!(signal.full.load(Ordering::SeqCst));
        assert!(signal.epoch.require_unchanged(&stamp).is_err());
        assert!(matches!(rx.try_recv().unwrap(), Message::Path(_)));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn access_is_ignored_but_pathless_rescan_errors_and_ancestors_invalidate() {
        let signal = signal(Path::new("/project"));
        let (tx, rx) = mpsc::sync_channel(16);
        let mut callback = handler(tx, signal.clone());
        let access = notify::Event::new(notify::EventKind::Access(notify::event::AccessKind::Any))
            .add_path("/project/docs/a.md".into());
        let stamp = signal.epoch.stamp().unwrap();
        callback(Ok(access.clone()));
        assert!(signal.epoch.require_unchanged(&stamp).is_ok());
        assert!(rx.try_recv().is_err());
        callback(Ok(access.set_flag(notify::event::Flag::Rescan)));
        assert!(signal.epoch.require_unchanged(&stamp).is_err());
        for event in [
            Ok(notify::Event::new(notify::EventKind::Any)),
            Err(notify::Error::generic("watch failed")),
            Ok(notify::Event::new(notify::EventKind::Any).add_path("/".into())),
        ] {
            let stamp = signal.epoch.stamp().unwrap();
            signal.full.store(false, Ordering::SeqCst);
            callback(event);
            assert!(signal.epoch.require_unchanged(&stamp).is_err());
            assert!(signal.full.load(Ordering::SeqCst));
        }
    }
    #[test]
    fn metadata_only_notifications_reload_even_when_bytes_are_unchanged() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='metadata'\n").unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        let path = engine.root().join("qboot.toml");
        let before = engine.inner.version.load(Ordering::SeqCst);
        let hash = engine.project().hashes["qboot.toml"].clone();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode ^ 0o100)).unwrap();
        engine.on_changes(&BTreeSet::from([path]));
        assert!(engine.inner.version.load(Ordering::SeqCst) > before);
        assert_eq!(engine.project().hashes["qboot.toml"], hash);
    }
    #[test]
    fn incomplete_census_preserves_baseline_and_readiness_recovers_only_on_success() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join("docs/note.txt"), "source").unwrap();
        let signal = signal(dir.path());
        let mut baseline = None;
        let mut paths = BTreeSet::new();
        assert_eq!(*signal.health.lock().unwrap(), Health::NotWatching);
        let fail = || Err(CoreError::Refused("incomplete observation".into()));
        observe(&mut baseline, &mut paths, &signal, fail());
        assert!(baseline.is_none());
        assert!(matches!(
            *signal.health.lock().unwrap(),
            Health::Degraded(_)
        ));
        let before = signal.epoch.stamp().unwrap();
        observe(
            &mut baseline,
            &mut paths,
            &signal,
            census::capture(dir.path(), &BTreeSet::new()),
        );
        assert!(signal.epoch.require_unchanged(&before).is_err());
        assert_eq!(*signal.health.lock().unwrap(), Health::Ready);
        let saved = baseline.clone();
        paths.clear();
        observe(&mut baseline, &mut paths, &signal, fail());
        observe(&mut baseline, &mut paths, &signal, fail());
        assert_eq!(baseline, saved);
        assert!(
            paths.is_empty(),
            "incomplete observation cannot manufacture removals"
        );
        assert!(matches!(
            *signal.health.lock().unwrap(),
            Health::Degraded(_)
        ));
        std::fs::remove_file(dir.path().join("docs/note.txt")).unwrap();
        observe(
            &mut baseline,
            &mut paths,
            &signal,
            census::capture(dir.path(), &BTreeSet::new()),
        );
        assert_eq!(*signal.health.lock().unwrap(), Health::Ready);
        assert!(paths.contains(&dir.path().join("docs/note.txt")));
    }
    #[test]
    fn notification_reads_share_a_byte_budget_and_never_cache_partial_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='budget'\n").unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        let a = ".qboot/review/a.artifact.json";
        let b = ".qboot/review/b.artifact.json";
        std::fs::create_dir_all(engine.root().join(".qboot/review")).unwrap();
        for path in [a, b] {
            std::fs::write(engine.root().join(path), "{}").unwrap();
        }
        let paths = BTreeSet::from([engine.root().join(a), engine.root().join(b)]);
        engine.process_changes_with_budget(&paths, true, 3);
        assert_eq!(
            engine.project().hashes.get(a),
            Some(&crate::hash::sha256_hex(b"{}"))
        );
        assert!(
            !engine.project().hashes.contains_key(b),
            "the second complete file exceeds the remaining allowance"
        );
        engine.process_changes_with_budget(&paths, true, 4);
        assert_eq!(
            engine.project().hashes.get(b),
            Some(&crate::hash::sha256_hex(b"{}"))
        );
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn in_flight_hash_observations_cannot_hide_repairs_or_flood_the_command_queue() {
        use std::sync::Barrier;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("qboot.toml"), "[intake]\nname='race'\n").unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        let rel = ".qboot/review/race.artifact.json";
        let path = engine.root().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "A").unwrap();
        let command = engine.inner.commands.lock().await;
        let read = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let thread = {
            let engine = engine.clone();
            let path = path.clone();
            let read = read.clone();
            let release = release.clone();
            std::thread::spawn(move || {
                let hash = crate::hash::sha256_hex(
                    &crate::fsio::require_project(engine.root(), rel, 32).unwrap(),
                );
                read.wait();
                release.wait();
                engine
                    .inner
                    .project
                    .write()
                    .unwrap()
                    .hashes
                    .insert(rel.into(), hash);
                assert_eq!(std::fs::read(path).unwrap(), b"B");
            })
        };
        read.wait();
        std::fs::write(&path, "B").unwrap();
        engine
            .inner
            .project
            .write()
            .unwrap()
            .hashes
            .insert(rel.into(), crate::hash::sha256_hex(b"B"));
        engine.inner.fixing.lock().unwrap().insert(
            "race".into(),
            super::super::PendingFix::new(
                Some(tokio::runtime::Handle::current()),
                crate::hash::sha256_hex(b"B"),
            ),
        );
        release.wait();
        thread.join().unwrap();
        let before = Arc::strong_count(&engine.inner);
        std::fs::write(&path, "A").unwrap();
        let changes = BTreeSet::from([path]);
        engine.on_changes(&changes);
        assert_eq!(
            Arc::strong_count(&engine.inner),
            before + 1,
            "the active baseline, not an old hash observation, must schedule a check"
        );
        for _ in 0..1000 {
            engine.on_changes(&changes);
        }
        assert_eq!(
            Arc::strong_count(&engine.inner),
            before + 1,
            "one queued check per repair must coalesce notification floods"
        );
        engine.inner.fixing.lock().unwrap().remove("race");
        drop(command);
        let deadline = Instant::now() + Duration::from_secs(2);
        while Arc::strong_count(&engine.inner) != before && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(Arc::strong_count(&engine.inner), before);
    }
    #[tokio::test]
    async fn a_queued_worker_cannot_resume_a_replacement_repair_registration() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("qboot.toml"),
            "[intake]\nname='registration'\n",
        )
        .unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        let old = super::super::PendingFix::new(None, crate::hash::sha256_hex(b"old"));
        let replacement = super::super::PendingFix::new(None, crate::hash::sha256_hex(b"new"));
        let registration = replacement.registration.clone();
        engine
            .inner
            .fixing
            .lock()
            .unwrap()
            .insert("run".into(), replacement);
        assert_eq!(
            engine
                .resume_edited_artifact("run", &old.registration)
                .await
                .unwrap(),
            Outcome::Done
        );
        assert_eq!(
            engine.inner.fixing.lock().unwrap()["run"].registration,
            registration
        );
        // A current registration must proceed to its ledger guard; no ledger
        // exists here. This excludes an unconditional no-op implementation.
        assert!(
            engine
                .resume_edited_artifact("run", &registration)
                .await
                .is_err()
        );
    }
    #[test]
    fn worker_does_not_keep_the_project_alive_or_wait_for_sender_disconnect() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("qboot.toml"),
            "[intake]\nname='lifecycle'\n",
        )
        .unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        let weak = Arc::downgrade(&engine.inner);
        let signal = signal(engine.root());
        let (_tx, rx) = mpsc::sync_channel(1);
        let (done, completion) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            watch_loop(rx, weak, signal);
            done.send(()).unwrap();
        });
        let weak = Arc::downgrade(&engine.inner);
        drop(engine);
        completion.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(weak.upgrade().is_none());
        thread.join().unwrap();
    }
}
