//! Running one check command (spec/15 §6.1): a cleaned environment, its own
//! process group (so a timeout or cancel kills its children too), per-stream
//! output caps and line-by-line streaming.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

/// Output kept per stream (spec/15 §6.1).
pub const OUTPUT_CAP: usize = 2 * 1024 * 1024;
// Leave room for the retained newline within the specified per-stream cap.
const LINE_CAP: usize = OUTPUT_CAP - 1;
const OUTPUT_QUEUE: usize = 64;

enum Output {
    Line(Stream, String),
    Incomplete(Stream),
}

/// Bound allocation and queueing before delivering output to the owner/UI.
/// Once incomplete, drain in fixed chunks so the child cannot block its pipes.
fn read_output(
    mut pipe: Box<dyn Read + Send>,
    stream: Stream,
    tx: mpsc::SyncSender<Output>,
    stop: CancellationToken,
) {
    let mut chunk = [0u8; 4096];
    let mut line = Vec::with_capacity(LINE_CAP);
    let mut consumed = 0usize;
    let mut incomplete = false;
    while !stop.is_cancelled() {
        let n = match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                let _ = tx.send(Output::Incomplete(stream));
                return;
            }
        };
        if incomplete {
            continue;
        }
        for byte in &chunk[..n] {
            consumed = consumed.saturating_add(1);
            if consumed > OUTPUT_CAP || (*byte != b'\n' && line.len() == LINE_CAP) {
                incomplete = true;
                if tx.send(Output::Incomplete(stream)).is_err() {
                    return;
                }
                line.clear();
                break;
            }
            if *byte == b'\n' {
                let text = strip_ansi(String::from_utf8_lossy(&line).trim_end_matches('\r'));
                if tx.send(Output::Line(stream, text)).is_err() {
                    return;
                }
                line.clear();
            } else {
                line.push(*byte);
            }
        }
    }
    if !incomplete && !line.is_empty() && !stop.is_cancelled() {
        let text = strip_ansi(String::from_utf8_lossy(&line).trim_end_matches('\r'));
        let _ = tx.send(Output::Line(stream, text));
    }
}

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
    /// Output was dropped, exceeded a line/stream budget or could not be read.
    pub truncated: bool,
    pub elapsed: Duration,
}

impl StepResult {
    pub fn passed(&self) -> bool {
        self.ending == Ending::Exited && self.exit_code == Some(0) && !self.truncated
    }
}

/// Run `command` with `sh -c` in `cwd`. `on_line` sees retained output as it
/// arrives and must return promptly. Blocks until the command ends, times out
/// or is cancelled; call it from a blocking thread.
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

    let (tx, rx) = mpsc::sync_channel::<Output>(OUTPUT_QUEUE);
    let stop_readers = CancellationToken::new();
    let mut reader_failed = false;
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
        let stop = stop_readers.clone();
        match std::thread::Builder::new()
            .name("qboot-runner-io".into())
            .spawn(move || read_output(pipe, stream, tx, stop))
        {
            Ok(thread) => Some(thread),
            Err(_) => {
                reader_failed = true;
                None
            }
        }
    })
    .collect();
    drop(tx);

    let mut out = Capped::default();
    let mut err = Capped::default();
    out.truncated = reader_failed;
    let deadline = started + timeout;
    let mut ending = None;
    let mut ended_at: Option<Instant> = None;
    let mut exit_code = None;
    loop {
        // Drain output, waking at least every 50 ms to check the child.
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(message) => receive_output(message, &mut out, &mut err, on_line),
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
    stop_readers.cancel();
    // The queue is bounded. Do not let a continually writing descendant keep
    // this final drain alive after the command/deadline has ended.
    for _ in 0..OUTPUT_QUEUE {
        let Ok(message) = rx.try_recv() else {
            break;
        };
        receive_output(message, &mut out, &mut err, on_line);
    }
    if readers.iter().any(|r| !r.is_finished()) {
        out.truncated = true;
    }
    drop(rx);
    for reader in readers {
        if reader.is_finished() && reader.join().is_err() {
            out.truncated = true;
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
    fn push(&mut self, line: &str) -> bool {
        if self.text.len() + line.len() + 1 > OUTPUT_CAP {
            self.truncated = true;
            return false;
        }
        self.text.push_str(line);
        self.text.push('\n');
        true
    }
}

fn receive_output(
    message: Output,
    out: &mut Capped,
    err: &mut Capped,
    on_line: &mut dyn FnMut(Stream, &str),
) {
    match message {
        Output::Incomplete(Stream::Stdout) => out.truncated = true,
        Output::Incomplete(Stream::Stderr) => err.truncated = true,
        Output::Line(stream, line) => {
            let target = match stream {
                Stream::Stdout => out,
                Stream::Stderr => err,
            };
            if line.len() > LINE_CAP {
                target.truncated = true;
            } else if target.push(&line) {
                on_line(stream, &line);
            }
        }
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
    fn a_long_unterminated_line_is_bounded_before_ui_delivery_and_cannot_pass() {
        let (result, lines) = quick("head -c 3000000 /dev/zero | tr '\\000' x", 5_000);
        assert!(result.truncated);
        assert!(
            !result.passed(),
            "incomplete check output cannot establish success"
        );
        assert!(lines.iter().all(|(_, line)| line.len() <= LINE_CAP));
        assert!(lines.iter().map(|(_, line)| line.len() + 1).sum::<usize>() <= OUTPUT_CAP);
    }

    #[test]
    fn continuous_output_still_observes_timeout_and_cancellation() {
        for cancel_during_output in [false, true] {
            let dir = tempfile::tempdir().expect("tempdir");
            let cancel = CancellationToken::new();
            let trigger = cancel.clone();
            let mut emitted = 0usize;
            let result = run(
                "yes x",
                dir.path(),
                Duration::from_millis(200),
                &cancel,
                &mut |_, _| {
                    emitted += 1;
                    if cancel_during_output && emitted == 64 {
                        trigger.cancel();
                    }
                },
            );
            assert!(emitted > 0);
            assert_eq!(
                result.ending,
                if cancel_during_output {
                    Ending::Cancelled
                } else {
                    Ending::TimedOut
                }
            );
            assert!(!result.passed());
            assert!(
                result.elapsed < Duration::from_secs(3),
                "output must not defer deadline checks: {:?}",
                result.elapsed
            );
            assert!(result.stdout.len() <= OUTPUT_CAP);
        }
    }

    #[test]
    fn an_ordinary_large_line_within_the_stream_budget_is_preserved() {
        let (result, lines) = quick("head -c 40000 /dev/zero | tr '\\000' x", 5_000);
        assert!(result.passed(), "{result:?}");
        assert_eq!(result.stdout.len(), 40001);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].1.len(), 40000);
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
