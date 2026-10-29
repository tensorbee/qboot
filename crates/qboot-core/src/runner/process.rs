//! Running one check command (spec/15 §6.1): a cleaned environment, its own
//! process group (so a timeout or cancel kills its children too), per-stream
//! output caps and line-by-line streaming.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

/// Output kept per stream (spec/15 §6.1).
pub const OUTPUT_CAP: usize = 2 * 1024 * 1024;

/// Variables passed through to commands; everything else (tokens, secrets) is
/// dropped (spec/15 §6.1).
const KEEP_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TMPDIR",
    "USER",
    "SHELL",
    "TERM",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "NVM_DIR",
    "PNPM_HOME",
    "VOLTA_HOME",
    "VIRTUAL_ENV",
    "PYENV_ROOT",
    "JAVA_HOME",
    "GOPATH",
    "GOROOT",
];

/// Set for every command: plain output, since the digest and the app read
/// text, not terminal colours.
const SET_ENV: &[(&str, &str)] = &[
    ("NO_COLOR", "1"),
    ("CARGO_TERM_COLOR", "never"),
    ("FORCE_COLOR", "0"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Ending {
    /// Exited on its own; see `exit_code`.
    Exited,
    TimedOut,
    Cancelled,
    /// Could not be started (missing shell, bad working directory).
    FailedToStart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResult {
    pub ending: Ending,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    /// Output beyond the cap was dropped.
    pub truncated: bool,
    pub elapsed: Duration,
}

impl StepResult {
    pub fn passed(&self) -> bool {
        self.ending == Ending::Exited && self.exit_code == Some(0)
    }
}

/// Run `command` with `sh -c` in `cwd`. `on_line` sees every output line as it
/// arrives. Blocks until the command ends, times out or is cancelled; call it
/// from a blocking thread.
pub fn run(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    cancel: &CancellationToken,
    on_line: &mut dyn FnMut(Stream, &str),
) -> StepResult {
    let started = Instant::now();
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(command)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    for key in KEEP_ENV {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    for (key, value) in SET_ENV {
        cmd.env(key, value);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A new process group: killing it kills the command's children too.
        cmd.process_group(0);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return StepResult {
                ending: Ending::FailedToStart,
                exit_code: None,
                stdout: String::new(),
                stderr: format!("could not start `{command}` in {}: {e}", cwd.display()),
                truncated: false,
                elapsed: started.elapsed(),
            };
        }
    };

    let (tx, rx) = mpsc::channel::<(Stream, String)>();
    let readers: Vec<_> = [
        (
            Stream::Stdout,
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        ),
        (
            Stream::Stderr,
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        ),
    ]
    .into_iter()
    .filter_map(|(stream, pipe)| {
        let pipe = pipe?;
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("qboot-runner-io".into())
            .spawn(move || {
                let mut reader = BufReader::new(pipe);
                let mut buf = Vec::new();
                loop {
                    buf.clear();
                    match reader.read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = strip_ansi(
                                String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']),
                            );
                            if tx.send((stream, line)).is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .ok()
    })
    .collect();
    drop(tx);

    let mut out = Capped::default();
    let mut err = Capped::default();
    let deadline = started + timeout;
    let mut ending = None;
    let mut ended_at: Option<Instant> = None;
    let mut exit_code = None;
    loop {
        // Drain output, waking at least every 50 ms to check the child.
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok((stream, line)) => {
                on_line(stream, &line);
                match stream {
                    Stream::Stdout => out.push(&line),
                    Stream::Stderr => err.push(&line),
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => {}
        }
        if ending.is_none() {
            if cancel.is_cancelled() {
                kill_group(&mut child);
                ending = Some(Ending::Cancelled);
            } else if Instant::now() >= deadline {
                kill_group(&mut child);
                ending = Some(Ending::TimedOut);
            } else if let Ok(Some(status)) = child.try_wait() {
                exit_code = status.code();
                ending = Some(Ending::Exited);
            }
        }
        // Done once the child has ended and both pipes are closed. A grandchild
        // that left the process group could hold a pipe open: give up on it
        // 2 s after the end.
        if let Some(at) = ended_at {
            if readers.iter().all(|r| r.is_finished()) || at.elapsed() > Duration::from_secs(2) {
                break;
            }
        } else if ending.is_some() {
            ended_at = Some(Instant::now());
        }
    }
    // Lines that arrived between the last drain and the end.
    while let Ok((stream, line)) = rx.try_recv() {
        on_line(stream, &line);
        match stream {
            Stream::Stdout => out.push(&line),
            Stream::Stderr => err.push(&line),
        }
    }
    let _ = child.wait();
    StepResult {
        ending: ending.unwrap_or(Ending::Exited),
        exit_code,
        truncated: out.truncated || err.truncated,
        stdout: out.text,
        stderr: err.text,
        elapsed: started.elapsed(),
    }
}

/// Remove ANSI escape sequences (colours, cursor moves) some tools print anyway.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            // CSI: ESC [ params… final byte in @–~.
            Some('[') => {
                chars.next();
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: ESC ] … BEL or ESC \.
            Some(']') => {
                chars.next();
                while let Some(c) = chars.next() {
                    if c == '\u{7}' || (c == '\u{1b}' && chars.peek() == Some(&'\\')) {
                        if c == '\u{1b}' {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            _ => {
                chars.next();
            }
        }
    }
    out
}

/// Kill the whole process group (unix), else just the child. Uses `kill(1)`:
/// the workspace forbids `unsafe`, which `killpg` would need.
fn kill_group(child: &mut Child) {
    #[cfg(unix)]
    {
        let pgid = format!("-{}", child.id());
        let _ = Command::new("kill")
            .args(["-KILL", "--", &pgid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

#[derive(Default)]
struct Capped {
    text: String,
    truncated: bool,
}

impl Capped {
    fn push(&mut self, line: &str) {
        if self.text.len() + line.len() + 1 > OUTPUT_CAP {
            self.truncated = true;
            return;
        }
        self.text.push_str(line);
        self.text.push('\n');
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn quick(cmd: &str, timeout_ms: u64) -> (StepResult, Vec<(Stream, String)>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut lines = Vec::new();
        let r = run(
            cmd,
            dir.path(),
            Duration::from_millis(timeout_ms),
            &CancellationToken::new(),
            &mut |s, l| lines.push((s, l.to_string())),
        );
        (r, lines)
    }

    #[test]
    fn streams_lines_and_reports_exit_codes() {
        let (r, lines) = quick("echo one; echo two >&2; exit 3", 5_000);
        assert_eq!(r.ending, Ending::Exited);
        assert_eq!(r.exit_code, Some(3));
        assert!(!r.passed());
        assert_eq!(r.stdout, "one\n");
        assert_eq!(r.stderr, "two\n");
        assert!(lines.contains(&(Stream::Stdout, "one".into())));
        assert!(lines.contains(&(Stream::Stderr, "two".into())));
        assert!(quick("true", 5_000).0.passed());
    }

    /// spec/12 M4: a command that hangs is killed, with its children, at the timeout.
    #[test]
    fn a_hanging_command_and_its_children_are_killed_at_the_timeout() {
        let dir = tempfile::tempdir().expect("tempdir");
        let marker = dir.path().join("child-survived");
        // The child sleeps then writes a marker; if it survived the kill, the
        // marker appears after the parent was killed.
        let cmd = format!("(sleep 2; touch '{}') & sleep 30", marker.display());
        let started = Instant::now();
        let r = run(
            &cmd,
            dir.path(),
            Duration::from_millis(500),
            &CancellationToken::new(),
            &mut |_, _| {},
        );
        assert_eq!(r.ending, Ending::TimedOut);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        std::thread::sleep(Duration::from_millis(2_500));
        assert!(
            !marker.exists(),
            "the background child outlived the timeout"
        );
    }

    #[test]
    fn cancel_stops_the_command() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            c2.cancel();
        });
        let r = run(
            "sleep 30",
            dir.path(),
            Duration::from_secs(60),
            &cancel,
            &mut |_, _| {},
        );
        assert_eq!(r.ending, Ending::Cancelled);
        assert!(r.elapsed < Duration::from_secs(5));
    }

    #[test]
    fn environment_is_cleaned_and_output_capped() {
        let (r, _) = quick("env | sort", 5_000);
        let names: Vec<&str> = r
            .stdout
            .lines()
            .filter_map(|l| l.split('=').next())
            .collect();
        for n in &names {
            assert!(
                KEEP_ENV.contains(n)
                    || SET_ENV.iter().any(|(k, _)| k == n)
                    || ["PWD", "SHLVL", "_", "OLDPWD"].contains(n),
                "{n} leaked into the command environment"
            );
        }
        let (big, _) = quick("yes 0123456789 | head -c 3000000", 20_000);
        assert!(big.truncated);
        assert!(big.stdout.len() <= OUTPUT_CAP);
    }

    #[test]
    fn colours_are_stripped() {
        assert_eq!(
            strip_ansi("\u{1b}[1m\u{1b}[32m✓\u{1b}[39m ok\u{1b}[22m"),
            "✓ ok"
        );
        assert_eq!(
            strip_ansi("\u{1b}]8;;http://x\u{7}link\u{1b}]8;;\u{7}"),
            "link"
        );
        let (r, _) = quick("printf '\\033[31mred\\033[0m\\n'", 5_000);
        assert_eq!(r.stdout, "red\n");
        let (env, _) = quick("echo $NO_COLOR", 5_000);
        assert_eq!(env.stdout, "1\n");
    }

    #[test]
    fn a_missing_directory_fails_to_start() {
        let r = run(
            "true",
            Path::new("/nonexistent/qboot"),
            Duration::from_secs(1),
            &CancellationToken::new(),
            &mut |_, _| {},
        );
        assert_eq!(r.ending, Ending::FailedToStart);
    }
}
