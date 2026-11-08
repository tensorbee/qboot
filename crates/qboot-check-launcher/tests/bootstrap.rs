#![cfg(unix)]
#![allow(clippy::expect_used)]
#[cfg(target_os = "macos")]
use std::fs;
use std::process::Command;

#[test]
fn invalid_launch_never_runs_a_project_command() {
    let d = tempfile::tempdir().expect("scratch");
    let result = Command::new(env!("CARGO_BIN_EXE_qboot-check-launcher"))
        .args(["--wrong-protocol", "/bin/sh", "-c", "touch ran"])
        .current_dir(d.path())
        .output()
        .expect("launcher");
    assert_eq!(result.status.code(), Some(125));
    assert!(!d.path().join("ran").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn inherited_non_cloexec_file_and_socket_do_not_reach_the_command() {
    // A separate Python producer deliberately supplies non-CLOEXEC descriptors;
    // no unsafe test fixture or process-wide environment mutation is needed.
    let d = tempfile::tempdir().expect("scratch");
    let sentinel = d.path().join("sentinel");
    fs::write(&sentinel, "owned private data").expect("sentinel");
    let producer = r#"
import os, socket, subprocess, sys
fd=os.open(sys.argv[2],os.O_RDONLY)
a,b=socket.socketpair()
os.set_inheritable(fd,True);os.set_inheritable(a.fileno(),True)
code='import os,sys; fds=list(map(int,sys.argv[1:])); ok=True\nfor f in fds:\n try:os.fstat(f);ok=False\n except OSError:pass\nsys.exit(0 if ok else 9)'
r=subprocess.run([sys.argv[1],'--qboot-confined-check-v1','(version 1) (allow default)',sys.executable,'-I','-S','-c',code,str(fd),str(a.fileno())],pass_fds=[fd,a.fileno()],capture_output=True)
sys.stdout.buffer.write(r.stdout);sys.stderr.buffer.write(r.stderr);sys.exit(r.returncode)
"#;
    let result = Command::new("python3")
        .args(["-I", "-S", "-c", producer])
        .arg(env!("CARGO_BIN_EXE_qboot-check-launcher"))
        .arg(sentinel)
        .output()
        .expect("owned descriptor producer");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
