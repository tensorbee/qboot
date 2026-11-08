//! Low-level confined checks. These capabilities do not grant plan approval or
//! qualify a guard; the Engine must establish those authorities separately.
//! Unsupported backends and failed canaries stop without an unrestricted retry.
//! The initial Python guard adapter forbids subprocesses. General toolchain
//! checks need a separately qualified process-tree backend; no group-only
//! cleanup claim is used to authorize daemon-capable generated code.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::{error::CoreError, fsio::confined, hash::sha256_hex};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

mod runtime;
pub use runtime::PythonRuntime;
#[cfg(target_os = "macos")]
mod macos;

const COPY_BYTES: usize = 64 * 1024 * 1024;
const EXECUTABLE_BYTES: usize = 64 * 1024 * 1024;
fn refused(message: impl std::fmt::Display) -> CoreError {
    CoreError::Refused(format!("confined check: {message}"))
}
fn json_hash(value: &impl Serialize) -> Result<String, CoreError> {
    serde_json::to_vec(value)
        .map(|b| sha256_hex(&b))
        .map_err(refused)
}
/// An exact, already-inspected input. No live host-tree copy or Git control
/// directory is exposed to project code. The caller still owns source provenance.
pub struct CheckFile {
    pub bytes: Vec<u8>,
    pub mode: u32,
}
/// An owned, newly created copy, never a caller-labelled writable host path.
pub struct DisposableCopy {
    directory: tempfile::TempDir,
    path: PathBuf,
    inputs: BTreeMap<String, String>,
}
impl DisposableCopy {
    pub fn from_files(files: &BTreeMap<String, CheckFile>) -> Result<Self, CoreError> {
        if files.is_empty() || files.len() > 4096 {
            return Err(refused("copy requires 1..4096 explicit inputs"));
        }
        let directory = tempfile::Builder::new()
            .prefix("qboot-check-")
            .tempdir()
            .map_err(refused)?;
        let path = directory.path().join("copy");
        fs::create_dir(&path).map_err(refused)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).map_err(refused)?;
        let path = path.canonicalize().map_err(refused)?;
        let mut total = 0usize;
        let mut names = std::collections::BTreeSet::new();
        let mut inputs = BTreeMap::new();
        for (name, file) in files {
            confined::validate_relative_path(name)?;
            let lower = name.to_ascii_lowercase();
            if lower.split('/').any(|c| c == ".git" || c == ".qboot-check")
                || !names.insert(lower)
                || file.mode & !0o777 != 0
                || file.mode & 0o400 == 0
                || file.bytes.len() > 32 * 1024 * 1024
            {
                return Err(refused(
                    "unsafe, aliased, unreadable or oversized copy input",
                ));
            }
            total = total
                .checked_add(file.bytes.len())
                .ok_or_else(|| refused("copy size overflow"))?;
            if total > COPY_BYTES {
                return Err(refused("copy exceeds 64 MiB"));
            }
            confined::write_new(&path, name, &file.bytes, file.mode, Some(file.mode))?;
            let actual = confined::inspect(&path, name, file.bytes.len())?
                .ok_or_else(|| refused("staged input missing"))?;
            if actual.bytes != file.bytes || actual.mode != file.mode {
                return Err(refused("copy input differs after staging"));
            }
            inputs.insert(
                name.clone(),
                format!("{}:{:o}", sha256_hex(&file.bytes), file.mode),
            );
        }
        for name in [
            ".qboot-check/home",
            ".qboot-check/tmp",
            ".qboot-check/cache",
        ] {
            fs::create_dir_all(path.join(name)).map_err(refused)?;
        }
        Ok(Self {
            directory,
            path,
            inputs,
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub(crate) fn require_inputs_current(&self) -> Result<(), CoreError> {
        if self
            .directory
            .path()
            .join("copy")
            .canonicalize()
            .map_err(refused)?
            != self.path
        {
            return Err(refused("copy location changed"));
        }
        let mut directories = std::collections::BTreeSet::new();
        for path in self.inputs.keys() {
            let mut parent = Path::new(path).parent();
            while let Some(path) = parent.filter(|p| !p.as_os_str().is_empty()) {
                directories.insert(path.to_owned());
                parent = path.parent();
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut pending = vec![self.path.clone()];
        let mut entries = 0usize;
        while let Some(directory) = pending.pop() {
            for entry in fs::read_dir(&directory).map_err(refused)? {
                let entry = entry.map_err(refused)?;
                let path = entry.path();
                let relative = path.strip_prefix(&self.path).map_err(refused)?;
                if relative == Path::new(".qboot-check") {
                    continue;
                }
                entries += 1;
                if entries > 32768 {
                    return Err(refused("copy inventory exceeds its entry budget"));
                }
                let kind = entry.file_type().map_err(refused)?;
                if kind.is_dir() && directories.remove(relative) {
                    pending.push(path);
                } else if kind.is_file() {
                    let name = relative
                        .to_str()
                        .ok_or_else(|| refused("non UTF-8 copy entry"))?;
                    if !self.inputs.contains_key(name) {
                        return Err(refused("uninspected file appeared in the copy"));
                    }
                    seen.insert(name.to_owned());
                } else {
                    return Err(refused("uninspected, linked or special copy entry"));
                }
            }
        }
        if !directories.is_empty() || seen.len() != self.inputs.len() {
            return Err(refused("copy population changed"));
        }
        for (path, token) in &self.inputs {
            let current = confined::inspect(&self.path, path, 32 * 1024 * 1024)?
                .ok_or_else(|| refused("copy input missing"))?;
            if format!("{}:{:o}", sha256_hex(&current.bytes), current.mode) != *token {
                return Err(refused("copy inputs changed before execution"));
            }
        }
        Ok(())
    }
}
/// Only application-bundled bytes and an application-owned digest may construct
/// this. Uploaded documents, project metadata and model output are not authorities.
pub struct PinnedCheckLauncher {
    bytes: Vec<u8>,
    sha256: String,
}
impl PinnedCheckLauncher {
    pub fn from_bundled_bytes(bytes: &[u8], expected: &str) -> Result<Self, CoreError> {
        if bytes.is_empty()
            || bytes.len() > EXECUTABLE_BYTES
            || !crate::knowledge::catalogue::valid_sha256(expected)
            || sha256_hex(bytes) != expected
        {
            return Err(refused("bootstrap does not match its trusted bundle"));
        }
        Ok(Self {
            bytes: bytes.to_vec(),
            sha256: expected.into(),
        })
    }
    fn stage(&self) -> Result<tempfile::TempDir, CoreError> {
        let directory = tempfile::Builder::new()
            .prefix("qboot-check-bootstrap-")
            .tempdir()
            .map_err(refused)?;
        confined::write_new(
            directory.path(),
            "launcher",
            &self.bytes,
            0o500,
            Some(0o500),
        )?;
        let file = confined::inspect(directory.path(), "launcher", EXECUTABLE_BYTES)?
            .ok_or_else(|| refused("staged bootstrap missing"))?;
        if sha256_hex(&file.bytes) != self.sha256 || file.mode != 0o500 {
            return Err(refused("staged bootstrap changed"));
        }
        Ok(directory)
    }
}
/// Application-supplied local TCP grant. It is intentionally not deserializable.
/// The Engine must obtain exact grants from an operator-approved plan, never
/// infer one from a document, model response or failed connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct LoopbackEndpoint {
    port: u16,
}
impl LoopbackEndpoint {
    pub fn from_application_grant(port: u16) -> Result<Self, CoreError> {
        if port == 0 {
            return Err(refused("a local service needs an exact nonzero port"));
        }
        Ok(Self { port })
    }
}
/// Exact boundary evidence for an invocation, not reusable guard/plan approval.
/// System runtime libraries remain OS trust; this is not a hermetic VM claim.
#[derive(Debug, Serialize)]
pub struct IsolationEvidence {
    pub version: u32,
    pub backend: String,
    pub backend_sha256: String,
    pub launcher_sha256: String,
    pub per_process_limits: BTreeMap<String, u64>,
    pub adapter_source_sha256: String,
    pub runtime_sha256: String,
    pub runtime_inventory_sha256: String,
    pub os_version_sha256: String,
    pub copy_inputs: BTreeMap<String, String>,
    pub inputs_read_only: bool,
    pub environment: BTreeMap<String, String>,
    pub profile: String,
    pub command: Vec<String>,
    pub local_services: Vec<LoopbackEndpoint>,
    pub canary_stdout_sha256: String,
    pub stdout_sha256: String,
    pub stderr_sha256: String,
}
#[derive(Debug)]
pub struct IsolatedResult {
    pub raw: super::process::RawStepResult,
    pub evidence: IsolationEvidence,
}
impl IsolationEvidence {
    /// Recheck runtime/OS/policy witnesses. This is only current evidence data;
    /// original project inputs, guard review and approval remain separate.
    pub fn require_runtime_current(&self) -> Result<(), CoreError> {
        #[cfg(target_os = "macos")]
        {
            macos::require_runtime_current(self)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(refused("no qualified isolation backend for this platform"))
        }
    }
}
fn adapter_source_hash() -> Result<String, CoreError> {
    json_hash(&(
        include_str!("isolation.rs"),
        include_str!("isolation/runtime.rs"),
        include_str!("isolation/macos.rs"),
        include_str!("process.rs"),
    ))
}
/// One invocation per owned copy. No Clone/Deserialize or arbitrary cwd/program.
pub struct ConfinedCheck<'a> {
    copy: &'a DisposableCopy,
    runtime: &'a PythonRuntime,
    launcher: &'a PinnedCheckLauncher,
    services: Vec<LoopbackEndpoint>,
    inputs_read_only: bool,
}
impl<'a> ConfinedCheck<'a> {
    pub fn offline(
        copy: &'a DisposableCopy,
        runtime: &'a PythonRuntime,
        launcher: &'a PinnedCheckLauncher,
    ) -> Result<Self, CoreError> {
        Self::with_application_grants(copy, runtime, launcher, &[])
    }
    pub fn with_application_grants(
        copy: &'a DisposableCopy,
        runtime: &'a PythonRuntime,
        launcher: &'a PinnedCheckLauncher,
        services: &[LoopbackEndpoint],
    ) -> Result<Self, CoreError> {
        if !cfg!(target_os = "macos") {
            return Err(refused("no qualified isolation backend for this platform"));
        }
        if services.len() > 16 || services.windows(2).any(|p| p[0] >= p[1]) {
            return Err(refused(
                "local service grants must be bounded, unique and sorted",
            ));
        }
        copy.require_inputs_current()?;
        Ok(Self {
            copy,
            runtime,
            launcher,
            services: services.to_vec(),
            inputs_read_only: false,
        })
    }
    /// Guards inspect immutable inputs and may write only the private runtime
    /// scratch area (HOME/TMPDIR/cache), not their own checker or subjects.
    pub fn read_only_guard(
        copy: &'a DisposableCopy,
        runtime: &'a PythonRuntime,
        launcher: &'a PinnedCheckLauncher,
        services: &[LoopbackEndpoint],
    ) -> Result<Self, CoreError> {
        let mut check = Self::with_application_grants(copy, runtime, launcher, services)?;
        check.inputs_read_only = true;
        Ok(check)
    }
    pub fn run(
        self,
        arguments: &[String],
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<IsolatedResult, CoreError> {
        if cancel.is_cancelled() {
            return Err(refused("cancelled before isolation startup"));
        }
        if arguments.is_empty()
            || arguments.len() > 128
            || arguments.iter().any(|s| s.len() > 8192 || s.contains('\0'))
            || timeout.is_zero()
            || timeout > Duration::from_secs(300)
        {
            return Err(refused("invalid check arguments or deadline"));
        }
        // The script is always an inspected copy input; interpreter flags and
        // inline code cannot be smuggled in as the entry point.
        confined::validate_relative_path(&arguments[0])?;
        if !self.copy.inputs.contains_key(&arguments[0]) || !arguments[0].ends_with(".py") {
            return Err(refused(
                "Python check entry must be an explicit .py copy input",
            ));
        }
        self.copy.require_inputs_current()?;
        #[cfg(target_os = "macos")]
        {
            macos::execute(self, arguments, timeout, cancel)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(refused("no qualified isolation backend for this platform"))
        }
    }
}
