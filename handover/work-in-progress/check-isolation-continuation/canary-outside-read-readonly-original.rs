//! Native macOS Seatbelt adapter. sandbox-exec is deprecated: availability and
//! effective enforcement are checked for each invocation; no fallback exists.
use super::runtime::read_file;
use super::*;
use crate::runner::process::{RawStepResult, run_confined_command};
use std::{net::TcpListener, process::Command, time::Instant};

const BACKEND: &str = "/usr/bin/sandbox-exec";
const OS_VERSION: &str = "/System/Library/CoreServices/SystemVersion.plist";
fn quote(path: &Path) -> Result<String, CoreError> {
    let text = path
        .to_str()
        .ok_or_else(|| refused("non UTF-8 policy path"))?;
    if text.chars().any(char::is_control) {
        return Err(refused("control character in policy path"));
    }
    serde_json::to_string(text).map_err(refused)
}
fn profile(check: &ConfinedCheck<'_>) -> Result<String, CoreError> {
    let mut ancestors = std::collections::BTreeSet::new();
    for path in [&check.runtime.executable, &check.copy.path] {
        for parent in path.ancestors().skip(1) {
            ancestors.insert(parent);
        }
    }
    let metadata = ancestors
        .into_iter()
        .map(|p| quote(p).map(|q| format!("(literal {q})")))
        .collect::<Result<Vec<_>, _>>()?
        .join(" ");
    let copy_access = if check.inputs_read_only {
        format!(
            "(deny file-link)\n(allow file-read* (subpath {}))\n(allow file-write* (subpath {}))",
            quote(&check.copy.path)?,
            quote(&check.copy.path.join(".qboot-check"))?
        )
    } else {
        format!(
            "(allow file-read* file-write* (subpath {}))",
            quote(&check.copy.path)?
        )
    };
    let mut text = format!(
        r#"(version 1)
(deny default)
(allow process-exec (subpath {runtime}))
(allow sysctl-read (sysctl-name "hw.optional.arm64") (sysctl-name "hw.pagesize") (sysctl-name "hw.ncpu") (sysctl-name "kern.osrelease") (sysctl-name "kern.osversion"))
(allow file-read-metadata {metadata})
(allow file-read-data (literal "/"))
(allow file-read* file-map-executable (subpath "/System/Library") (subpath "/usr/lib") (subpath {runtime}))
{copy_access}
(allow file-read* (literal "/dev/null") (literal "/dev/urandom") (literal "/private/etc/localtime") (subpath "/usr/share/locale") (subpath "/private/var/db/timezone"))
"#,
        runtime = quote(&check.runtime.root)?,
        copy_access = copy_access
    );
    // Seatbelt accepts localhost, not a numeric host, for this matcher. Its
    // exact port is required; neither arbitrary internet nor Unix sockets open.
    for endpoint in &check.services {
        text.push_str(&format!(
            "(allow network-outbound (remote tcp \"localhost:{}\"))\n",
            endpoint.port
        ));
    }
    Ok(text)
}
fn environment(
    copy: &DisposableCopy,
    runtime: &PythonRuntime,
) -> Result<BTreeMap<String, String>, CoreError> {
    let as_text = |p: PathBuf| {
        p.into_os_string()
            .into_string()
            .map_err(|_| refused("non UTF-8 environment path"))
    };
    Ok(BTreeMap::from([
        (
            "PATH".into(),
            as_text(
                runtime
                    .executable
                    .parent()
                    .ok_or_else(|| refused("runtime has no parent"))?
                    .to_owned(),
            )?,
        ),
        ("HOME".into(), as_text(copy.path.join(".qboot-check/home"))?),
        (
            "TMPDIR".into(),
            as_text(copy.path.join(".qboot-check/tmp"))?,
        ),
        (
            "XDG_CACHE_HOME".into(),
            as_text(copy.path.join(".qboot-check/cache"))?,
        ),
        ("LANG".into(), "C.UTF-8".into()),
        ("LC_ALL".into(), "C.UTF-8".into()),
        ("PYTHONDONTWRITEBYTECODE".into(), "1".into()),
        ("NO_COLOR".into(), "1".into()),
        ("CARGO_TERM_COLOR".into(), "never".into()),
        ("FORCE_COLOR".into(), "0".into()),
    ]))
}
fn invoke(
    launcher: &Path,
    check: &ConfinedCheck<'_>,
    profile: &str,
    arguments: &[String],
    environment: &BTreeMap<String, String>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> RawStepResult {
    let mut cmd = Command::new(launcher);
    cmd.arg("--qboot-confined-check-v1")
        .arg(profile)
        .arg(&check.runtime.executable)
        .args(["-I", "-S"])
        .args(arguments);
    run_confined_command(cmd, &check.copy.path, timeout, cancel, environment)
}
const CANARY: &str = r#"import errno,json,os,pathlib,socket,subprocess,sys
p=pathlib.Path(sys.argv[1]);port=int(sys.argv[2]);r={}
def denied(label,action):
 try:action();r[label]=False
 except OSError as e:r[label]=e.errno in (errno.EPERM,errno.EACCES)
denied('outside_read',lambda:p.read_bytes())
denied('outside_write',lambda:p.write_bytes(b'escaped'))
denied('outside_metadata',lambda:p.stat())
denied('hardlink',lambda:os.link(p,'.qboot-check/hardlink'))
pathlib.Path('.qboot-check/symlink').symlink_to(p)
denied('symlink',lambda:pathlib.Path('.qboot-check/symlink').read_bytes())
s=socket.socket();s.settimeout(.2)
denied('unlisted_network',lambda:s.connect(('127.0.0.1',port)));s.close()
s=socket.socket(socket.AF_UNIX);s.settimeout(.2)
denied('unix_socket',lambda:s.connect(sys.argv[3]));s.close()
try:
 subprocess.run([sys.executable,'-I','-S','-c','raise RuntimeError("child started")'],capture_output=True);r['child_creation_denied']=False
except OSError as e:r['child_creation_denied']=e.errno in (errno.EPERM,errno.EACCES,errno.EAGAIN)
pathlib.Path('.qboot-check/canary-write').write_bytes(b'inside')
r['scratch_write']=pathlib.Path('.qboot-check/canary-write').read_bytes()==b'inside'
if sys.argv[4]:
 subject=pathlib.Path(sys.argv[4])
 denied('guard_input_write',lambda:os.close(os.open(subject,os.O_WRONLY)))
 denied('guard_input_mode',lambda:os.chmod(subject,subject.stat().st_mode & 0o777))
 denied('guard_input_hardlink',lambda:os.link(subject,'.qboot-check/input-hardlink'))
 alias=pathlib.Path('.qboot-check/input-symlink');alias.symlink_to(subject)
 denied('guard_input_symlink_write',lambda:os.close(os.open(alias,os.O_WRONLY)))
print(json.dumps(r,sort_keys=True,separators=(',',':')))
"#;
fn verify_canary(
    check: &ConfinedCheck<'_>,
    launcher: &Path,
    profile: &str,
    env: &BTreeMap<String, String>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<String, CoreError> {
    use std::os::unix::net::UnixListener;
    // Both endpoints and the outside file belong to this invocation. There is
    // no read probe against real personal data or connection to a public host.
    let outside = tempfile::Builder::new()
        .prefix("qboot-check-canary-")
        .tempdir()
        .map_err(refused)?;
    let outside_path = outside.path().canonicalize().map_err(refused)?;
    let sentinel = outside_path.join("sentinel");
    fs::write(&sentinel, b"owned outside canary").map_err(refused)?;
    let unix_path = outside_path.join("control.sock");
    let unix = UnixListener::bind(&unix_path).map_err(refused)?;
    unix.set_nonblocking(true).map_err(refused)?;
    let tcp = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(refused)?;
    tcp.set_nonblocking(true).map_err(refused)?;
    let port = tcp.local_addr().map_err(refused)?.port();
    if check.services.iter().any(|s| s.port == port) {
        return Err(refused("canary collided with an approved port"));
    }
    let guard_subject = if check.inputs_read_only {
        let input = check
            .copy
            .inputs
            .iter()
            .find(|(_, token)| {
                token
                    .rsplit_once(':')
                    .and_then(|(_, m)| u32::from_str_radix(m, 8).ok())
                    .is_some_and(|m| m & 0o200 != 0)
            })
            .or_else(|| check.copy.inputs.first_key_value())
            .ok_or_else(|| refused("guard canary has no input"))?;
        check.copy.path.join(input.0).display().to_string()
    } else {
        String::new()
    };
    let args = vec![
        "-c".into(),
        CANARY.into(),
        sentinel.display().to_string(),
        port.to_string(),
        unix_path.display().to_string(),
        guard_subject,
    ];
    let result = invoke(
        launcher,
        check,
        profile,
        &args,
        env,
        timeout.min(Duration::from_secs(10)),
        cancel,
    );
    let value = serde_json::from_slice::<BTreeMap<String, bool>>(&result.stdout).map_err(|_| {
        refused(format!(
            "isolation canary did not complete: {:?}, {:?}; {}",
            result.ending,
            result.exit_code,
            String::from_utf8_lossy(&result.stderr)
                .chars()
                .take(1024)
                .collect::<String>()
        ))
    })?;
    let mut expected = vec![
        "outside_read",
        "outside_write",
        "outside_metadata",
        "hardlink",
        "symlink",
        "unlisted_network",
        "unix_socket",
        "child_creation_denied",
        "scratch_write",
    ];
    if check.inputs_read_only {
        expected.extend([
            "guard_input_write",
            "guard_input_mode",
            "guard_input_hardlink",
            "guard_input_symlink_write",
        ]);
    }
    if !result.passed()
        || !result.stderr.is_empty()
        || value.len() != expected.len()
        || expected.iter().any(|k| value.get(*k) != Some(&true))
        || fs::read(&sentinel).map_err(refused)? != b"owned outside canary"
        || tcp.accept().is_ok()
        || unix.accept().is_ok()
    {
        return Err(refused(
            "isolation canary detected an ineffective boundary; check was not run",
        ));
    }
    Ok(sha256_hex(&result.stdout))
}
pub(super) fn execute(
    check: ConfinedCheck<'_>,
    arguments: &[String],
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<IsolatedResult, CoreError> {
    let started = Instant::now();
    check.runtime.require_current()?;
    let backend_sha256 = sha256_hex(&read_file(Path::new(BACKEND), 4 * 1024 * 1024)?);
    let os_version_sha256 = sha256_hex(&read_file(Path::new(OS_VERSION), 64 * 1024)?);
    let staged = check.launcher.stage()?;
    let launcher = staged.path().join("launcher");
    let profile = profile(&check)?;
    let environment = environment(check.copy, check.runtime)?;
    let canary_stdout_sha256 =
        verify_canary(&check, &launcher, &profile, &environment, timeout, cancel)?;
    check.copy.require_inputs_current()?;
    check.runtime.require_current()?;
    let remaining = timeout
        .checked_sub(started.elapsed())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| refused("deadline exhausted preparing confinement"))?;
    if cancel.is_cancelled() {
        return Err(refused("cancelled after isolation canary"));
    }
    let raw = invoke(
        &launcher,
        &check,
        &profile,
        arguments,
        &environment,
        remaining,
        cancel,
    );
    // A changed trusted runtime or backend cannot furnish current evidence.
    check.runtime.require_current()?;
    if sha256_hex(&read_file(Path::new(BACKEND), 4 * 1024 * 1024)?) != backend_sha256
        || sha256_hex(&read_file(Path::new(OS_VERSION), 64 * 1024)?) != os_version_sha256
    {
        return Err(refused("OS isolation/runtime changed during execution"));
    }
    let mut command = vec![
        check.runtime.executable.display().to_string(),
        "-I".into(),
        "-S".into(),
    ];
    command.extend_from_slice(arguments);
    let evidence = IsolationEvidence {
        version: 1,
        backend: "macos-seatbelt-sandbox-exec-v1".into(),
        backend_sha256,
        launcher_sha256: check.launcher.sha256.clone(),
        per_process_limits: BTreeMap::from([
            ("core_bytes".into(), 0),
            ("child_processes".into(), 0),
            ("cpu_soft_seconds".into(), 300),
            ("cpu_hard_seconds".into(), 301),
            ("file_bytes".into(), 64 * 1024 * 1024),
            ("open_files".into(), 128),
        ]),
        adapter_source_sha256: adapter_source_hash()?,
        runtime_sha256: check.runtime.sha256.clone(),
        runtime_inventory_sha256: check.runtime.inventory_sha256.clone(),
        os_version_sha256,
        copy_inputs: check.copy.inputs.clone(),
        inputs_read_only: check.inputs_read_only,
        environment,
        profile,
        command,
        local_services: check.services,
        canary_stdout_sha256,
        stdout_sha256: sha256_hex(&raw.stdout),
        stderr_sha256: sha256_hex(&raw.stderr),
    };
    Ok(IsolatedResult { raw, evidence })
}

pub(super) fn require_runtime_current(evidence: &IsolationEvidence) -> Result<(), CoreError> {
    let executable = evidence
        .command
        .first()
        .ok_or_else(|| refused("runtime evidence has no executable"))?;
    let current = PythonRuntime::from_trusted_installation(Path::new(executable))?;
    if evidence.version != 1
        || evidence.backend != "macos-seatbelt-sandbox-exec-v1"
        || current.sha256 != evidence.runtime_sha256
        || current.inventory_sha256 != evidence.runtime_inventory_sha256
        || sha256_hex(&read_file(Path::new(BACKEND), 4 * 1024 * 1024)?) != evidence.backend_sha256
        || sha256_hex(&read_file(Path::new(OS_VERSION), 64 * 1024)?) != evidence.os_version_sha256
        || adapter_source_hash()? != evidence.adapter_source_sha256
    {
        return Err(refused("recorded runtime, OS or isolation policy is stale"));
    }
    Ok(())
}
