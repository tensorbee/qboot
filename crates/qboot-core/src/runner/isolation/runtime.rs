use super::*;
use std::{io::Read, os::unix::fs::MetadataExt};

/// Trusted installed Python, resolved by the application rather than project
/// PATH. Unknown layouts stop instead of granting an arbitrary host directory.
pub struct PythonRuntime {
    pub(super) executable: PathBuf,
    pub(super) root: PathBuf,
    pub(super) sha256: String,
    pub(super) inventory_sha256: String,
}
impl PythonRuntime {
    pub fn from_trusted_installation(path: &Path) -> Result<Self, CoreError> {
        if !cfg!(target_os = "macos") || !path.is_absolute() {
            return Err(refused("unsupported Python runtime/platform"));
        }
        let executable = path.canonicalize().map_err(refused)?;
        let s = executable
            .to_str()
            .ok_or_else(|| refused("non UTF-8 runtime"))?;
        let mut root = None;
        for prefix in ["/opt/homebrew/Cellar/", "/usr/local/Cellar/"] {
            if let Some(tail) = s.strip_prefix(prefix) {
                let parts = tail.split('/').collect::<Vec<_>>();
                if parts.len() >= 4
                    && (parts[0] == "python" || parts[0].starts_with("python@"))
                    && parts[1]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                    && !parts[1].is_empty()
                    && executable
                        .file_name()
                        .is_some_and(|p| p.to_string_lossy().starts_with("python3"))
                {
                    root = Some(PathBuf::from(format!("{prefix}{}/{}", parts[0], parts[1])));
                }
            }
        }
        let root =
            root.ok_or_else(|| refused("Python installation layout is not yet supported"))?;
        let bytes = read_file(&executable, EXECUTABLE_BYTES)?;
        let metadata = fs::metadata(&executable).map_err(refused)?;
        if metadata.mode() & 0o111 == 0 || metadata.mode() & 0o6000 != 0 {
            return Err(refused(
                "runtime is not an ordinary unprivileged executable",
            ));
        }
        let sha256 = sha256_hex(&bytes);
        let inventory_sha256 = inventory(&root)?;
        Ok(Self {
            executable,
            root,
            sha256,
            inventory_sha256,
        })
    }
    pub(super) fn require_current(&self) -> Result<(), CoreError> {
        if sha256_hex(&read_file(&self.executable, EXECUTABLE_BYTES)?) != self.sha256
            || inventory(&self.root)? != self.inventory_sha256
        {
            return Err(refused("trusted runtime changed"));
        }
        Ok(())
    }
}
pub(super) fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>, CoreError> {
    let metadata = fs::symlink_metadata(path).map_err(refused)?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(refused("runtime input is linked, special or oversized"));
    }
    let mut result = vec![];
    fs::File::open(path)
        .map_err(refused)?
        .take(limit as u64 + 1)
        .read_to_end(&mut result)
        .map_err(refused)?;
    if result.len() > limit {
        return Err(refused("runtime input grew beyond its bound"));
    }
    Ok(result)
}
fn inventory(root: &Path) -> Result<String, CoreError> {
    let mut paths = vec![root.to_path_buf()];
    let mut entries = BTreeMap::new();
    let mut total = 0u64;
    while let Some(path) = paths.pop() {
        let metadata = fs::symlink_metadata(&path).map_err(refused)?;
        let rel = path
            .strip_prefix(root)
            .map_err(refused)?
            .to_str()
            .ok_or_else(|| refused("non UTF-8 runtime entry"))?
            .to_owned();
        let token = if metadata.is_symlink() {
            format!(
                "link:{:?}:{:o}",
                fs::read_link(&path).map_err(refused)?,
                metadata.mode()
            )
        } else if metadata.is_dir() {
            for entry in fs::read_dir(&path).map_err(refused)? {
                paths.push(entry.map_err(refused)?.path());
            }
            format!("dir:{:o}", metadata.mode())
        } else if metadata.is_file() {
            if metadata.mode() & 0o6000 != 0 {
                return Err(refused("privileged runtime file is not permitted"));
            }
            total = total
                .checked_add(metadata.len())
                .ok_or_else(|| refused("runtime size overflow"))?;
            if total > 512 * 1024 * 1024 {
                return Err(refused("runtime exceeds inventory budget"));
            }
            format!(
                "{}:{:o}",
                sha256_hex(&read_file(&path, EXECUTABLE_BYTES)?),
                metadata.mode()
            )
        } else {
            return Err(refused("special runtime entry"));
        };
        entries.insert(rel, token);
        if entries.len() + paths.len() > 50000 {
            return Err(refused("runtime inventory exceeds file budget"));
        }
    }
    json_hash(&entries)
}
