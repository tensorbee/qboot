//! Bounded read-only project snapshots for explicit metadata restoration.
//! No file in the selected project is created, repaired or followed through a link.
use super::*;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

const FILE_BYTES: usize = 32 * 1024 * 1024;
const TREE_BYTES: usize = 256 * 1024 * 1024;
const NODES: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Version {
    pub directory: bool,
    pub mode: u32,
    pub device: u64,
    pub inode: u64,
    pub sha256: String,
}

pub(crate) struct Snapshot {
    pub root: (u64, u64),
    pub root_mode: u32,
    pub entries: BTreeMap<String, Version>,
    pub contents: BTreeMap<String, Vec<u8>>,
}

impl Snapshot {
    pub fn capture(root: &Path) -> Result<Self, CoreError> {
        let fd = root_fd(root)?;
        let metadata = File::from(rustix::io::dup(&fd).map_err(|e| io("project", e))?)
            .metadata()
            .map_err(|e| io("project", e))?;
        let mut snapshot = Self {
            root: (metadata.dev(), metadata.ino()),
            root_mode: metadata.permissions().mode() & 0o7777,
            entries: BTreeMap::new(),
            contents: BTreeMap::new(),
        };
        let mut quota = Quota { nodes: 0, bytes: 0 };
        walk(&fd, "", 0, &mut quota, &mut snapshot, true)?;
        Ok(snapshot)
    }

    pub fn fingerprint(&self) -> Result<String, CoreError> {
        let inputs: BTreeMap<_, _> = self
            .entries
            .iter()
            .filter(|(path, _)| !operational(path))
            .collect();
        let bytes = serde_json::to_vec(&(self.root, self.root_mode, inputs))
            .map_err(|e| io("restoration snapshot", e))?;
        Ok(crate::hash::sha256_hex(&bytes))
    }

    pub fn records(root: &Path) -> Result<Option<Self>, CoreError> {
        let rel = ".qboot/restoration";
        let Some((parent, name)) = parent(root, rel, false)? else {
            return Ok(None);
        };
        let fd = match openat(
            &parent,
            name.as_str(),
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => return Ok(None),
            Err(e) => return Err(io(rel, e)),
        };
        let metadata = File::from(rustix::io::dup(&fd).map_err(|e| io(rel, e))?)
            .metadata()
            .map_err(|e| io(rel, e))?;
        let mut snapshot = Self {
            root: (metadata.dev(), metadata.ino()),
            root_mode: metadata.permissions().mode() & 0o7777,
            entries: BTreeMap::new(),
            contents: BTreeMap::new(),
        };
        walk(
            &fd,
            "",
            0,
            &mut Quota { nodes: 0, bytes: 0 },
            &mut snapshot,
            false,
        )?;
        Ok(Some(snapshot))
    }
}

pub(crate) fn operational(path: &str) -> bool {
    matches!(path, ".qboot/lock" | ".qboot/knowledge/lock")
}

pub(crate) struct StoreLease(File);
impl Drop for StoreLease {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.0, rustix::fs::FlockOperation::Unlock);
    }
}
pub(crate) fn store_lease(root: &Path) -> Result<StoreLease, CoreError> {
    let rel = ".qboot/knowledge/lock";
    let (parent, name) =
        parent(root, rel, false)?.ok_or_else(|| io(rel, "missing knowledge directory"))?;
    let file = File::from(
        openat(
            &parent,
            name.as_str(),
            OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|e| io(rel, e))?,
    );
    let metadata = file.metadata().map_err(|e| io(rel, e))?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(io(
            rel,
            "knowledge lock must be an ordinary file without additional hard links",
        ));
    }
    rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive)
        .map_err(|e| io(rel, e))?;
    Ok(StoreLease(file))
}

