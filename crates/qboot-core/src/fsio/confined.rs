//! Descriptor-relative project I/O. User/project paths cannot redirect writes
//! through symlinked directories, destination files or predictable temp files.

use crate::{error::CoreError, fsio::WriteTags};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, Mode, OFlags, openat},
};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Component, Path},
    sync::atomic::{AtomicU64, Ordering},
};

mod append;
pub(crate) mod inventory;
pub(crate) mod transport;
pub(crate) use append::{append_baseline, append_checked};

/// Inspect a destination without following any path-component links.
pub(crate) fn ordinary_exists(root: &Path, rel: &str) -> Result<bool, CoreError> {
    Ok(ordinary_size(root, rel)?.is_some())
}

/// Metadata only, without opening or decoding document contents. Each parent
/// is held with NOFOLLOW and the leaf is inspected without following a link.
pub(crate) fn ordinary_size(root: &Path, rel: &str) -> Result<Option<u64>, CoreError> {
    ordinary_stat(root, rel)?
        .map(|stat| u64::try_from(stat.st_size).map_err(|e| io(rel, e)))
        .transpose()
}

/// Permission bits of an ordinary file, with the same no-follow rules as reads.
pub(crate) fn ordinary_mode(root: &Path, rel: &str) -> Result<Option<u32>, CoreError> {
    Ok(ordinary_stat(root, rel)?.map(|stat| u32::from(stat.st_mode) & 0o7777))
}

fn ordinary_stat(root: &Path, rel: &str) -> Result<Option<rustix::fs::Stat>, CoreError> {
    let Some((fd, name)) = parent(root, rel, false)? else {
        return Ok(None);
    };
    match rustix::fs::statat(&fd, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat)
            if rustix::fs::FileType::from_raw_mode(stat.st_mode)
                == rustix::fs::FileType::RegularFile =>
        {
            Ok(Some(stat))
        }
        Ok(_) => Err(io(rel, "destination is not an ordinary file")),
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(e) => Err(io(rel, e)),
    }
}

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
fn io(path: &str, e: impl std::fmt::Display) -> CoreError {
    CoreError::Io {
        path: path.into(),
        message: e.to_string(),
    }
}
fn root_fd(root: &Path) -> Result<OwnedFd, CoreError> {
    rustix::fs::open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| io("project", e))
}
fn pieces(rel: &str) -> Result<Vec<&str>, CoreError> {
    if rel.is_empty()
        || rel.contains('\\')
        || rel.chars().any(char::is_control)
        || Path::new(rel).is_absolute()
        || Path::new(rel)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || rel
            .split('/')
            .any(|p| p.is_empty() || matches!(p, "." | ".."))
    {
        return Err(CoreError::Refused(format!(
            "{rel} is not a path inside the project"
        )));
    }
    Ok(rel.split('/').collect())
}
/// Apply the same lexical rules as descriptor-relative reads/writes, without
/// opening a file. A literal `#` is a filename character here, not a citation.
pub(crate) fn validate_relative_path(rel: &str) -> Result<(), CoreError> {
    pieces(rel).map(|_| ())
}

fn parent(root: &Path, rel: &str, create: bool) -> Result<Option<(OwnedFd, String)>, CoreError> {
    let fd = root_fd(root)?;
    parent_at(&fd, rel, create)
}
fn parent_at(
    root: &OwnedFd,
    rel: &str,
    create: bool,
) -> Result<Option<(OwnedFd, String)>, CoreError> {
    let parts = pieces(rel)?;
    let mut fd = rustix::io::dup(root).map_err(|e| io(rel, e))?;
    for part in &parts[..parts.len() - 1] {
        if create {
            let mode = if rel.starts_with(".qboot/") {
                Mode::RUSR | Mode::WUSR | Mode::XUSR
            } else {
                Mode::from_raw_mode(0o777)
            };
            match rustix::fs::mkdirat(&fd, *part, mode) {
                Ok(()) => rustix::fs::fsync(&fd).map_err(|e| io(rel, e))?,
                Err(rustix::io::Errno::EXIST) => {}
                Err(e) => return Err(io(rel, e)),
            }
        }
        match openat(
            &fd,
            *part,
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(next) => fd = next,
            Err(rustix::io::Errno::NOENT) if !create => return Ok(None),
            Err(e) => return Err(io(rel, e)),
        }
    }
    Ok(Some((fd, parts[parts.len() - 1].into())))
}

