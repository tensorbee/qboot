//! File writes and the project lock (spec/01 §5): every write is atomic and
//! tagged, so the watcher can tell qboot's writes from external edits.

use std::collections::HashMap;
#[cfg(not(unix))]
use std::fs::OpenOptions;
use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::CoreError;
use crate::hash::sha256_hex;

#[cfg(unix)]
pub mod confined;

/// How long a tag stays valid: longer than any watcher delay.
const TAG_TTL: Duration = Duration::from_secs(10);

/// Recent qboot writes: path → (content hash, when).
#[derive(Debug, Default)]
pub struct WriteTags {
    tags: Mutex<HashMap<PathBuf, (String, Instant)>>,
}

impl WriteTags {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, (String, Instant)>> {
        self.tags.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn record(&self, path: &Path, bytes: &[u8]) {
        let mut tags = self.lock();
        tags.retain(|_, (_, at)| at.elapsed() < TAG_TTL);
        tags.insert(path.to_path_buf(), (sha256_hex(bytes), Instant::now()));
    }

    /// Match an already bounded, confined observation without reopening the path.
    pub fn matches_hash(&self, path: &Path, hash: &str) -> bool {
        self.lock()
            .get(path)
            .is_some_and(|(expected, at)| at.elapsed() < TAG_TTL && expected == hash)
    }
}

/// Write via a temp file in the same directory, fsync, then rename.
#[cfg(not(unix))]
pub fn write_atomic(path: &Path, bytes: &[u8], tags: Option<&WriteTags>) -> Result<(), CoreError> {
    let io = |e: std::io::Error| CoreError::io(path, &e);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().to_string())
    ));
    // Tag first: the rename may be seen by the watcher before we return.
    if let Some(t) = tags {
        t.record(path, bytes);
    }
    let mut f = File::create(&tmp).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    f.sync_all().map_err(io)?;
    fs::rename(&tmp, path).map_err(io)
}

#[cfg(unix)]
pub fn write_atomic(path: &Path, bytes: &[u8], tags: Option<&WriteTags>) -> Result<(), CoreError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, &e))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| CoreError::Refused("invalid file name".into()))?;
    confined::write(parent, name, bytes, tags)
}

