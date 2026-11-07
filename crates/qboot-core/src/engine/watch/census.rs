//! Metadata-only fallback. Never opens regular files or follows links to hash
//! content; nanosecond mtime/ctime preserves OS precision. Same-tick edits may
//! share stamps: native events invalidate independently, and acceptance checks
//! revalidate actual content rather than treating this fallback as authority.
use crate::{
    error::CoreError,
    project::{ARTIFACT_DIRS, ROOT_FILES},
};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stamp {
    device: i128,
    inode: i128,
    mode: i128,
    size: i128,
    modified: (i128, i128),
    changed: (i128, i128),
}
#[allow(clippy::unnecessary_cast)] // Stat field widths differ on Darwin/Linux.
fn stamp(stat: &rustix::fs::Stat) -> Stamp {
    Stamp {
        device: stat.st_dev as i128,
        inode: stat.st_ino as i128,
        mode: stat.st_mode as i128,
        size: stat.st_size as i128,
        modified: (stat.st_mtime as i128, stat.st_mtime_nsec as i128),
        changed: (stat.st_ctime as i128, stat.st_ctime_nsec as i128),
    }
}
pub(super) type Census = BTreeMap<String, Stamp>;
fn error(path: &str, message: impl std::fmt::Display) -> CoreError {
    CoreError::Io {
        path: path.into(),
        message: message.to_string(),
    }
}
const FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
fn child(parent: &OwnedFd, name: &str) -> Result<Option<OwnedFd>, CoreError> {
    match openat(parent, name, FLAGS, Mode::empty()) {
        Ok(fd) => Ok(Some(fd)),
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(e) => Err(error(name, e)),
    }
}
fn observe(
    parent: &OwnedFd,
    name: &str,
    path: &str,
    map: &mut Census,
) -> Result<Option<FileType>, CoreError> {
    match statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => {
            let kind = FileType::from_raw_mode(stat.st_mode);
            map.insert(path.into(), stamp(&stat));
            Ok(Some(kind))
        }
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(e) => Err(error(path, e)),
    }
}
fn walk(
    fd: &OwnedFd,
    base: &str,
    depth: usize,
    nodes: &mut usize,
    map: &mut Census,
    limit: usize,
) -> Result<(), CoreError> {
    if depth > 32 {
        return Err(error(base, "watch directory depth exceeds its budget"));
    }
    let before = rustix::fs::fstat(fd).map_err(|e| error(base, e))?;
    for entry in Dir::read_from(fd).map_err(|e| error(base, e))? {
        let entry = entry.map_err(|e| error(base, e))?;
        let name = entry.file_name().to_str().map_err(|e| error(base, e))?;
        if matches!(name, "." | "..") {
            continue;
        }
        *nodes = nodes.saturating_add(1);
        if *nodes > limit {
            return Err(error(base, "watch entry count exceeds its budget"));
        }
        let path = format!("{base}/{name}");
        let Some(kind) = observe(fd, name, &path, map)? else {
            return Err(error(&path, "entry changed during watch observation"));
        };
        if kind == FileType::Directory {
            let next = child(fd, name)?
                .ok_or_else(|| error(&path, "directory changed during watch observation"))?;
            walk(&next, &path, depth + 1, nodes, map, limit)?;
        }
    }
    let after = rustix::fs::fstat(fd).map_err(|e| error(base, e))?;
    if stamp(&before) != stamp(&after) {
        return Err(error(base, "directory changed during watch observation"));
    }
    Ok(())
}
pub(super) fn capture(root: &Path, fixing: &BTreeSet<String>) -> Result<Census, CoreError> {
    capture_with_limit(root, fixing, 20_000)
}
fn capture_with_limit(
    root: &Path,
    fixing: &BTreeSet<String>,
    limit: usize,
) -> Result<Census, CoreError> {
    let root = rustix::fs::open(root, FLAGS, Mode::empty()).map_err(|e| error("project", e))?;
    let mut map = Census::new();
    let start = rustix::fs::fstat(&root).map_err(|e| error("project", e))?;
    map.insert(String::new(), stamp(&start));
    for name in ROOT_FILES {
        observe(&root, name, name, &mut map)?;
    }
    let mut nodes = 0;
    for name in ARTIFACT_DIRS {
        if observe(&root, name, name, &mut map)? == Some(FileType::Directory) {
            let fd = child(&root, name)?.ok_or_else(|| error(name, "watch root changed"))?;
            walk(&fd, name, 0, &mut nodes, &mut map, limit)?;
        }
    }
    // Private history is not walked. Only current workflow state and the
    // specific pending artifacts being edited need the fallback.
    if observe(&root, ".qboot", ".qboot", &mut map)? == Some(FileType::Directory) {
        map.remove(".qboot");
        let qboot =
            child(&root, ".qboot")?.ok_or_else(|| error(".qboot", "watch state changed"))?;
        observe(&qboot, "state.toml", ".qboot/state.toml", &mut map)?;
        if observe(&qboot, "code", ".qboot/code", &mut map)? == Some(FileType::Directory) {
            let code = child(&qboot, "code")?
                .ok_or_else(|| error(".qboot/code", "watch state changed"))?;
            for entry in Dir::read_from(&code).map_err(|e| error(".qboot/code", e))? {
                let entry = entry.map_err(|e| error(".qboot/code", e))?;
                let name = entry
                    .file_name()
                    .to_str()
                    .map_err(|e| error(".qboot/code", e))?;
                if matches!(name, "." | "..") {
                    continue;
                }
                nodes += 1;
                if nodes > limit {
                    return Err(error(".qboot/code", "watch entry count exceeds its budget"));
                }
                if name.ends_with(".toml") {
                    observe(&code, name, &format!(".qboot/code/{name}"), &mut map)?;
                }
            }
        }
        if !fixing.is_empty()
            && observe(&qboot, "review", ".qboot/review", &mut map)? == Some(FileType::Directory)
        {
            map.remove(".qboot/review");
            let review = child(&qboot, "review")?
                .ok_or_else(|| error(".qboot/review", "watch state changed"))?;
            if fixing.len() > limit.saturating_sub(nodes) {
                return Err(error(
                    ".qboot/review",
                    "pending watch population exceeds its budget",
                ));
            }
            for run in fixing {
                if run.is_empty()
                    || run.len() > 128
                    || !run
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err(error(".qboot/review", "invalid pending run identifier"));
                }
                let name = format!("{run}.artifact.json");
                observe(&review, &name, &format!(".qboot/review/{name}"), &mut map)?;
            }
        }
    }
    let end = rustix::fs::fstat(&root).map_err(|e| error("project", e))?;
    if stamp(&start) != stamp(&end) {
        return Err(error("project", "watch roots changed during observation"));
    }
    Ok(map)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        time::SystemTime,
    };
    #[test]
    fn same_size_edits_restored_mtime_modes_and_replacements_remain_distinct() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        let path = root.path().join("docs/a.txt");
        fs::write(&path, b"first").unwrap();
        let first = capture(root.path(), &BTreeSet::new()).unwrap();
        let mtime = fs::metadata(&path).unwrap().modified().unwrap();
        // Linux filesystems can assign one timestamp to immediate consecutive
        // writes. Establish the clock precondition on a separate same-filesystem
        // probe; do not retry the subject edit or relax its assertions.
        let probe = root.path().join("clock-probe");
        let started = std::time::Instant::now();
        loop {
            fs::write(&probe, b"clock").unwrap();
            if stamp(&rustix::fs::stat(&probe).unwrap()).changed != first["docs/a.txt"].changed {
                break;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(2),
                "filesystem clock did not advance"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        fs::remove_file(probe).unwrap();
        fs::write(&path, b"other").unwrap();
        std::fs::File::open(&path)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(mtime))
            .unwrap();
        let second = capture(root.path(), &BTreeSet::new()).unwrap();
        assert_ne!(
            first["docs/a.txt"], second["docs/a.txt"],
            "ctime catches restored mtime and equal size"
        );
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode ^ 0o100)).unwrap();
        let third = capture(root.path(), &BTreeSet::new()).unwrap();
        assert_ne!(second["docs/a.txt"], third["docs/a.txt"]);
        let replacement = root.path().join("replacement");
        fs::write(&replacement, b"other").unwrap();
        fs::rename(replacement, &path).unwrap();
        assert_ne!(
            third["docs/a.txt"],
            capture(root.path(), &BTreeSet::new()).unwrap()["docs/a.txt"]
        );
        assert!(mtime <= SystemTime::now());
    }
    #[test]
    fn links_special_files_and_large_files_are_observed_without_opening_contents() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(outside.path().join("secret"), b"outside").unwrap();
        symlink(outside.path(), root.path().join("docs/link")).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(root.path().join("docs/fifo"))
                .status()
                .unwrap()
                .success()
        );
        fs::File::create(root.path().join("docs/large.bin"))
            .unwrap()
            .set_len(1 << 40)
            .unwrap();
        let snapshot = capture(root.path(), &BTreeSet::new()).unwrap();
        assert!(snapshot.contains_key("docs/link"));
        assert!(!snapshot.contains_key("docs/link/secret"));
        assert!(snapshot.contains_key("docs/fifo"));
        assert_eq!(snapshot["docs/large.bin"].size, 1 << 40);
    }
    #[test]
    fn limits_fail_instead_of_returning_a_partial_map_and_private_history_is_not_walked() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("docs/a"), "a").unwrap();
        fs::write(root.path().join("docs/b"), "b").unwrap();
        assert!(capture_with_limit(root.path(), &BTreeSet::new(), 1).is_err());
        fs::create_dir_all(root.path().join(".qboot/review")).unwrap();
        fs::write(root.path().join(".qboot/review/edit.artifact.json"), "{}").unwrap();
        fs::write(root.path().join(".qboot/review/other.artifact.json"), "{}").unwrap();
        let map = capture(root.path(), &BTreeSet::from(["edit".into()])).unwrap();
        assert!(map.contains_key(".qboot/review/edit.artifact.json"));
        assert!(!map.contains_key(".qboot/review/other.artifact.json"));
    }
}
