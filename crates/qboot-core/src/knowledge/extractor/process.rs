//! The parent controls the executable, frame order, deadline and cancellation.
//! Parser dependencies remain in the separate worker process.
use super::*;
use crate::{fsio::confined, knowledge::store::Receipt};
use std::{
    io::Write as _,
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        process::CommandExt,
    },
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    process::{Child, Command},
};
use tokio_util::sync::CancellationToken;
const EXECUTABLE_BYTES: usize = 64 * 1024 * 1024;
fn error(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}
fn io_error(error: impl std::fmt::Display) -> CoreError {
    self::error(error.to_string().chars().take(2048).collect::<String>())
}
/// The expected digest comes from the application's bundle, never a project or
/// uploaded document. Copying pinned bytes into a private job directory avoids
/// spawning a path whose contents can change between checking and execution.
pub struct PinnedWorker {
    bytes: Vec<u8>,
    sha256: String,
}
impl PinnedWorker {
    /// Only use application-embedded bytes and their compiled-in digest here.
    /// Project metadata and uploaded files are never executable authorities.
    pub fn from_bundled_bytes(bytes: &[u8], expected_sha256: &str) -> Result<Self, CoreError> {
        if bytes.is_empty()
            || bytes.len() > EXECUTABLE_BYTES
            || !valid_sha256(expected_sha256)
            || sha256_hex(bytes) != expected_sha256
        {
            return Err(error("embedded worker does not match the trusted bundle"));
        }
        Ok(Self {
            bytes: bytes.to_vec(),
            sha256: expected_sha256.into(),
        })
    }
    pub fn pin(path: &Path, expected_sha256: &str) -> Result<Self, CoreError> {
        if !path.is_absolute() || !valid_sha256(expected_sha256) {
            return Err(error(
                "worker executable needs a trusted absolute path and digest",
            ));
        }
        let path = path.canonicalize().map_err(io_error)?;
        let relative = path
            .strip_prefix("/")
            .map_err(io_error)?
            .to_str()
            .ok_or_else(|| error("worker path is not UTF-8"))?;
        let file = confined::inspect(Path::new("/"), relative, EXECUTABLE_BYTES)?
            .ok_or_else(|| error("bundled worker is missing"))?;
        if file.mode & 0o111 == 0 || sha256_hex(&file.bytes) != expected_sha256 {
            return Err(error("worker executable does not match the trusted bundle"));
        }
        Ok(Self {
            bytes: file.bytes,
            sha256: expected_sha256.into(),
        })
    }
    fn stage(&self) -> Result<tempfile::TempDir, CoreError> {
        let directory = tempfile::Builder::new()
            .prefix("qboot-extract-")
            .tempdir()
            .map_err(io_error)?;
        let path = directory.path().join("worker");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&path)
            .map_err(io_error)?;
        file.write_all(&self.bytes).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o500))
            .map_err(io_error)?;
        let staged = confined::inspect(directory.path(), "worker", EXECUTABLE_BYTES)?
            .ok_or_else(|| error("staged worker is missing"))?;
        if sha256_hex(&staged.bytes) != self.sha256 {
            return Err(error("staged worker bytes changed"));
        }
        Ok(directory)
    }
    pub async fn extract(
        &self,
        receipt: &Receipt,
        raw: &[u8],
        policy: &Policy,
        cancel: CancellationToken,
    ) -> Result<ExtractedSource, CoreError> {
        policy.validate().map_err(io_error)?;
        if raw.len() > policy.raw_bytes || sha256_hex(raw) != receipt.body.original_sha256 {
            return Err(error(
                "document bytes exceed policy or differ from their receipt",
            ));
        }
        let format = match receipt.body.format {
            crate::knowledge::scan::SourceFormat::Pdf => BinaryFormat::Pdf,
            crate::knowledge::scan::SourceFormat::Docx => BinaryFormat::Docx,
            _ => return Err(error("this source does not use the binary extractor")),
        };
        let directory = self.stage()?;
        let mut command = Command::new(directory.path().join("worker"));
        command
            .current_dir(directory.path())
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command.as_std_mut().process_group(0);
        let mut owned = OwnedProcess {
            child: Some(command.spawn().map_err(io_error)?),
        };
        let child = owned
            .child
            .as_mut()
            .ok_or_else(|| error("worker process is unavailable"))?;
        let pid = child
            .id()
            .ok_or_else(|| error("worker has no process identity"))?;
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| error("worker input is unavailable"))?;
        let mut output = child
            .stdout
            .take()
            .ok_or_else(|| error("worker output is unavailable"))?;
        let diagnostics = child
            .stderr
            .take()
            .ok_or_else(|| error("worker diagnostics are unavailable"))?;
        let mut stderr = DiagnosticDrain {
            task: tokio::spawn(read_capped(diagnostics, 64 * 1024)),
        };
        let nonce = qboot_model::CallId::new().0;
        let policy_hash = policy.sha256().map_err(io_error)?;
        let work = async {
            match read_wire(&mut output, CONTROL_BYTES).await? {
                Frame::Hello {
                    protocol,
                    pid: reported,
                    build,
                } if protocol == PROTOCOL && reported == pid && build == BUILD => {}
                _ => return Err(error("worker startup identity/protocol mismatch")),
            }
            let baseline = measure_vm(pid, cancel.clone()).await?;
            let address_space = baseline
                .checked_add(policy.vm_headroom)
                .ok_or_else(|| error("worker address-space limit overflow"))?;
            write_wire(
                &mut input,
                &Frame::Configure {
                    protocol: PROTOCOL,
                    nonce: nonce.clone(),
                    address_space,
                    policy: policy.clone(),
                },
                CONTROL_BYTES,
            )
            .await?;
            match read_wire(&mut output, CONTROL_BYTES).await? {
                Frame::Ready {
                    protocol,
                    nonce: reported,
                    pid: reported_pid,
                    as_soft,
                    as_hard,
                    cpu_soft,
                    cpu_hard,
                    core_soft,
                    core_hard,
                    policy_sha256,
                } if protocol == PROTOCOL
                    && reported == nonce
                    && reported_pid == pid
                    && as_soft == address_space
                    && as_hard == address_space
                    && cpu_soft == policy.cpu_soft
                    && cpu_hard == policy.cpu_hard
                    && core_soft == 0
                    && core_hard == 0
                    && policy_sha256 == policy_hash => {}
                _ => {
                    return Err(error(
                        "worker did not acknowledge the exact installed limits",
                    ));
                }
            }
            // No document bytes or source path have been sent before this point.
            write_wire(
                &mut input,
                &Frame::Document {
                    protocol: PROTOCOL,
                    nonce: nonce.clone(),
                    format,
                    raw_sha256: receipt.body.original_sha256.clone(),
                    bytes: u32::try_from(raw.len()).map_err(io_error)?,
                },
                CONTROL_BYTES,
            )
            .await?;
            input.write_all(raw).await.map_err(io_error)?;
            input.shutdown().await.map_err(io_error)?;
            drop(input);
            let result = match read_wire(&mut output, RESULT_BYTES).await? {
                Frame::Result {
                    protocol,
                    nonce: reported,
                    result,
                } if protocol == PROTOCOL && reported == nonce => result,
                _ => return Err(error("worker result identity/protocol mismatch")),
            };
            let mut trailing = [0];
            if output.read(&mut trailing).await.map_err(io_error)? != 0 {
                return Err(error("worker returned trailing protocol data"));
            }
            (&mut stderr.task).await.map_err(io_error)??;
            let status = child.wait().await.map_err(io_error)?;
            if !status.success() {
                return Err(error(format!("extraction worker exited with {status}")));
            }
            let identity = policy
                .identity(format, self.sha256.clone())
                .map_err(io_error)?;
            result.require_policy(policy)?;
            result.bind(receipt, raw, identity)
        };
        let result = tokio::select! {_ = cancel.cancelled()=>Err(error("document extraction was cancelled")), result=tokio::time::timeout(Duration::from_millis(policy.wall_ms),work)=>match result{Ok(result)=>result,Err(_)=>Err(error("document extraction exceeded its deadline"))}};
        if result.is_err() {
            terminate(child).await;
        }
        stderr.task.abort();
        result
    }
}
// A dropped async call must retain cleanup ownership, including nested VM probes.
// The synchronous group signal reaches descendants before any pipes are dropped.
struct OwnedProcess {
    child: Option<Child>,
}
impl Drop for OwnedProcess {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take()
            && child.id().is_some()
        {
            kill_group(&child);
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    let _ = child.kill().await;
                });
            }
            // Without a runtime, Child's kill_on_drop remains the final fallback.
        }
    }
}
struct DiagnosticDrain {
    task: tokio::task::JoinHandle<Result<Vec<u8>, CoreError>>,
}
impl Drop for DiagnosticDrain {
    fn drop(&mut self) {
        self.task.abort();
    }
}
fn kill_group(child: &Child) {
    if let Some(pid) = child
        .id()
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
}
async fn terminate(child: &mut Child) {
    kill_group(child);
    let _ = child.kill().await;
}
async fn read_capped(
    mut reader: impl AsyncRead + Unpin,
    limit: usize,
) -> Result<Vec<u8>, CoreError> {
    let mut bytes = Vec::new();
    (&mut reader)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(io_error)?;
    if bytes.len() > limit {
        return Err(error("worker output exceeded its byte limit"));
    }
    Ok(bytes)
}
async fn read_wire(
    reader: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<Frame, CoreError> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix).await.map_err(io_error)?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > limit.min(RESULT_BYTES) {
        return Err(error("worker frame exceeds its byte limit"));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).await.map_err(io_error)?;
    serde_json::from_slice(&bytes).map_err(|_| error("worker returned invalid protocol JSON"))
}
async fn write_wire(
    writer: &mut (impl AsyncWrite + Unpin),
    frame: &Frame,
    limit: usize,
) -> Result<(), CoreError> {
    let bytes = encode_frame(frame, limit).map_err(io_error)?;
    writer
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .await
        .map_err(io_error)?;
    writer.write_all(&bytes).await.map_err(io_error)?;
    writer.flush().await.map_err(io_error)
}
#[cfg(target_os = "macos")]
async fn measure_vm(pid: u32, cancel: CancellationToken) -> Result<u64, CoreError> {
    let mut command = Command::new("/bin/ps");
    command
        .args(["-o", "vsz=", "-p", &pid.to_string()])
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command.as_std_mut().process_group(0);
    let mut owned = OwnedProcess {
        child: Some(command.spawn().map_err(io_error)?),
    };
    let child = owned
        .child
        .as_mut()
        .ok_or_else(|| error("measurement process is unavailable"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| error("VM measurement output missing"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| error("VM measurement diagnostics missing"))?;
    let work = async {
        let (out, _) = tokio::try_join!(read_capped(stdout, 256), read_capped(stderr, 4096))?;
        let status = child.wait().await.map_err(io_error)?;
        if !status.success() {
            return Err(error("VM measurement failed"));
        }
        let text = std::str::from_utf8(&out).map_err(|_| error("VM measurement is not UTF-8"))?;
        parse_ps_vsz(text)
            .ok_or_else(|| error("VM measurement is not one bounded positive integer"))
    };
    let result = tokio::select! {_ = cancel.cancelled()=>Err(error("VM measurement cancelled")),result=tokio::time::timeout(Duration::from_secs(1),work)=>match result{Ok(result)=>result,Err(_)=>Err(error("VM measurement exceeded its deadline"))}};
    if result.is_err() {
        terminate(child).await;
    }
    result
}
#[cfg(target_os = "linux")]
async fn measure_vm(pid: u32, _cancel: CancellationToken) -> Result<u64, CoreError> {
    let file = tokio::fs::File::open(format!("/proc/{pid}/stat"))
        .await
        .map_err(io_error)?;
    let bytes = read_capped(file, 4096).await?;
    let text = std::str::from_utf8(&bytes).map_err(io_error)?;
    let end = text
        .rfind(')')
        .ok_or_else(|| error("invalid process VM record"))?;
    text[end + 1..]
        .split_ascii_whitespace()
        .nth(20)
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| error("process VM size is missing"))
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
async fn measure_vm(_pid: u32, _cancel: CancellationToken) -> Result<u64, CoreError> {
    Err(error(
        "worker VM measurement is unsupported on this platform",
    ))
}
