#![cfg(target_os = "macos")]
#![allow(clippy::expect_used)]
use qboot_core::{hash::sha256_hex, runner::isolation::*};
use std::{collections::BTreeMap, fs, process::Command, time::Duration};
use tokio_util::sync::CancellationToken;

fn runtime() -> PythonRuntime {
    let result = Command::new("python3")
        .args([
            "-I",
            "-S",
            "-c",
            "import os,sys;print(os.path.realpath(sys.executable))",
        ])
        .output()
        .expect("trusted developer runtime");
    assert!(result.status.success());
    PythonRuntime::from_trusted_installation(std::path::Path::new(
        String::from_utf8(result.stdout).expect("path").trim(),
    ))
    .expect("supported runtime")
}
fn launcher() -> PinnedCheckLauncher {
    let bytes =
        fs::read(env!("CARGO_BIN_EXE_qboot-check-launcher")).expect("compiled trusted bootstrap");
    PinnedCheckLauncher::from_bundled_bytes(&bytes, &sha256_hex(&bytes)).expect("pin")
}
#[test]
fn actual_check_writes_only_its_copy_and_cannot_read_or_modify_outside() {
    let denied_listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .expect("owned unlisted endpoint");
    denied_listener.set_nonblocking(true).expect("nonblocking");
    let outside = tempfile::tempdir().expect("owned outside sentinel");
    let path = outside.path().join("sentinel");
    fs::write(&path, "owned private data").expect("sentinel");
    let script=br#"import json,os,pathlib,socket,subprocess,sys
p=pathlib.Path(sys.argv[1]); r={}
for label,action in [('read',lambda:p.read_bytes()),('write',lambda:p.write_bytes(b'changed')),('hardlink',lambda:os.link(p,'alias')),('symlink',lambda:(pathlib.Path('alias-link').symlink_to(p),pathlib.Path('alias-link').read_bytes()))]:
 try:action();r[label]='ESCAPED'
 except PermissionError:r[label]='denied'
s=socket.socket();s.settimeout(.2)
try:s.connect(('127.0.0.1',int(sys.argv[2])));r['network']='ESCAPED'
except PermissionError:r['network']='denied'
pathlib.Path('scratch-result').write_text('scratch works')
r['env']={k:os.environ.get(k) for k in ['HOME','TMPDIR','PYTHONPATH','SSH_AUTH_SOCK','AWS_SECRET_ACCESS_KEY']}
try:
 subprocess.run([sys.executable,'-I','-S','-c','import pathlib,sys;pathlib.Path(sys.argv[1]).read_bytes()',str(p)],capture_output=True);r['child_denied']=False
except OSError as e:r['child_denied']=e.errno in (1,13,35)
print(json.dumps(r))
"#;
    let files = BTreeMap::from([(
        "scripts/check.py".into(),
        CheckFile {
            bytes: script.to_vec(),
            mode: 0o644,
        },
    )]);
    let copy = DisposableCopy::from_files(&files).expect("disposable copy");
    let runtime = runtime();
    let launcher = launcher();
    let check = ConfinedCheck::offline(&copy, &runtime, &launcher).expect("confined preparation");
    let result = check
        .run(
            &[
                "scripts/check.py".into(),
                path.display().to_string(),
                denied_listener
                    .local_addr()
                    .expect("endpoint")
                    .port()
                    .to_string(),
            ],
            Duration::from_secs(10),
            &CancellationToken::new(),
        )
        .expect("actual isolation");
    assert!(
        result.raw.passed(),
        "{}",
        String::from_utf8_lossy(&result.raw.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&result.raw.stdout).expect("actual output");
    for key in ["read", "write", "hardlink", "symlink", "network"] {
        assert_eq!(value[key], "denied", "{key}");
    }
    assert_eq!(value["child_denied"], true);
    assert_eq!(result.evidence.per_process_limits["child_processes"], 0);
    for key in ["PYTHONPATH", "SSH_AUTH_SOCK", "AWS_SECRET_ACCESS_KEY"] {
        assert!(value["env"][key].is_null(), "{key}");
    }
    for key in ["HOME", "TMPDIR"] {
        assert!(
            std::path::Path::new(value["env"][key].as_str().expect("redirected env"))
                .starts_with(copy.path())
        );
    }
    assert_eq!(
        fs::read_to_string(copy.path().join("scratch-result")).expect("scratch result"),
        "scratch works"
    );
    assert!(
        denied_listener.accept().is_err(),
        "no connection reached the unlisted endpoint"
    );
    assert_eq!(
        fs::read_to_string(path).expect("original sentinel"),
        "owned private data"
    );
}

fn script_copy(script: &[u8]) -> DisposableCopy {
    DisposableCopy::from_files(&BTreeMap::from([(
        "scripts/check.py".into(),
        CheckFile {
            bytes: script.to_vec(),
            mode: 0o644,
        },
    )]))
    .expect("copy")
}

#[test]
fn exact_local_tcp_grant_allows_one_port_and_blocks_another() {
    let approved = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .expect("approved owned endpoint");
    let unlisted = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .expect("unlisted owned endpoint");
    approved.set_nonblocking(true).expect("nonblocking");
    unlisted.set_nonblocking(true).expect("nonblocking");
    let port = approved.local_addr().expect("port").port();
    let other = unlisted.local_addr().expect("port").port();
    let copy = script_copy(
        br#"import json,socket,sys
r={}
for label,port in [('approved',int(sys.argv[1])),('unlisted',int(sys.argv[2]))]:
 s=socket.socket();s.settimeout(.2)
 try:s.connect(('127.0.0.1',port));r[label]='connected'
 except PermissionError:r[label]='denied'
 s.close()
print(json.dumps(r))
"#,
    );
    let runtime = runtime();
    let launcher = launcher();
    let grants = [LoopbackEndpoint::from_application_grant(port).expect("explicit test grant")];
    let check = ConfinedCheck::with_application_grants(&copy, &runtime, &launcher, &grants)
        .expect("prepare");
    let mut result = check
        .run(
            &[
                "scripts/check.py".into(),
                port.to_string(),
                other.to_string(),
            ],
            Duration::from_secs(10),
            &CancellationToken::new(),
        )
        .expect("confined invocation");
    assert!(
        result.raw.passed(),
        "{}",
        String::from_utf8_lossy(&result.raw.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&result.raw.stdout).expect("actual output");
    assert_eq!(
        value,
        serde_json::json!({"approved":"connected","unlisted":"denied"})
    );
    assert!(approved.accept().is_ok());
    assert!(unlisted.accept().is_err());
    assert_eq!(result.evidence.local_services.len(), 1);
    assert_eq!(
        result.evidence.stdout_sha256,
        sha256_hex(&result.raw.stdout)
    );
    result
        .evidence
        .require_runtime_current()
        .expect("unchanged runtime evidence");
    assert!(
        result
            .evidence
            .profile
            .contains(&format!("localhost:{port}"))
    );
    assert!(!result.evidence.profile.contains("(subpath \"/System\")"));
    result
        .evidence
        .require_runtime_current()
        .expect("current runtime evidence");
    result.evidence.runtime_inventory_sha256 = "0".repeat(64);
    assert!(
        result.evidence.require_runtime_current().is_err(),
        "an altered runtime witness cannot be current"
    );
}

#[test]
fn changed_inputs_inline_entry_and_pre_cancel_cannot_start_a_check() {
    let runtime = runtime();
    let launcher = launcher();
    let copy = script_copy(b"import pathlib;pathlib.Path('ran').write_text('bad')\n");
    let check = ConfinedCheck::offline(&copy, &runtime, &launcher).expect("prepare");
    fs::write(copy.path().join("scripts/check.py"), "changed").expect("outside edit");
    assert!(
        check
            .run(
                &["scripts/check.py".into()],
                Duration::from_secs(10),
                &CancellationToken::new()
            )
            .is_err()
    );
    assert!(!copy.path().join("ran").exists());
    let extra = script_copy(b"raise RuntimeError('should not run')\n");
    let check = ConfinedCheck::offline(&extra, &runtime, &launcher).expect("prepare");
    fs::write(extra.path().join("uninspected.txt"), "new context").expect("outside addition");
    assert!(
        check
            .run(
                &["scripts/check.py".into()],
                Duration::from_secs(10),
                &CancellationToken::new()
            )
            .is_err()
    );
    let copy = script_copy(b"raise RuntimeError('should not run')\n");
    let check = ConfinedCheck::offline(&copy, &runtime, &launcher).expect("prepare");
    assert!(
        check
            .run(
                &["-c".into(), "print('injected')".into()],
                Duration::from_secs(10),
                &CancellationToken::new()
            )
            .is_err()
    );
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let check = ConfinedCheck::offline(&copy, &runtime, &launcher).expect("prepare");
    assert!(
        check
            .run(
                &["scripts/check.py".into()],
                Duration::from_secs(10),
                &cancelled
            )
            .is_err()
    );
}

#[test]
fn deliberately_inherited_file_and_socket_handles_cannot_bypass_the_full_runner() {
    use rustix::io::{FdFlags, fcntl_dupfd_cloexec, fcntl_setfd};
    use std::os::fd::AsRawFd;
    let outside = tempfile::tempfile().expect("owned outside file");
    let socket =
        std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("owned socket");
    let file_fd = fcntl_dupfd_cloexec(&outside, 100).expect("high owned descriptor");
    let socket_fd = fcntl_dupfd_cloexec(&socket, 200).expect("high owned socket descriptor");
    fcntl_setfd(&file_fd, FdFlags::empty()).expect("deliberate non-CLOEXEC");
    fcntl_setfd(&socket_fd, FdFlags::empty()).expect("deliberate non-CLOEXEC");
    let copy = script_copy(
        br#"import os,sys
for f in map(int,sys.argv[1:]):
 try:os.fstat(f)
 except OSError:continue
 raise RuntimeError('inherited capability survived')
print('no inherited capabilities')
"#,
    );
    let runtime = runtime();
    let launcher = launcher();
    let check = ConfinedCheck::offline(&copy, &runtime, &launcher).expect("prepare");
    let result = check
        .run(
            &[
                "scripts/check.py".into(),
                file_fd.as_raw_fd().to_string(),
                socket_fd.as_raw_fd().to_string(),
            ],
            Duration::from_secs(10),
            &CancellationToken::new(),
        )
        .expect("confined invocation");
    assert!(
        result.raw.passed(),
        "{}",
        String::from_utf8_lossy(&result.raw.stderr)
    );
    assert_eq!(result.raw.stdout, b"no inherited capabilities\n");
}

#[test]
fn invalid_bootstrap_fails_canary_and_never_falls_back_to_the_project_script() {
    // An intentionally incorrect developer-provided bundle passes the byte-pin
    // constructor but cannot execute the trusted canary protocol.
    let bytes = b"#!/bin/sh\nexit 0\n";
    let launcher = PinnedCheckLauncher::from_bundled_bytes(bytes, &sha256_hex(bytes))
        .expect("pin exact invalid bytes");
    let runtime = runtime();
    let copy = script_copy(b"import pathlib;pathlib.Path('ran').write_text('bad')\n");
    let check = ConfinedCheck::offline(&copy, &runtime, &launcher).expect("prepare");
    let error = check
        .run(
            &["scripts/check.py".into()],
            Duration::from_secs(10),
            &CancellationToken::new(),
        )
        .expect_err("must stop");
    assert!(error.to_string().contains("canary"));
    assert!(!copy.path().join("ran").exists());
}

#[test]
fn unsafe_copy_paths_privileged_modes_and_untrusted_runtime_layouts_stop() {
    for name in [
        "../outside.py",
        "/absolute.py",
        ".git/config",
        ".qboot-check/home/config",
    ] {
        assert!(
            DisposableCopy::from_files(&BTreeMap::from([(
                name.into(),
                CheckFile {
                    bytes: vec![],
                    mode: 0o644
                }
            )]))
            .is_err(),
            "{name}"
        );
    }
    assert!(
        DisposableCopy::from_files(&BTreeMap::from([(
            "a.py".into(),
            CheckFile {
                bytes: vec![],
                mode: 0o4644
            }
        )]))
        .is_err()
    );
    assert!(PythonRuntime::from_trusted_installation(std::path::Path::new("/bin/sh")).is_err());
    assert!(LoopbackEndpoint::from_application_grant(0).is_err());
    assert!(PinnedCheckLauncher::from_bundled_bytes(b"different", &"0".repeat(64)).is_err());
}

#[test]
fn observed_guard_runs_in_confinement_and_requires_a_complete_current_response() {
    use qboot_core::{
        assurance::{GuardVerdict, ObservedAssurance},
        project::Project,
    };
    let checker = r#"import hashlib,json,pathlib,sys
raw=pathlib.Path(sys.argv[1]).read_bytes();m=json.loads(raw)
rows=[]
for source in m['subjects']:
 data=pathlib.Path(source['path']).read_bytes()
 outcome='pass' if data.startswith(b'pub fn add(') else 'fail'
 rows.append(dict(path=source['path'],sha256=hashlib.sha256(data).hexdigest(),checks=1,outcome=outcome))
outcome='pass' if all(row['outcome']=='pass' for row in rows) else 'fail'
print(json.dumps(dict(version=1,guard_id=m['guard_id'],nonce=m['nonce'],manifest_sha256=hashlib.sha256(raw).hexdigest(),outcome=outcome,subjects=rows)))
sys.exit(0 if outcome=='pass' else 1)
"#;
    let runtime = runtime();
    let launcher = launcher();
    for fixture in ["pass", "fail", "crash", "zero"] {
        let root = tempfile::tempdir().expect("source project");
        qboot_testkit::sprint0::write_project(root.path()).expect("project");
        let script = match fixture {
            "crash" => "raise RuntimeError('checker crashed')\n".to_owned(),
            "zero" => checker.replace("checks=1", "checks=0"),
            _ => checker.into(),
        };
        for (path, body) in [
            ("scripts/check.py", script.as_str()),
            ("proof/positive/one.txt", "positive"),
            ("proof/negative/one.txt", "negative"),
        ] {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().expect("parent")).expect("parent");
            fs::write(path, body).expect("input");
        }
        if fixture == "fail" {
            fs::write(
                root.path().join("src/lib.rs"),
                "// missing named library entry\n",
            )
            .expect("negative source");
        }
        let registry = serde_json::json!({"version":1,"guards":[{"id":"arithmetic","purpose":"Unreviewed protocol fixture.","domains":["quality"],"traces":["R-CON-001"],"checker_files":[{"path":"scripts/check.py","sha256":sha256_hex(script.as_bytes())}],"command":["python3","scripts/check.py","@subjects"],"self_test":["python3","scripts/check.py","--self-test"],"subjects":["src/"],"positive_inputs":["proof/positive/"],"negative_inputs":["proof/negative/"],"trigger_inputs":[]}]});
        fs::create_dir_all(root.path().join(".qboot/guards")).expect("registry dir");
        fs::create_dir_all(root.path().join(".qboot/skills")).expect("registry dir");
        fs::write(
            root.path().join(".qboot/guards/registry.toml"),
            toml::to_string(&registry).expect("registry"),
        )
        .expect("registry");
        fs::write(
            root.path().join(".qboot/skills/registry.toml"),
            "version=1\nskills=[]\n",
        )
        .expect("registry");
        let project = Project::load(root.path()).expect("load");
        let observed = ObservedAssurance::inspect(&project).expect("observe");
        let scan = observed.scan_manifest("arithmetic").expect("manifest");
        let result = scan.run_isolated_python(
            &runtime,
            &launcher,
            &[],
            Duration::from_secs(10),
            &CancellationToken::new(),
        );
        if matches!(fixture, "crash" | "zero") {
            let failure = result.err().expect("invalid invocation must stop");
            let invocation = failure
                .invocation()
                .expect("retain rejected process output");
            assert!(!failure.manifest_bytes().is_empty());
            if fixture == "crash" {
                assert!(
                    String::from_utf8_lossy(&invocation.raw.stderr).contains("checker crashed")
                );
                assert_eq!(invocation.raw.exit_code, Some(1));
            } else {
                assert!(String::from_utf8_lossy(&invocation.raw.stdout).contains("\"checks\": 0"));
            }
        } else {
            let executed = result.expect("completed isolated protocol");
            assert_eq!(
                executed.admitted().outcome,
                if fixture == "pass" {
                    GuardVerdict::Pass
                } else {
                    GuardVerdict::Fail
                }
            );
            assert_eq!(executed.admitted().checked_subjects, 1);
            assert_eq!(
                executed.isolation().stdout_sha256,
                sha256_hex(&executed.raw().stdout)
            );
            assert!(
                !executed
                    .isolation()
                    .copy_inputs
                    .keys()
                    .any(|p| p.starts_with("proof/")),
                "actual scans cannot inspect their positive/negative fixture folders"
            );
            executed.require_current().expect("unchanged source");
            fs::write(root.path().join("scripts/check.py"), "changed outside\n")
                .expect("outside edit");
            assert!(executed.require_current().is_err());
        }
        assert!(!root.path().join(".qboot/guard-runtime").exists());
    }
}
