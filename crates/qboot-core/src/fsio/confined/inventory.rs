//! Metadata-only code inventory for planning. Canonical artifacts keep their
//! existing population witness and publication rules; generated plan documents
//! cannot change this separate code-file witness during their own publication.
use super::*;
use std::collections::BTreeMap;

pub(crate) const KEY: &str = "@code-files";

pub(crate) fn files(root: &Path) -> Result<BTreeMap<String, u32>, CoreError> {
    use rustix::fs::{Dir, FileType};
    fn walk(
        fd: &OwnedFd,
        base: &str,
        depth: usize,
        nodes: &mut usize,
        out: &mut BTreeMap<String, u32>,
    ) -> Result<(), CoreError> {
        if depth > 32 {
            return Err(io(base, "code inventory depth exceeds its budget"));
        }
        for entry in Dir::read_from(fd).map_err(|e| io(base, e))? {
            let entry = entry.map_err(|e| io(base, e))?;
            let name = entry.file_name().to_str().map_err(|e| io(base, e))?;
            if matches!(name, "." | "..") {
                continue;
            }
            *nodes += 1;
            if *nodes > 20_000 || out.len() >= 4096 {
                return Err(io(base, "code inventory population exceeds its budget"));
            }
            if crate::project::IGNORED_DIRS.contains(&name)
                || matches!(
                    name,
                    ".pnpm-store" | ".venv" | "__pycache__" | ".pytest_cache"
                )
                || (base.is_empty()
                    && (crate::project::ARTIFACT_DIRS.contains(&name)
                        || crate::project::ROOT_FILES.contains(&name)))
            {
                continue;
            }
            let rel = if base.is_empty() {
                name.into()
            } else {
                format!("{base}/{name}")
            };
            pieces(&rel)?;
            if rel.len() > 2048 {
                return Err(io(&rel, "code inventory path exceeds its budget"));
            }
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
                FileType::RegularFile => {
                    out.insert(rel, u32::from(stat.st_mode) & 0o7777);
                }
                _ => {
                    return Err(io(
                        &rel,
                        "code inventory links and special files are not supported",
                    ));
                }
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(&root_fd(root)?, "", 0, &mut 0, &mut out)?;
    Ok(out)
}

pub(crate) fn token(files: &BTreeMap<String, u32>) -> Result<String, CoreError> {
    let bytes = serde_json::to_vec(files).map_err(|e| io("code inventory", e))?;
    Ok(crate::hash::sha256_hex(&bytes))
}

pub(crate) fn require(root: &Path, expected: &str) -> Result<(), CoreError> {
    if token(&files(root)?)? != expected {
        return Err(CoreError::Refused(
            "code file population or permissions changed during planning review".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    #[test]
    fn names_and_permissions_are_bound_but_generated_artifacts_and_file_bytes_are_separate() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/lib.rs"), "first\r\n").unwrap();
        let original = token(&files(dir.path()).unwrap()).unwrap();
        fs::write(dir.path().join("src/lib.rs"), "second\n").unwrap();
        require(dir.path(), &original).unwrap(); // StageInputs, not this inventory, binds code bytes.
        fs::create_dir(dir.path().join("docs")).unwrap();
        fs::write(dir.path().join("docs/review.md"), "Generated report.").unwrap();
        require(dir.path(), &original).unwrap();
        fs::set_permissions(
            dir.path().join("src/lib.rs"),
            fs::Permissions::from_mode(0o444),
        )
        .unwrap();
        assert!(require(dir.path(), &original).is_err());
        let permissions = token(&files(dir.path()).unwrap()).unwrap();
        fs::write(dir.path().join("new.rs"), "").unwrap();
        assert!(require(dir.path(), &permissions).is_err());
    }

    #[test]
    fn symlinks_and_population_overflow_cannot_produce_a_partial_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), dir.path().join("src")).unwrap();
        assert!(files(dir.path()).is_err());
        fs::remove_file(dir.path().join("src")).unwrap();
        for i in 0..4097 {
            fs::write(dir.path().join(format!("file-{i}")), "").unwrap();
        }
        assert!(files(dir.path()).is_err());
    }
}
