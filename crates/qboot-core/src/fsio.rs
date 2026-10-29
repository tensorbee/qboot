//! File writes and the project lock (spec/01 §5): every write is atomic and
//! tagged, so the watcher can tell qboot's writes from external edits.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::CoreError;
use crate::hash::sha256_hex;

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

    /// Did qboot write the file's current content? Missing files count as
    /// external (deletions are never qboot's).
    pub fn is_ours(&self, path: &Path) -> bool {
        let Ok(bytes) = fs::read(path) else {
            return false;
        };
        let tags = self.lock();
        tags.get(path)
            .is_some_and(|(hash, at)| at.elapsed() < TAG_TTL && *hash == sha256_hex(&bytes))
    }
}

/// Write via a temp file in the same directory, fsync, then rename.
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

impl ProjectLock {
    /// `Ok(None)` when another process holds the lock.
    pub fn acquire(root: &Path) -> Result<Option<ProjectLock>, CoreError> {
        let path = root.join(".qboot/lock");
        let io = |e: std::io::Error| CoreError::io(&path, &e);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io)?;
        }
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
        assert!(tags.is_ours(&path));
        fs::write(&path, b"edited elsewhere").expect("external");
        assert!(!tags.is_ours(&path));
        assert!(
            fs::read_dir(dir.path().join("docs")).expect("ls").count() == 1,
            "no temp left"
        );
    }

    #[test]
    fn second_lock_is_refused_until_released() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = ProjectLock::acquire(dir.path()).expect("io");
        assert!(first.is_some());
        assert!(ProjectLock::acquire(dir.path()).expect("io").is_none());
        drop(first);
        // Other tests in this binary spawn processes; a child forked while the
        // lock file was open holds a copy of it until it execs (milliseconds).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut again = ProjectLock::acquire(dir.path()).expect("io");
        while again.is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            again = ProjectLock::acquire(dir.path()).expect("io");
        }
        assert!(again.is_some(), "the lock is free once released");
    }
}
