//! Run the production installer in disposable processes; never limit the test host.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::knowledge::extractor::Policy;
use std::{
    hint::black_box, io::Write, os::unix::process::ExitStatusExt, process::Stdio, time::Duration,
};
use tokio::process::Command;
#[test]
fn resource_probe_child() {
    let Ok(mode) = std::env::var("QBOOT_LIMIT_PROBE") else {
        return;
    };
    let baseline = baseline();
    let policy = Policy {
        cpu_soft: 1,
        cpu_hard: 2,
        ..Policy::default()
    };
    qboot_extract_worker::limits::install(baseline + 32 * 1024 * 1024, &policy).unwrap();
    println!("installed");
    std::io::stdout().flush().unwrap();
    if mode == "memory" {
        let mut allocation = Vec::<u8>::new();
        assert!(
            allocation.try_reserve_exact(128 * 1024 * 1024).is_err(),
            "allocation exceeded the installed headroom"
        );
        println!("allocation_refused");
    } else {
        let start = std::time::Instant::now();
        let mut accumulator = 0u64;
        while start.elapsed() < Duration::from_secs(5) {
            for _ in 0..100_000 {
                accumulator = black_box(accumulator.wrapping_add(1));
            }
        }
        panic!("CPU limit was not enforced: {accumulator}");
    }
}
#[cfg(target_os = "macos")]
fn baseline() -> u64 {
    let output = std::process::Command::new("/bin/ps")
        .args(["-o", "vsz=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    assert!(output.status.success());
    qboot_core::knowledge::extractor::parse_ps_vsz(std::str::from_utf8(&output.stdout).unwrap())
        .unwrap()
}
#[cfg(target_os = "linux")]
fn baseline() -> u64 {
    let text = std::fs::read_to_string("/proc/self/stat").unwrap();
    text[text.rfind(')').unwrap() + 1..]
        .split_ascii_whitespace()
        .nth(20)
        .unwrap()
        .parse()
        .unwrap()
}
#[tokio::test]
async fn installed_limits_really_refuse_allocation_and_terminate_cpu_work() {
    for mode in ["memory", "cpu"] {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "resource_probe_child", "--nocapture"])
            .env("QBOOT_LIMIT_PROBE", mode)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(10), command.output())
            .await
            .unwrap()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("installed"), "installer failed: {output:?}");
        if mode == "memory" {
            assert!(output.status.success(), "{output:?}");
            assert!(stdout.contains("allocation_refused"));
        } else {
            assert_eq!(
                output.status.signal(),
                Some(rustix::process::Signal::XCPU.as_raw()),
                "{output:?}"
            );
        }
    }
}