pub(crate) fn is_directory(root: &Path, rel: &str) -> Result<bool, CoreError> {
    let Some((fd, name)) = parent(root, rel, false)? else {
        return Ok(false);
    };
    match rustix::fs::statat(&fd, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(
            rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::Directory
        ),
        Err(rustix::io::Errno::NOENT) => Ok(false),
        Err(e) => Err(io(rel, e)),
    }
}

pub fn read(root: &Path, rel: &str, limit: usize) -> Result<Option<Vec<u8>>, CoreError> {
    Ok(inspect(root, rel, limit)?.map(|file| file.bytes))
}

pub struct Inspected {
    pub bytes: Vec<u8>,
    pub mode: u32,
}

pub fn inspect(root: &Path, rel: &str, limit: usize) -> Result<Option<Inspected>, CoreError> {
    inspect_parent(parent(root, rel, false)?, rel, limit)
}
/// Keep recovery anchored to the already-open project directory, even if its
/// original path is renamed or replaced while the store is held.
pub(crate) fn inspect_at(
    root: &OwnedFd,
    rel: &str,
    limit: usize,
) -> Result<Option<Inspected>, CoreError> {
    inspect_parent(parent_at(root, rel, false)?, rel, limit)
}
fn inspect_parent(
    destination: Option<(OwnedFd, String)>,
    rel: &str,
    limit: usize,
) -> Result<Option<Inspected>, CoreError> {
    use std::os::unix::fs::PermissionsExt;
    let Some((parent, name)) = destination else {
        return Ok(None);
    };
    let fd = match openat(
        &parent,
        name.as_str(),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(io(rel, e)),
    };
    let file = File::from(fd);
    let metadata = file.metadata().map_err(|e| io(rel, e))?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(CoreError::Refused(format!(
            "{rel} is not an ordinary file within the read budget"
        )));
    }
    let mut bytes = Vec::new();
    (&file)
        .take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| io(rel, e))?;
    if bytes.len() > limit {
        return Err(CoreError::Refused(format!("{rel} exceeds the read budget")));
    }
    let after = file.metadata().map_err(|e| io(rel, e))?;
    if metadata.len() != after.len()
        || metadata.modified().ok() != after.modified().ok()
        || metadata.permissions().mode() != after.permissions().mode()
    {
        return Err(io(rel, "file changed during inspection"));
    }
    Ok(Some(Inspected {
        bytes,
        mode: metadata.permissions().mode() & 0o777,
    }))
}

pub fn write(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    tags: Option<&WriteTags>,
) -> Result<(), CoreError> {
    write_mode(root, rel, bytes, tags, None, None)
}

/// Optional creation mode still obeys umask; an exact mode preserves recorded
/// permission bits when a staged publication is reconstructed.
pub fn write_mode(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    tags: Option<&WriteTags>,
    creation_mode: Option<u32>,
    exact_mode: Option<u32>,
) -> Result<(), CoreError> {
    write_options(root, rel, bytes, tags, creation_mode, exact_mode, false)
}

