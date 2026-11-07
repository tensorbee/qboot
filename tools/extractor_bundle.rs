//! Shared build-time payload validation; no project runtime configuration is read.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    pub target: String,
    pub profile: String,
    pub source_sha256: String,
    pub executable_sha256: String,
    pub bytes: usize,
}
pub fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
pub fn destination(root: &Path, target: &str, profile: &str) -> io::Result<PathBuf> {
    if ![target, profile].iter().all(|part| {
        !part.is_empty()
            && part.len() <= 128
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    }) {
        return Err(io::Error::other(
            "invalid extraction payload target/profile",
        ));
    }
    Ok(root
        .join("crates/qboot-app/.extract-worker")
        .join(target)
        .join(profile))
}
fn files(root: &Path, path: &Path, result: &mut Vec<PathBuf>) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_symlink() {
        return Err(io::Error::other("linked extractor build input"));
    }
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            files(root, &entry?.path(), result)?;
        }
    } else if metadata.is_file() {
        result.push(
            path.strip_prefix(root)
                .map_err(io::Error::other)?
                .to_path_buf(),
        );
    } else {
        return Err(io::Error::other("special extractor build input"));
    }
    Ok(())
}
pub fn source_fingerprint(root: &Path) -> io::Result<String> {
    let mut paths = vec![];
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "tools/extractor_bundle.rs",
        "assets",
        "crates/qboot-core/Cargo.toml",
        "crates/qboot-core/src",
        "crates/qboot-model/Cargo.toml",
        "crates/qboot-model/src",
        "crates/qboot-diagram/Cargo.toml",
        "crates/qboot-diagram/src",
        "crates/qboot-extract-worker/Cargo.toml",
        "crates/qboot-extract-worker/src",
    ] {
        files(root, &root.join(path), &mut paths)?;
    }
    paths.sort();
    let mut hasher = Sha256::new();
    for path in paths {
        let name = path
            .to_str()
            .ok_or_else(|| io::Error::other("non UTF-8 build input"))?
            .as_bytes();
        let bytes = read_bounded(&root.join(&path), MAX_BYTES)?;
        hasher.update((name.len() as u64).to_be_bytes());
        hasher.update(name);
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(&bytes);
    }
    Ok(hex::encode(hasher.finalize()))
}
pub fn read_bounded(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > limit as u64 {
        return Err(io::Error::other("payload input exceeds its bound"));
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other("payload input grew beyond its bound"));
    }
    Ok(bytes)
}
pub fn validate(root: &Path, target: &str, profile: &str) -> io::Result<(Vec<u8>, String)> {
    let directory = destination(root, target, profile)?;
    let manifest: Manifest =
        serde_json::from_slice(&read_bounded(&directory.join("manifest.json"), 4096)?)
            .map_err(io::Error::other)?;
    let bytes = read_bounded(&directory.join("worker"), MAX_BYTES)?;
    let sha = digest(&bytes);
    if manifest.version != 1
        || manifest.target != target
        || manifest.profile != profile
        || manifest.source_sha256 != source_fingerprint(root)?
        || manifest.bytes != bytes.len()
        || bytes.is_empty()
        || manifest.executable_sha256 != sha
    {
        return Err(io::Error::other(
            "extractor payload is stale or inconsistent; run cargo xtask extractor",
        ));
    }
    Ok((bytes, sha))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_destinations_cannot_escape_the_payload_directory() {
        for target in ["../escape", "a/b", "", "a\\b"] {
            assert!(destination(Path::new("/repo"), target, "debug").is_err());
        }
        assert!(destination(Path::new("/repo"), "aarch64-apple-darwin", "release").is_ok());
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod integrity_tests {
    use super::*;
    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "tools/extractor_bundle.rs",
            "crates/qboot-core/Cargo.toml",
            "crates/qboot-model/Cargo.toml",
            "crates/qboot-diagram/Cargo.toml",
            "crates/qboot-extract-worker/Cargo.toml",
        ] {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"fixture").unwrap();
        }
        for path in [
            "assets",
            "crates/qboot-core/src",
            "crates/qboot-model/src",
            "crates/qboot-diagram/src",
            "crates/qboot-extract-worker/src",
        ] {
            fs::create_dir_all(root.path().join(path)).unwrap();
        }
        root
    }
    #[test]
    fn payload_validation_binds_source_target_profile_length_and_exact_executable() {
        let root = fixture();
        let target = "aarch64-apple-darwin";
        let directory = destination(root.path(), target, "debug").unwrap();
        fs::create_dir_all(&directory).unwrap();
        let bytes = b"trusted test executable";
        let mut manifest = Manifest {
            version: 1,
            target: target.into(),
            profile: "debug".into(),
            source_sha256: source_fingerprint(root.path()).unwrap(),
            executable_sha256: digest(bytes),
            bytes: bytes.len(),
        };
        let save = |m: &Manifest| {
            fs::write(
                directory.join("manifest.json"),
                serde_json::to_vec(m).unwrap(),
            )
            .unwrap()
        };
        fs::write(directory.join("worker"), bytes).unwrap();
        save(&manifest);
        assert!(validate(root.path(), target, "debug").is_ok());
        manifest.profile = "release".into();
        save(&manifest);
        assert!(validate(root.path(), target, "debug").is_err());
        manifest.profile = "debug".into();
        save(&manifest);
        fs::write(directory.join("worker"), b"tampered").unwrap();
        assert!(validate(root.path(), target, "debug").is_err());
        fs::write(directory.join("worker"), bytes).unwrap();
        assert!(validate(root.path(), target, "debug").is_ok());
        fs::write(
            root.path().join("crates/qboot-extract-worker/src/added.rs"),
            b"changed",
        )
        .unwrap();
        assert!(validate(root.path(), target, "debug").is_err());
        fs::File::create(directory.join("oversized"))
            .unwrap()
            .set_len(MAX_BYTES as u64 + 1)
            .unwrap();
        assert!(read_bounded(&directory.join("oversized"), MAX_BYTES).is_err());
    }
}