/// Mutate only a held, freshly observed leaf after checking every ancestor's
/// identity. Namespace changes are detected again by the caller after each step.
pub(crate) fn apply(
    root: &Path,
    snapshot: &Snapshot,
    path: &str,
    mode: u32,
    directory: bool,
) -> Result<(), CoreError> {
    let exact_mode = Mode::from_raw_mode(mode.try_into().map_err(|e| io(path, e))?);
    let mut fd = root_fd(root)?;
    let metadata = File::from(rustix::io::dup(&fd).map_err(|e| io(path, e))?)
        .metadata()
        .map_err(|e| io(path, e))?;
    if (metadata.dev(), metadata.ino()) != snapshot.root
        || metadata.permissions().mode() & 0o7777 != snapshot.root_mode
    {
        return Err(io(path, "project root changed"));
    }
    let parts = pieces(path)?;
    let mut prefix = String::new();
    for part in &parts[..parts.len() - 1] {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(part);
        fd = openat(
            &fd,
            *part,
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| io(path, e))?;
        let actual = File::from(rustix::io::dup(&fd).map_err(|e| io(path, e))?)
            .metadata()
            .map_err(|e| io(path, e))?;
        let expected = snapshot
            .entries
            .get(&prefix)
            .ok_or_else(|| io(path, "missing observed parent"))?;
        if !expected.directory
            || actual.dev() != expected.device
            || actual.ino() != expected.inode
            || actual.permissions().mode() & 0o7777 != expected.mode
        {
            return Err(io(path, "restoration parent changed"));
        }
    }
    let name = parts[parts.len() - 1];
    if directory {
        if snapshot.entries.contains_key(path) {
            return Err(io(path, "restoration directory already exists"));
        }
        rustix::fs::mkdirat(&fd, name, Mode::from_raw_mode(0o700)).map_err(|e| io(path, e))?;
        let child = openat(
            &fd,
            name,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| io(path, e))?;
        rustix::fs::fchmod(&child, exact_mode).map_err(|e| io(path, e))?;
        rustix::fs::fsync(&child).map_err(|e| io(path, e))?;
    } else {
        let child = openat(
            &fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| io(path, e))?;
        let file = File::from(rustix::io::dup(&child).map_err(|e| io(path, e))?);
        let actual = file.metadata().map_err(|e| io(path, e))?;
        let expected = snapshot
            .entries
            .get(path)
            .ok_or_else(|| io(path, "missing observed file"))?;
        let mut bytes = Vec::new();
        (&file)
            .take(FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io(path, e))?;
        if !actual.is_file()
            || actual.nlink() != 1
            || expected.directory
            || actual.dev() != expected.device
            || actual.ino() != expected.inode
            || actual.permissions().mode() & 0o7777 != expected.mode
            || crate::hash::sha256_hex(&bytes) != expected.sha256
        {
            return Err(io(path, "restoration file changed"));
        }
        rustix::fs::fchmod(&child, exact_mode).map_err(|e| io(path, e))?;
        rustix::fs::fsync(&child).map_err(|e| io(path, e))?;
    }
    rustix::fs::fsync(&fd).map_err(|e| io(path, e))
}

struct Quota {
    nodes: usize,
    bytes: usize,
}

fn ignored(base: &str, name: &str) -> bool {
    // The restoration's own records are validated independently. Existing
    // publication staging and every knowledge object remain in this snapshot.
    (base == ".qboot" && name == "restoration")
        || matches!(
            name,
            ".git"
                | "target"
                | "node_modules"
                | "dist"
                | ".pnpm-store"
                | ".venv"
                | "__pycache__"
                | ".pytest_cache"
        )
}