/// Read one ordinary project file without following path-component links.
pub fn read_project(root: &Path, rel: &str, limit: usize) -> Result<Option<Vec<u8>>, CoreError> {
    #[cfg(unix)]
    {
        confined::read(root, rel, limit)
    }
    #[cfg(not(unix))]
    {
        let path = crate::project::safe_join(root, rel)?;
        match fs::read(&path) {
            Ok(bytes) if bytes.len() <= limit => Ok(Some(bytes)),
            Ok(_) => Err(CoreError::Refused(format!("{rel} exceeds the read budget"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(CoreError::io(&path, &e)),
        }
    }
}

pub fn require_project(root: &Path, rel: &str, limit: usize) -> Result<Vec<u8>, CoreError> {
    read_project(root, rel, limit)?
        .ok_or_else(|| CoreError::Refused(format!("stored project file {rel} is missing")))
}

pub fn read_project_text(root: &Path, rel: &str) -> Result<Option<String>, CoreError> {
    read_project(root, rel, 32 * 1024 * 1024)?
        .map(|bytes| {
            String::from_utf8(bytes)
                .map_err(|e| CoreError::Refused(format!("{rel} is not UTF-8 text: {e}")))
        })
        .transpose()
}

/// Call `on_change` when any of `files` changes (a watcher on their folders,
/// kept alive by the returned handle). Used for the user `config.toml`.
pub fn watch_files(
    files: Vec<PathBuf>,
    on_change: impl Fn(&Path) + Send + 'static,
) -> Result<Box<dyn std::any::Any + Send>, CoreError> {
    use notify::Watcher;
    let wanted = files.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(e) = res {
            for p in e.paths {
                if wanted.iter().any(|w| {
                    p.ends_with(w.file_name().unwrap_or_default()) && p.parent() == w.parent()
                }) {
                    on_change(&p);
                }
            }
        }
    })
    .map_err(|e| CoreError::Io {
        path: "watcher".into(),
        message: e.to_string(),
    })?;
    for f in &files {
        if let Some(dir) = f.parent() {
            fs::create_dir_all(dir).map_err(|e| CoreError::io(dir, &e))?;
            watcher
                .watch(dir, notify::RecursiveMode::NonRecursive)
                .map_err(|e| CoreError::Io {
                    path: dir.display().to_string(),
                    message: e.to_string(),
                })?;
        }
    }
    Ok(Box::new(watcher))
}

/// The advisory lock on `.qboot/lock` (spec/01 §5). Released on drop.
#[derive(Debug)]
pub struct ProjectLock {
    _file: File,
}

impl Drop for ProjectLock {
    fn drop(&mut self) {
        // A fork may retain the open description until exec. Explicit unlock
        // releases this window's lock immediately, even while that copy exists.
        if let Err(e) = self._file.unlock() {
            tracing::warn!("releasing project lock: {e}");
        }
    }
}

impl ProjectLock {
    /// `Ok(None)` when another process holds the lock.
    pub fn acquire(root: &Path) -> Result<Option<ProjectLock>, CoreError> {
        let path = root.join(".qboot/lock");
        let io = |e: std::io::Error| CoreError::io(&path, &e);
        #[cfg(not(unix))]
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io)?;
        }
        #[cfg(unix)]
        let mut file = confined::lock_file(root)?;
        #[cfg(not(unix))]
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(io)?;
        match file.try_lock() {
            Ok(()) => {
                // The pid is informational only.
                let _ = file.set_len(0);
                let _ = writeln!(file, "{}", std::process::id());
                Ok(Some(ProjectLock { _file: file }))
            }
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(io(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_and_tags() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("docs/a.md");
        let tags = WriteTags::default();
        write_atomic(&path, b"one", Some(&tags)).expect("write");
        assert_eq!(fs::read(&path).expect("read"), b"one");
        assert!(tags.matches_hash(&path, &sha256_hex(&fs::read(&path).expect("read"))));
        fs::write(&path, b"edited elsewhere").expect("external");
        assert!(!tags.matches_hash(&path, &sha256_hex(&fs::read(&path).expect("read"))));
        assert!(
            fs::read_dir(dir.path().join("docs")).expect("ls").count() == 1,
            "no temp left"
        );
    }

    #[test]
    fn closing_a_project_lock_releases_it_despite_an_inherited_descriptor() {
        let dir = tempfile::tempdir().expect("tempdir");
        let lock = ProjectLock::acquire(dir.path())
            .expect("acquire")
            .expect("writer");
        let inherited = lock._file.try_clone().expect("inherited description");
        drop(lock);
        let next = ProjectLock::acquire(dir.path())
            .expect("acquire")
            .expect("parent released lock");
        drop(inherited);
        assert!(
            ProjectLock::acquire(dir.path())
                .expect("check lock")
                .is_none()
        );
        drop(next);
    }

    #[test]
    fn second_lock_is_refused_until_released() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = ProjectLock::acquire(dir.path()).expect("io");
        assert!(first.is_some());
        assert!(ProjectLock::acquire(dir.path()).expect("io").is_none());
        drop(first);
        let again = ProjectLock::acquire(dir.path()).expect("io");
        assert!(again.is_some(), "the lock is free once released");
    }

    #[cfg(unix)]
    #[test]
    fn project_lock_never_truncates_linked_outside_files() {
        let root = tempfile::tempdir().expect("root");
        let outside = tempfile::tempdir().expect("outside");
        let sentinel = outside.path().join("lock");
        fs::write(&sentinel, b"private original").expect("write sentinel");
        fs::create_dir(root.path().join(".qboot")).expect("mkdir");
        std::os::unix::fs::symlink(&sentinel, root.path().join(".qboot/lock")).expect("link");
        assert!(ProjectLock::acquire(root.path()).is_err());
        assert_eq!(fs::read(&sentinel).expect("sentinel"), b"private original");
        fs::remove_file(root.path().join(".qboot/lock")).expect("remove link");
        fs::hard_link(&sentinel, root.path().join(".qboot/lock")).expect("hard link");
        assert!(ProjectLock::acquire(root.path()).is_err());
        assert_eq!(fs::read(&sentinel).expect("sentinel"), b"private original");
    }
}