pub(crate) fn write_new(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    creation_mode: u32,
    exact_mode: Option<u32>,
) -> Result<(), CoreError> {
    write_options(
        root,
        rel,
        bytes,
        None,
        Some(creation_mode),
        exact_mode,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn write_options(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    tags: Option<&WriteTags>,
    creation_mode: Option<u32>,
    exact_mode: Option<u32>,
    no_replace: bool,
) -> Result<(), CoreError> {
    let (parent, name) = parent(root, rel, true)?
        .ok_or_else(|| CoreError::Refused("missing write directory".into()))?;
    let existing = match rustix::fs::statat(&parent, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat)
            if rustix::fs::FileType::from_raw_mode(stat.st_mode)
                == rustix::fs::FileType::RegularFile =>
        {
            Some(
                Mode::from_raw_mode(stat.st_mode) & Mode::RWXU
                    | Mode::from_raw_mode(stat.st_mode) & Mode::RWXG
                    | Mode::from_raw_mode(stat.st_mode) & Mode::RWXO,
            )
        }
        Ok(_) => {
            return Err(CoreError::Refused(format!(
                "{rel} is a link or special file; it cannot be overwritten"
            )));
        }
        Err(rustix::io::Errno::NOENT) => None,
        Err(e) => return Err(io(rel, e)),
    };
    if no_replace && existing.is_some() {
        return Err(io(rel, "publication path already exists"));
    }
    let default_mode = if let Some(mode) = creation_mode {
        Mode::from_raw_mode((mode & 0o777) as _)
    } else if rel.starts_with(".qboot/") {
        Mode::RUSR | Mode::WUSR
    } else {
        Mode::from_raw_mode(0o666)
    };
    let mut attempts = 0;
    let (temp, mut file) = loop {
        let temp = format!(
            ".qboot-{}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        );
        match openat(
            &parent,
            temp.as_str(),
            OFlags::WRONLY
                | OFlags::CREATE
                | OFlags::EXCL
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            default_mode,
        ) {
            Ok(fd) => break (temp, File::from(fd)),
            Err(rustix::io::Errno::EXIST) if attempts < 32 => attempts += 1,
            Err(e) => return Err(io(rel, e)),
        }
    };
    let result = (|| {
        file.write_all(bytes).map_err(|e| io(rel, e))?;
        if let Some(mode) = exact_mode
            .map(|m| Mode::from_raw_mode((m & 0o777) as _))
            .or(existing)
        {
            rustix::fs::fchmod(&file, mode).map_err(|e| io(rel, e))?;
        }
        file.sync_all().map_err(|e| io(rel, e))?;
        if let Some(tags) = tags {
            tags.record(&root.join(rel), bytes);
        }
        if no_replace {
            rustix::fs::linkat(
                &parent,
                temp.as_str(),
                &parent,
                name.as_str(),
                AtFlags::empty(),
            )
            .map_err(|e| io(rel, e))?;
            rustix::fs::fsync(&parent).map_err(|e| io(rel, e))?;
            rustix::fs::unlinkat(&parent, temp.as_str(), AtFlags::empty())
                .map_err(|e| io(rel, e))?;
        } else {
            rustix::fs::renameat(&parent, temp.as_str(), &parent, name.as_str())
                .map_err(|e| io(rel, e))?;
        }
        rustix::fs::fsync(&parent).map_err(|e| io(rel, e))
    })();
    if result.is_err() {
        let _ = rustix::fs::unlinkat(&parent, temp.as_str(), AtFlags::empty());
    }
    result
}

/// Move a complete, private payload into place. There is no temporary output
/// file in the source tree. Cross-filesystem moves fail before replacing it.
pub fn publish(root: &Path, payload: &str, rel: &str) -> Result<(), CoreError> {
    let (from, name) =
        parent(root, payload, false)?.ok_or_else(|| io(payload, "payload is missing"))?;
    let (to, target) =
        parent(root, rel, true)?.ok_or_else(|| io(rel, "destination parent is missing"))?;
    rustix::fs::renameat(&from, name.as_str(), &to, target.as_str()).map_err(|e| io(rel, e))?;
    rustix::fs::fsync(&to).map_err(|e| io(rel, e))?;
    rustix::fs::fsync(&from).map_err(|e| io(payload, e))
}

pub(crate) fn same_filesystem(root: &Path, payload: &str, rel: &str) -> Result<(), CoreError> {
    let (from, _) =
        parent(root, payload, false)?.ok_or_else(|| io(payload, "payload parent is missing"))?;
    let (to, _) =
        parent(root, rel, true)?.ok_or_else(|| io(rel, "destination parent is missing"))?;
    if rustix::fs::fstat(&from).map_err(|e| io(payload, e))?.st_dev
        != rustix::fs::fstat(&to).map_err(|e| io(rel, e))?.st_dev
    {
        return Err(io(
            rel,
            "reviewed publication requires destinations on the project filesystem",
        ));
    }
    Ok(())
}

pub fn remove(root: &Path, rel: &str) -> Result<(), CoreError> {
    let Some((fd, name)) = parent(root, rel, false)? else {
        return Ok(());
    };
    match rustix::fs::unlinkat(&fd, name.as_str(), AtFlags::empty()) {
        Ok(()) => rustix::fs::fsync(&fd).map_err(|e| io(rel, e)),
        Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(e) => Err(io(rel, e)),
    }
}

pub(super) fn lock_file(root: &Path) -> Result<File, CoreError> {
    use std::os::unix::fs::MetadataExt;
    let rel = ".qboot/lock";
    let (parent, name) = parent(root, rel, true)?
        .ok_or_else(|| CoreError::Refused("missing lock directory".into()))?;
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
        return Err(CoreError::Refused(
            "project lock must be an ordinary file with no additional hard links".into(),
        ));
    }
    Ok(file)
}

/// Enumerate artifact directories through opened descriptors, with finite work.
pub fn artifact_files(root: &Path) -> Result<Vec<String>, CoreError> {
    use rustix::fs::{Dir, FileType};
    fn walk(
        fd: &OwnedFd,
        base: &str,
        depth: usize,
        nodes: &mut usize,
        out: &mut Vec<String>,
    ) -> Result<(), CoreError> {
        if depth > 32 {
            return Err(io(base, "artifact directory depth exceeds its budget"));
        }
        for entry in Dir::read_from(fd).map_err(|e| io(base, e))? {
            let entry = entry.map_err(|e| io(base, e))?;
            let name = entry.file_name().to_str().map_err(|e| io(base, e))?;
            *nodes += 1;
            if *nodes > 20_000 {
                return Err(io(base, "artifact entry count exceeds its budget"));
            }
            if name.starts_with('.')
                || name.ends_with(".tmp")
                || crate::project::IGNORED_DIRS.contains(&name)
            {
                continue;
            }
            let rel = format!("{base}/{name}");
            pieces(&rel)?;
            let stat =
                rustix::fs::statat(fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|e| io(&rel, e))?;
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => {
                    let child = openat(
                        fd,
                        name,
                        OFlags::RDONLY
                            | OFlags::DIRECTORY
                            | OFlags::NOFOLLOW
                            | OFlags::NONBLOCK
                            | OFlags::CLOEXEC,
                        Mode::empty(),
                    )
                    .map_err(|e| io(&rel, e))?;
                    walk(&child, &rel, depth + 1, nodes, out)?;
                }
                FileType::RegularFile => out.push(rel),
                _ => {
                    return Err(io(
                        &rel,
                        "artifact links and special files are not supported",
                    ));
                }
            }
        }
        Ok(())
    }
    let root = root_fd(root)?;
    let mut out = Vec::new();
    for name in crate::project::ROOT_FILES {
        match rustix::fs::statat(&root, *name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(s) if FileType::from_raw_mode(s.st_mode) == FileType::RegularFile => {
                out.push(name.to_string())
            }
            Ok(_) => return Err(io(name, "root artifact must be an ordinary file")),
            Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(io(name, e)),
        }
    }
    let mut nodes = 0;
    for name in crate::project::ARTIFACT_DIRS {
        match openat(
            &root,
            *name,
            OFlags::RDONLY
                | OFlags::DIRECTORY
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => walk(&fd, name, 0, &mut nodes, &mut out)?,
            Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(io(name, e)),
        }
    }
    out.sort();
    Ok(out)
}