fn walk(
    fd: &OwnedFd,
    base: &str,
    depth: usize,
    quota: &mut Quota,
    out: &mut Snapshot,
    skip_generated: bool,
) -> Result<(), CoreError> {
    use rustix::fs::{Dir, FileType};
    if depth > 32 {
        return Err(io(base, "restoration directory depth exceeds its budget"));
    }
    let mut names = Vec::new();
    for entry in Dir::read_from(fd).map_err(|e| io(base, e))? {
        let entry = entry.map_err(|e| io(base, e))?;
        let name = entry.file_name().to_str().map_err(|e| io(base, e))?;
        if matches!(name, "." | "..") {
            continue;
        }
        quota.nodes = quota
            .nodes
            .checked_add(1)
            .ok_or_else(|| io(base, "restoration node count overflow"))?;
        if quota.nodes > NODES {
            return Err(io(base, "restoration entry population exceeds its budget"));
        }
        if skip_generated && ignored(base, name) {
            continue;
        }
        let rel = if base.is_empty() {
            name.into()
        } else {
            format!("{base}/{name}")
        };
        validate_relative_path(&rel)?;
        if rel.len() > 2048 {
            return Err(io(&rel, "restoration path exceeds its budget"));
        }
        names.push((name.to_string(), rel));
    }
    names.sort();
    for (name, rel) in names {
        let stat = rustix::fs::statat(fd, name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|e| io(&rel, e))?;
        let directory = match FileType::from_raw_mode(stat.st_mode) {
            FileType::Directory => true,
            FileType::RegularFile => false,
            _ => return Err(io(&rel, "restoration refuses links and special files")),
        };
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let child = openat(
            fd,
            name.as_str(),
            if directory {
                flags | OFlags::DIRECTORY
            } else {
                flags
            },
            Mode::empty(),
        )
        .map_err(|e| io(&rel, e))?;
        let file = File::from(rustix::io::dup(&child).map_err(|e| io(&rel, e))?);
        let opened = rustix::fs::fstat(&child).map_err(|e| io(&rel, e))?;
        if opened.st_dev != stat.st_dev || opened.st_ino != stat.st_ino {
            return Err(io(&rel, "restoration path changed while opening"));
        }
        let before = file.metadata().map_err(|e| io(&rel, e))?;
        if before.is_dir() != directory
            || (!directory && (!before.is_file() || before.nlink() != 1))
        {
            return Err(io(
                &rel,
                "restoration requires ordinary files without additional hard links and ordinary directories",
            ));
        }
        let bytes = if directory {
            Vec::new()
        } else {
            if before.len() > FILE_BYTES as u64 {
                return Err(io(&rel, "restoration file exceeds its byte budget"));
            }
            let mut bytes = Vec::new();
            (&file)
                .take((FILE_BYTES as u64) + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| io(&rel, e))?;
            quota.bytes = quota
                .bytes
                .checked_add(bytes.len())
                .ok_or_else(|| io(&rel, "restoration byte count overflow"))?;
            if bytes.len() > FILE_BYTES || quota.bytes > TREE_BYTES {
                return Err(io(&rel, "restoration tree exceeds its byte budget"));
            }
            bytes
        };
        if directory {
            walk(&child, &rel, depth + 1, quota, out, skip_generated)?;
        }
        let after = file.metadata().map_err(|e| io(&rel, e))?;
        if before.len() != after.len()
            || before.modified().map_err(|e| io(&rel, e))?
                != after.modified().map_err(|e| io(&rel, e))?
            || before.permissions().mode() != after.permissions().mode()
            || (!directory && bytes.len() as u64 != after.len())
        {
            return Err(io(&rel, "restoration input changed while reading"));
        }
        out.entries.insert(
            rel.clone(),
            Version {
                directory,
                mode: before.permissions().mode() & 0o7777,
                device: before.dev(),
                inode: before.ino(),
                sha256: crate::hash::sha256_hex(&bytes),
            },
        );
        if !directory {
            out.contents.insert(rel, bytes);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn read_only_snapshot_keeps_original_bytes_modes_and_empty_directories() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join(".qboot/knowledge/receipts")).unwrap();
        fs::write(root.path().join("source.md"), "Original café\r\n").unwrap();
        fs::set_permissions(
            root.path().join("source.md"),
            fs::Permissions::from_mode(0o444),
        )
        .unwrap();
        let snapshot = Snapshot::capture(root.path()).unwrap();
        assert_eq!(
            snapshot.contents["source.md"],
            "Original café\r\n".as_bytes()
        );
        assert_eq!(snapshot.entries["source.md"].mode, 0o444);
        assert!(snapshot.entries[".qboot/knowledge/receipts"].directory);
        assert_eq!(
            snapshot.fingerprint().unwrap(),
            Snapshot::capture(root.path())
                .unwrap()
                .fingerprint()
                .unwrap()
        );
        fs::write(root.path().join("added.txt"), "New file").unwrap();
        assert_ne!(
            snapshot.fingerprint().unwrap(),
            Snapshot::capture(root.path())
                .unwrap()
                .fingerprint()
                .unwrap()
        );
    }

    #[test]
    fn snapshots_refuse_outside_links_hard_links_and_overlarge_files() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("original"), "Keep").unwrap();
        symlink(outside.path(), root.path().join("docs")).unwrap();
        assert!(Snapshot::capture(root.path()).is_err());
        fs::remove_file(root.path().join("docs")).unwrap();
        fs::hard_link(outside.path().join("original"), root.path().join("linked")).unwrap();
        assert!(Snapshot::capture(root.path()).is_err());
        fs::remove_file(root.path().join("linked")).unwrap();
        File::create(root.path().join("large"))
            .unwrap()
            .set_len((FILE_BYTES + 1) as u64)
            .unwrap();
        assert!(Snapshot::capture(root.path()).is_err());
        assert_eq!(
            fs::read_to_string(outside.path().join("original")).unwrap(),
            "Keep"
        );
    }
}
