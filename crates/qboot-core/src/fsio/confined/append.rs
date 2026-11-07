//! Append preserves a user prefix; it never implements replacement by rename.
use super::*;
use std::io::{Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
const LIMIT: usize = 1024 * 1024;
fn opened(root: &Path, rel: &str, write: bool) -> Result<(OwnedFd, String, File), CoreError> {
    let (parent, name) =
        parent(root, rel, false)?.ok_or_else(|| io(rel, "append target is missing"))?;
    let fd = openat(
        &parent,
        name.as_str(),
        (if write {
            OFlags::RDWR | OFlags::APPEND
        } else {
            OFlags::RDONLY
        }) | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| io(rel, e))?;
    let file = File::from(fd);
    let meta = file.metadata().map_err(|e| io(rel, e))?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > LIMIT as u64 {
        return Err(io(
            rel,
            "append target must be an ordinary, singly linked file within its byte limit",
        ));
    }
    Ok((parent, name, file))
}
fn bytes(file: &mut File, rel: &str) -> Result<Vec<u8>, CoreError> {
    file.seek(SeekFrom::Start(0)).map_err(|e| io(rel, e))?;
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| io(rel, e))?;
    if bytes.len() > LIMIT {
        return Err(io(rel, "append file exceeds its byte limit"));
    }
    Ok(bytes)
}
pub(crate) fn append_baseline(root: &Path, rel: &str) -> Result<Vec<u8>, CoreError> {
    let (_, _, mut file) = opened(root, rel, false)?;
    bytes(&mut file, rel)
}
pub(crate) fn append_checked(
    root: &Path,
    rel: &str,
    before: &[u8],
    suffix: &[u8],
) -> Result<(), CoreError> {
    append_with(root, rel, before, suffix, || {})
}
#[allow(clippy::unnecessary_cast)] // Darwin/Linux stat widths differ.
fn append_with(
    root: &Path,
    rel: &str,
    before: &[u8],
    suffix: &[u8],
    after_check: impl FnOnce(),
) -> Result<(), CoreError> {
    if before.len().saturating_add(suffix.len()) > LIMIT {
        return Err(io(rel, "planned append exceeds its byte limit"));
    }
    let (parent, name, mut file) = opened(root, rel, true)?;
    let identity = file.metadata().map_err(|e| io(rel, e))?;
    if bytes(&mut file, rel)? != before {
        return Err(io(rel, "append baseline changed; no bytes were appended"));
    }
    after_check();
    // A replacement cannot redirect this held descriptor. O_APPEND cannot
    // truncate an editor's prefix; uncertain/partial effects are never rolled back.
    file.write_all(suffix)
        .map_err(|e| io(rel, format!("append may be partial: {e}")))?;
    file.sync_all()
        .map_err(|e| io(rel, format!("append durability is uncertain: {e}")))?;
    let after = file.metadata().map_err(|e| io(rel, e))?;
    let current = rustix::fs::statat(&parent, name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|e| io(rel, e))?;
    let expected: Vec<_> = before.iter().chain(suffix).copied().collect();
    if after.nlink() != 1
        || current.st_dev as u64 != identity.dev()
        || current.st_ino as u64 != identity.ino()
        || bytes(&mut file, rel)? != expected
    {
        return Err(io(
            rel,
            "append conflicted with another change; preserve the file and inspect it before retrying",
        ));
    }
    Ok(())
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn append_rejects_links_hardlinks_and_changed_baselines() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret"), b"secret").unwrap();
        symlink(outside.path().join("secret"), dir.path().join("ignore")).unwrap();
        assert!(append_baseline(dir.path(), "ignore").is_err());
        fs::remove_file(dir.path().join("ignore")).unwrap();
        fs::hard_link(outside.path().join("secret"), dir.path().join("ignore")).unwrap();
        assert!(append_baseline(dir.path(), "ignore").is_err());
        fs::remove_file(dir.path().join("ignore")).unwrap();
        fs::write(dir.path().join("ignore"), b"new").unwrap();
        assert!(append_checked(dir.path(), "ignore", b"old", b"tail").is_err());
        assert_eq!(fs::read(dir.path().join("ignore")).unwrap(), b"new");
        assert_eq!(fs::read(outside.path().join("secret")).unwrap(), b"secret");
    }
    #[test]
    fn concurrent_append_or_replacement_preserves_other_writes_and_reports_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ignore");
        fs::write(&path, b"original").unwrap();
        assert!(
            append_with(dir.path(), "ignore", b"original", b" ours", || {
                fs::OpenOptions::new()
                    .append(true)
                    .open(&path)
                    .unwrap()
                    .write_all(b" editor")
                    .unwrap();
            })
            .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), b"original editor ours");
        fs::write(&path, b"original").unwrap();
        assert!(
            append_with(dir.path(), "ignore", b"original", b" ours", || {
                fs::rename(&path, dir.path().join("retained")).unwrap();
                fs::write(&path, b"replacement").unwrap();
            })
            .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
        assert_eq!(
            fs::read(dir.path().join("retained")).unwrap(),
            b"original ours"
        );
    }
}
