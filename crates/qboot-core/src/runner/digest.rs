//! Failure digests for the review runner (spec/15 §6.3).
//!
//! Tool output becomes compiler diagnostics, at most five failing tests, or the
//! head and tail of the raw log when nothing could be parsed.

use std::collections::HashMap;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::hash::sha256_hex;

const MAX_FAILING_TESTS: usize = 5;
const CONTEXT_LINES: usize = 40;
const CONTEXT_LIMIT: usize = CONTEXT_LINES * 2;

/// Which parser applies to a step's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Tool {
    Cargo,
    CargoTest,
    Tsc,
    Vitest,
    Junit,
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Diagnostic {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TestFailure {
    pub name: String,
    pub message: String,
    pub location: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Digest {
    pub step: String,
    /// Compiler errors (warnings are not included), in output order, deduplicated.
    pub diagnostics: Vec<Diagnostic>,
    /// At most the first 5 failing tests.
    pub failing_tests: Vec<TestFailure>,
    /// Only when nothing could be parsed: first and last 40 lines of stdout+stderr.
    pub head: Vec<String>,
    pub tail: Vec<String>,
}

impl Digest {
    /// One line per diagnostic: `file:line:col code message`, then one per failing
    /// test: `test <name>: <message> (<location>)` (location part omitted when None).
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.diagnostics.len() + self.failing_tests.len());
        for diag in &self.diagnostics {
            out.push(format!(
                "{}:{}:{} {} {}",
                diag.file, diag.line, diag.col, diag.code, diag.message
            ));
        }
        for failure in &self.failing_tests {
            out.push(match &failure.location {
                Some(location) => {
                    format!("test {}: {} ({location})", failure.name, failure.message)
                }
                None => format!("test {}: {}", failure.name, failure.message),
            });
        }
        out
    }

    /// `sha256:` + hex of (step, sorted "code file:line" strings, sorted failing test names),
    /// joined with '\n'. Equal for the same failures regardless of output order or message text.
    pub fn signature(&self) -> String {
        let mut keys: Vec<String> = self
            .diagnostics
            .iter()
            .map(|diag| format!("{} {}:{}", diag.code, diag.file, diag.line))
            .collect();
        keys.sort();
        let mut names: Vec<&str> = self
            .failing_tests
            .iter()
            .map(|failure| failure.name.as_str())
            .collect();
        names.sort_unstable();

        let mut payload = String::new();
        payload.push_str(&self.step);
        for key in &keys {
            payload.push('\n');
            payload.push_str(key);
        }
        for name in names {
            payload.push('\n');
            payload.push_str(name);
        }
        format!("sha256:{}", sha256_hex(payload.as_bytes()))
    }
}

/// Parse `stdout` and `stderr` from `tool` into a failure digest for `step`.
pub fn parse(step: &str, tool: Tool, stdout: &str, stderr: &str) -> Digest {
    let (diagnostics, failing_tests) = match tool {
        Tool::Cargo => (parse_cargo(stdout), Vec::new()),
        Tool::CargoTest => (Vec::new(), parse_cargo_test(stdout, stderr)),
        Tool::Tsc => (parse_tsc(stdout, stderr), Vec::new()),
        Tool::Vitest => (Vec::new(), parse_vitest(stdout, stderr)),
        Tool::Junit => (Vec::new(), parse_junit(stdout, stderr)),
        Tool::Raw => (Vec::new(), Vec::new()),
    };
    assemble(step, diagnostics, failing_tests, stdout, stderr)
}

fn assemble(
    step: &str,
    diagnostics: Vec<Diagnostic>,
    failing_tests: Vec<TestFailure>,
    stdout: &str,
    stderr: &str,
) -> Digest {
    let failing_tests: Vec<TestFailure> =
        failing_tests.into_iter().take(MAX_FAILING_TESTS).collect();
    let (head, tail) = if diagnostics.is_empty() && failing_tests.is_empty() {
        head_tail(stdout, stderr)
    } else {
        (Vec::new(), Vec::new())
    };
    Digest {
        step: step.to_string(),
        diagnostics,
        failing_tests,
        head,
        tail,
    }
}

/// Head and tail of stdout followed by stderr.
///
/// Eighty lines or fewer: `head` is the whole output and `tail` is empty.
/// Longer output: the first 40 lines and the last 40 lines.
fn head_tail(stdout: &str, stderr: &str) -> (Vec<String>, Vec<String>) {
    let lines: Vec<String> = stdout
        .lines()
        .chain(stderr.lines())
        .map(str::to_string)
        .collect();
    if lines.len() <= CONTEXT_LIMIT {
        (lines, Vec::new())
    } else {
        let tail_start = lines.len() - CONTEXT_LINES;
        (
            lines[..CONTEXT_LINES].to_vec(),
            lines[tail_start..].to_vec(),
        )
    }
}

fn push_diag(out: &mut Vec<Diagnostic>, diag: Diagnostic) {
    if !out.contains(&diag) {
        out.push(diag);
    }
}

fn parse_cargo(stdout: &str) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for line in stdout.lines() {
        let Ok(envelope) = serde_json::from_str::<CargoEnvelope>(line) else {
            continue;
        };
        if envelope.reason != "compiler-message" {
            continue;
        }
        let Some(message) = envelope.message else {
            continue;
        };
        if message.level != "error" {
            continue;
        }
        if let Some(diag) = cargo_diagnostic(message) {
            push_diag(&mut diagnostics, diag);
        }
    }
    diagnostics
}

fn cargo_diagnostic(message: CargoMessage) -> Option<Diagnostic> {
    let (file, line, col) = {
        let span = message
            .spans
            .iter()
            .find(|span| span.is_primary)
            .or_else(|| message.spans.first())?;
        (span.file_name.clone(), span.line_start, span.column_start)
    };
    let code = message
        .code
        .and_then(|code| code.code)
        .filter(|code| !code.is_empty())
        .unwrap_or_else(|| "error".to_string());
    Some(Diagnostic {
        file,
        line,
        col,
        code,
        message: message.message,
    })
}

#[derive(Deserialize)]
struct CargoEnvelope {
    reason: String,
    #[serde(default)]
    message: Option<CargoMessage>,
}

#[derive(Deserialize)]
struct CargoMessage {
    message: String,
    level: String,
    #[serde(default)]
    code: Option<CargoCode>,
    #[serde(default)]
    spans: Vec<CargoSpan>,
}

#[derive(Deserialize)]
struct CargoCode {
    #[serde(default)]
    code: Option<String>,
}

#[derive(Deserialize)]
struct CargoSpan {
    file_name: String,
    line_start: u32,
    column_start: u32,
    #[serde(default)]
    is_primary: bool,
}

fn parse_cargo_test(stdout: &str, stderr: &str) -> Vec<TestFailure> {
    let lines: Vec<&str> = stdout.lines().chain(stderr.lines()).collect();
    let details = failure_details(&lines);
    failed_names(&lines)
        .into_iter()
        .map(|name| {
            let (message, location) = details.get(&name).cloned().unwrap_or_default();
            TestFailure {
                name,
                message,
                location,
            }
        })
        .collect()
}

fn failed_names(lines: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    for line in lines {
        if let Some(name) = failed_test_name(line)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

fn failed_test_name(line: &str) -> Option<String> {
    let name = line
        .trim()
        .strip_prefix("test ")?
        .strip_suffix(" ... FAILED")?;
    (!name.is_empty()).then(|| name.to_string())
}

fn failure_details(lines: &[&str]) -> HashMap<String, (String, Option<String>)> {
    let mut details = HashMap::new();
    let mut index = 0;
    while index < lines.len() {
        if let Some(name) = section_name(lines[index]) {
            let start = index + 1;
            let end = (start..lines.len())
                .find(|&cursor| section_name(lines[cursor]).is_some())
                .unwrap_or(lines.len());
            if let Some(detail) = panic_in(&lines[start..end]) {
                details.entry(name.to_string()).or_insert(detail);
            }
            index = end;
        } else {
            index += 1;
        }
    }
    details
}

fn section_name(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("---- ")?;
    rest.strip_suffix(" stdout ----")
        .or_else(|| rest.strip_suffix(" stderr ----"))
        .filter(|name| !name.is_empty())
}

fn panic_in(lines: &[&str]) -> Option<(String, Option<String>)> {
    let index = lines
        .iter()
        .position(|line| panic_location(line).is_some())?;
    let location = panic_location(lines[index])?;
    let message = lines[index + 1..]
        .iter()
        .take_while(|line| !line.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    Some((message, Some(location)))
}

/// `panicked at <file>:<line>:<col>:` from rustc's current panic header.
fn panic_location(line: &str) -> Option<String> {
    let rest = line.split_once("panicked at ")?.1.trim();
    let rest = rest.strip_suffix(':').unwrap_or(rest);
    let (file_line, col) = rest.rsplit_once(':')?;
    let (file, line_no) = file_line.rsplit_once(':')?;
    if file.is_empty() || line_no.parse::<u32>().is_err() || col.parse::<u32>().is_err() {
        return None;
    }
    Some(format!("{file}:{line_no}:{col}"))
}

fn parse_tsc(stdout: &str, stderr: &str) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        if let Some(diag) = tsc_diagnostic(line) {
            push_diag(&mut diagnostics, diag);
        }
    }
    diagnostics
}

fn tsc_diagnostic(line: &str) -> Option<Diagnostic> {
    tsc_paren(line).or_else(|| tsc_pretty(line))
}

/// `src/a.ts(12,5): error TS2322: ...`
fn tsc_paren(line: &str) -> Option<Diagnostic> {
    let (head, tail) = line.trim().split_once("): error ")?;
    let (file, loc) = head.rsplit_once('(')?;
    let (line_no, col) = loc.split_once(',')?;
    tsc_diag(file, line_no, col, tail)
}

/// `src/a.ts:12:5 - error TS2322: ...`
fn tsc_pretty(line: &str) -> Option<Diagnostic> {
    let (head, tail) = line.trim().split_once(" - error ")?;
    let (file_line, col) = head.rsplit_once(':')?;
    let (file, line_no) = file_line.rsplit_once(':')?;
    tsc_diag(file, line_no, col, tail)
}

fn tsc_diag(file: &str, line_no: &str, col: &str, tail: &str) -> Option<Diagnostic> {
    let (code, message) = split_code_message(tail)?;
    if file.is_empty() {
        return None;
    }
    Some(Diagnostic {
        file: file.to_string(),
        line: line_no.trim().parse().ok()?,
        col: col.trim().parse().ok()?,
        code,
        message,
    })
}

fn split_code_message(tail: &str) -> Option<(String, String)> {
    let (code, message) = tail.split_once(':')?;
    let code = code.trim();
    if code.is_empty() || code.chars().any(char::is_whitespace) {
        return None;
    }
    Some((code.to_string(), message.trim().to_string()))
}

fn parse_vitest(stdout: &str, stderr: &str) -> Vec<TestFailure> {
    if let Some(report) = parse_json::<VitestReport>(stdout) {
        return vitest_failures(report);
    }
    parse_json(stderr).map(vitest_failures).unwrap_or_default()
}

fn vitest_failures(report: VitestReport) -> Vec<TestFailure> {
    let mut failures = Vec::new();
    for file in report.test_results {
        let file_name = file.name;
        for assertion in file.assertion_results {
            if assertion.status != "failed" {
                continue;
            }
            let name = match assertion.full_name {
                Some(name) if !name.is_empty() => name,
                _ => assertion.title,
            };
            let message = assertion
                .failure_messages
                .first()
                .and_then(|text| text.lines().next())
                .unwrap_or("")
                .to_string();
            let location = vitest_location(&file_name, assertion.location.as_ref());
            failures.push(TestFailure {
                name,
                message,
                location,
            });
        }
    }
    failures
}

fn vitest_location(file_name: &str, location: Option<&VitestLocation>) -> Option<String> {
    let Some(location) = location else {
        return (!file_name.is_empty()).then(|| file_name.to_string());
    };
    let file = location
        .file
        .as_deref()
        .filter(|file| !file.is_empty())
        .unwrap_or(file_name);
    if file.is_empty() {
        return None;
    }
    match (location.line, location.column) {
        (Some(line), Some(column)) => Some(format!("{file}:{line}:{column}")),
        _ => Some(file.to_string()),
    }
}

fn parse_json<T: DeserializeOwned>(text: &str) -> Option<T> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(value) = serde_json::from_str(trimmed) {
        return Some(value);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if start >= end {
        return None;
    }
    serde_json::from_str(&trimmed[start..=end]).ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VitestReport {
    #[serde(default)]
    test_results: Vec<VitestFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VitestFile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    assertion_results: Vec<VitestAssertion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VitestAssertion {
    #[serde(default)]
    status: String,
    #[serde(default)]
    full_name: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    failure_messages: Vec<String>,
    #[serde(default)]
    location: Option<VitestLocation>,
}

#[derive(Deserialize)]
struct VitestLocation {
    #[serde(default)]
    line: Option<u32>,
    #[serde(default)]
    column: Option<u32>,
    #[serde(default)]
    file: Option<String>,
}

fn parse_junit(stdout: &str, stderr: &str) -> Vec<TestFailure> {
    if looks_like_junit(stdout) {
        junit_xml(stdout)
    } else if looks_like_junit(stderr) {
        junit_xml(stderr)
    } else {
        Vec::new()
    }
}

fn looks_like_junit(text: &str) -> bool {
    text.contains("<testcase")
}

fn junit_xml(xml: &str) -> Vec<TestFailure> {
    let mut reader = Reader::from_str(xml);
    let mut state = JunitState::default();
    let mut out = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => on_tag(&tag, false, &mut state, &mut out),
            Ok(Event::Empty(tag)) => on_tag(&tag, true, &mut state, &mut out),
            Ok(Event::Text(text)) => push_failure_text(&mut state, text.as_ref()),
            Ok(Event::CData(text)) => push_failure_text(&mut state, text.as_ref()),
            Ok(Event::GeneralRef(refer)) => {
                if state.in_failure {
                    state.failure_text.push_str(&decode_ref(refer.as_ref()));
                }
            }
            Ok(Event::End(tag)) => on_end(tag.local_name().as_ref(), &mut state, &mut out),
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    end_testcase(&mut state, &mut out);
    out
}

#[derive(Default)]
struct JunitState {
    current: Option<OpenCase>,
    in_failure: bool,
    failure_attr: Option<String>,
    failure_text: String,
}

struct OpenCase {
    name: String,
    location: Option<String>,
    failure: Option<String>,
}

fn on_tag(tag: &BytesStart<'_>, empty: bool, state: &mut JunitState, out: &mut Vec<TestFailure>) {
    match tag.local_name().as_ref() {
        "testcase" => {
            end_testcase(state, out);
            if !empty {
                state.current = Some(open_case(tag));
            }
        }
        "failure" | "error" if empty => {
            record_failure(state, attr(tag, "message").unwrap_or_default());
        }
        "failure" | "error" => {
            state.in_failure = true;
            state.failure_attr = attr(tag, "message");
            state.failure_text.clear();
        }
        _ => {}
    }
}

fn on_end(name: &str, state: &mut JunitState, out: &mut Vec<TestFailure>) {
    match name {
        "failure" | "error" if state.in_failure => commit_failure(state),
        "testcase" => end_testcase(state, out),
        _ => {}
    }
}

fn end_testcase(state: &mut JunitState, out: &mut Vec<TestFailure>) {
    if state.in_failure {
        commit_failure(state);
    }
    state.in_failure = false;
    state.failure_attr = None;
    state.failure_text.clear();
    if let Some(case) = state.current.take()
        && let Some(message) = case.failure
    {
        out.push(TestFailure {
            name: case.name,
            message,
            location: case.location,
        });
    }
}

fn commit_failure(state: &mut JunitState) {
    let message = match state.failure_attr.take() {
        Some(message) if !message.trim().is_empty() => message,
        _ => first_content_line(&state.failure_text),
    };
    state.failure_text.clear();
    state.in_failure = false;
    record_failure(state, message);
}

fn record_failure(state: &mut JunitState, message: String) {
    if let Some(case) = state.current.as_mut()
        && case.failure.is_none()
    {
        case.failure = Some(message);
    }
}

fn push_failure_text(state: &mut JunitState, text: &str) {
    if state.in_failure {
        state.failure_text.push_str(text);
    }
}

fn open_case(tag: &BytesStart<'_>) -> OpenCase {
    let raw_name = attr(tag, "name").unwrap_or_default();
    let raw_name = raw_name.trim().to_string();
    let name = match attr(tag, "classname") {
        Some(classname) if !classname.trim().is_empty() => {
            format!("{}.{raw_name}", classname.trim())
        }
        _ => raw_name,
    };
    OpenCase {
        name,
        location: junit_location(attr(tag, "file"), attr(tag, "line")),
        failure: None,
    }
}

fn junit_location(file: Option<String>, line: Option<String>) -> Option<String> {
    let file = file?;
    let line = line?;
    let file = file.trim();
    let line = line.trim();
    if file.is_empty() || line.is_empty() {
        return None;
    }
    Some(format!("{file}:{line}"))
}

fn attr(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let attribute = tag.try_get_attribute(name).ok().flatten()?;
    let value = match attribute.normalized_value(XmlVersion::Implicit1_0) {
        Ok(value) => value.into_owned(),
        Err(_) => attribute.value.into_owned(),
    };
    Some(value)
}

fn first_content_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

fn decode_ref(body: &str) -> String {
    if let Some(ch) = predefined(body) {
        return ch.to_string();
    }
    numeric_ref(body)
        .and_then(char::from_u32)
        .map(|ch| ch.to_string())
        .unwrap_or_default()
}

fn predefined(body: &str) -> Option<char> {
    match body {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "apos" => Some('\''),
        "quot" => Some('"'),
        _ => None,
    }
}

fn numeric_ref(body: &str) -> Option<u32> {
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        body.strip_prefix('#').and_then(|dec| dec.parse().ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const CARGO_BUILD: &str =
        include_str!("../../../qboot-testkit/fixtures/digest/cargo-build.jsonl");
    const CARGO_TEST: &str = include_str!("../../../qboot-testkit/fixtures/digest/cargo-test.txt");
    const TSC: &str = include_str!("../../../qboot-testkit/fixtures/digest/tsc.txt");
    const VITEST: &str = include_str!("../../../qboot-testkit/fixtures/digest/vitest.json");
    const JUNIT: &str = include_str!("../../../qboot-testkit/fixtures/digest/junit.xml");
    const RAW: &str = include_str!("../../../qboot-testkit/fixtures/digest/raw.txt");

    #[test]
    fn cargo_build_digest_lists_errors_only() {
        let stderr = "note: run with RUST_BACKTRACE=1\n".repeat(100);
        let digest = parse("build", Tool::Cargo, CARGO_BUILD, &stderr);
        assert_eq!(
            digest.lines(),
            vec![
                "src/cart.rs:27:18 E0308 mismatched types".to_string(),
                "src/pricing.rs:11:5 E0425 cannot find function `apply_discount` in this scope"
                    .to_string(),
            ]
        );
        assert!(digest.head.is_empty());
        assert!(digest.tail.is_empty());
        assert_eq!(digest.diagnostics.len(), 2);
    }

    #[test]
    fn cargo_without_code_uses_error() {
        let stdout = concat!(
            r#"{"reason":"compiler-message","message":{"message":"linking with `cc` failed","code":null,"level":"error","spans":[{"file_name":"src/lib.rs","line_start":1,"column_start":1,"is_primary":false},{"file_name":"src/lib.rs","line_start":3,"column_start":1,"is_primary":true}]}}"#,
            "\n"
        );
        let digest = parse("build", Tool::Cargo, stdout, "");
        assert_eq!(
            digest.lines(),
            vec!["src/lib.rs:3:1 error linking with `cc` failed".to_string()]
        );
    }

    #[test]
    fn cargo_test_digest_lists_failing_tests() {
        let digest = parse("test", Tool::CargoTest, CARGO_TEST, "");
        assert_eq!(
            digest.lines(),
            vec![
                "test cart::tests::applies_percent_discount: assertion `left == right` failed\n  left: 90.0\n right: 85.5 (src/cart.rs:48:9)".to_string(),
                "test cart::tests::tax_rounds_half_up: tax should round half up, got 0.065 (src/tax.rs:19:5)".to_string(),
            ]
        );
        assert!(digest.head.is_empty());
        assert!(digest.tail.is_empty());
    }

    #[test]
    fn failing_tests_are_capped_at_five() {
        let mut lines = vec!["running 7 tests".to_string()];
        for index in 1..=7 {
            lines.push(format!("test tests::case_{index} ... FAILED"));
        }
        lines.push(String::new());
        for index in 1..=7 {
            lines.push(format!("---- tests::case_{index} stdout ----"));
            lines.push(String::new());
            lines.push(format!(
                "thread 'tests::case_{index}' panicked at src/lib.rs:{index}:1:"
            ));
            lines.push(format!("case {index} broke"));
            lines.push(String::new());
        }
        let digest = parse("test", Tool::CargoTest, &lines.join("\n"), "");
        assert_eq!(digest.failing_tests.len(), 5);
        assert_eq!(
            digest
                .failing_tests
                .iter()
                .map(|failure| failure.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "tests::case_1",
                "tests::case_2",
                "tests::case_3",
                "tests::case_4",
                "tests::case_5",
            ]
        );
        assert_eq!(digest.failing_tests[0].message, "case 1 broke");
        assert_eq!(
            digest.failing_tests[0].location.as_deref(),
            Some("src/lib.rs:1:1")
        );
        assert!(digest.head.is_empty());
        assert!(digest.tail.is_empty());
    }

    #[test]
    fn tsc_digest_accepts_both_formats() {
        let digest = parse("check", Tool::Tsc, TSC, "");
        assert_eq!(
            digest.lines(),
            vec![
                "src/checkout.ts:12:5 TS2322 Type 'string' is not assignable to type 'number'."
                    .to_string(),
                "src/tax.ts:4:9 TS2551 Property 'ammount' does not exist on type 'Cart'. Did you mean 'amount'?".to_string(),
            ]
        );
        assert!(digest.head.is_empty());
    }

    #[test]
    fn vitest_digest_lists_failed_assertions() {
        let digest = parse("test", Tool::Vitest, VITEST, "");
        assert_eq!(
            digest.lines(),
            vec![
                "test checkout applies the member discount: AssertionError: expected 90 to be 85.5 // Object.is equality (/Users/dev/checkout/tests/checkout.test.ts:18:5)".to_string(),
                "test checkout rejects an empty cart: Error: cart is empty (/Users/dev/checkout/tests/checkout.test.ts)".to_string(),
            ]
        );
        assert!(digest.head.is_empty());
    }

    #[test]
    fn vitest_uses_title_when_full_name_is_missing() {
        let stdout = r#"{
            "testResults": [{
                "name": "tests/cart.test.ts",
                "assertionResults": [{
                    "status": "failed",
                    "title": "rejects a negative quantity",
                    "failureMessages": ["Error: quantity must be positive\n at tests/cart.test.ts:11:7"]
                }]
            }]
        }"#;
        let digest = parse("test", Tool::Vitest, stdout, "");
        assert_eq!(
            digest.lines(),
            vec![
                "test rejects a negative quantity: Error: quantity must be positive (tests/cart.test.ts)".to_string(),
            ]
        );
    }

    #[test]
    fn junit_digest_lists_failures_and_errors() {
        let digest = parse("test", Tool::Junit, JUNIT, "");
        assert_eq!(
            digest.lines(),
            vec![
                "test tests.test_checkout.test_discount_applies: AssertionError: assert 90.0 == 85.5 (tests/test_checkout.py:24)".to_string(),
                "test tests.test_checkout.test_empty_cart_raises: ValueError: cart is empty (tests/test_checkout.py:36)".to_string(),
            ]
        );
        assert!(digest.head.is_empty());
    }

    #[test]
    fn junit_message_falls_back_and_unescapes() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<testsuites>
  <testsuite name="pytest" tests="2" failures="2">
    <testcase classname="tests.test_checkout" name="test_lt" file="tests/test_checkout.py" line="4">
      <failure message="assert 1 &lt; 2"/>
    </testcase>
    <testcase name="test_bare">
      <failure>first line of the body
second line</failure>
    </testcase>
  </testsuite>
</testsuites>
"#;
        let digest = parse("test", Tool::Junit, xml, "");
        assert_eq!(
            digest.lines(),
            vec![
                "test tests.test_checkout.test_lt: assert 1 < 2 (tests/test_checkout.py:4)"
                    .to_string(),
                "test test_bare: first line of the body".to_string(),
            ]
        );
    }

    #[test]
    fn raw_keeps_head_and_tail() {
        let digest = parse("full", Tool::Raw, RAW, "");
        assert!(digest.lines().is_empty());
        assert_eq!(digest.head.len(), 40);
        assert_eq!(digest.tail.len(), 40);
        assert_eq!(
            digest.head[0],
            "001 | scripts/check.sh: rustfmt --check --edition 2021 [1/120]"
        );
        assert_eq!(
            digest.head[39],
            "040 | scripts/check.sh: cargo build --all-targets --message-format=json [40/120]"
        );
        assert_eq!(
            digest.tail[0],
            "081 | scripts/check.sh: cargo clippy --all-targets -- -D warnings [81/120]"
        );
        assert_eq!(
            digest.tail[39],
            "120 | scripts/check.sh: cargo test --all-targets -- --test-threads=8 [120/120]"
        );

        let digest = parse("full", Tool::Raw, &numbered("line", 10), "");
        assert_eq!(digest.head.len(), 10);
        assert!(digest.tail.is_empty());

        let digest = parse("full", Tool::Raw, &numbered("line", 80), "");
        assert_eq!(digest.head.len(), 80);
        assert!(digest.tail.is_empty());
        assert_eq!(digest.head[79], "line 80");

        let digest = parse("full", Tool::Raw, &numbered("line", 81), "");
        assert_eq!(digest.head.len(), 40);
        assert_eq!(digest.tail.len(), 40);
        assert_eq!(digest.head[0], "line 1");
        assert_eq!(digest.head[39], "line 40");
        assert_eq!(digest.tail[0], "line 42");
        assert_eq!(digest.tail[39], "line 81");

        let digest = parse(
            "full",
            Tool::Raw,
            &numbered("out", 50),
            &numbered("err", 40),
        );
        assert_eq!(digest.head.len(), 40);
        assert_eq!(digest.tail.len(), 40);
        assert_eq!(digest.head[0], "out 1");
        assert_eq!(digest.head[39], "out 40");
        assert_eq!(digest.tail[0], "err 1");
        assert_eq!(digest.tail[39], "err 40");

        let digest = parse("full", Tool::Raw, "", "");
        assert!(digest.head.is_empty());
        assert!(digest.tail.is_empty());
    }

    #[test]
    fn unparsed_output_keeps_head_and_tail_for_every_tool() {
        let stdout = "all good\n";
        let stderr = "also\n";
        for tool in [
            Tool::Cargo,
            Tool::CargoTest,
            Tool::Tsc,
            Tool::Vitest,
            Tool::Junit,
            Tool::Raw,
        ] {
            let digest = parse("step", tool, stdout, stderr);
            assert_eq!(
                digest.head,
                vec!["all good".to_string(), "also".to_string()],
                "{tool:?}"
            );
            assert!(digest.tail.is_empty(), "{tool:?}");
            assert!(digest.lines().is_empty(), "{tool:?}");
        }
    }

    #[test]
    fn signature_ignores_order_and_message_text() {
        let first = cargo_error("src/a.rs", 12, 1, "E0308", "mismatched types");
        let second = cargo_error(
            "src/b.rs",
            4,
            2,
            "E0425",
            "cannot find value `rate` in this scope",
        );
        let original = format!("{first}\n{second}\n");
        let reordered = format!(
            "{}\n{}\n",
            cargo_error("src/b.rs", 4, 9, "E0425", "cannot find value `rate`"),
            cargo_error("src/a.rs", 12, 3, "E0308", "expected i64, found f64"),
        );
        let left = parse("build", Tool::Cargo, &original, "");
        let right = parse("build", Tool::Cargo, &reordered, "");
        assert_eq!(left.signature(), right.signature());
        assert_ne!(left.lines(), right.lines());

        let mut with_tests = left.clone();
        with_tests.failing_tests = vec![
            TestFailure {
                name: "tests::beta".to_string(),
                message: "beta text".to_string(),
                location: Some("src/a.rs:1:1".to_string()),
            },
            TestFailure {
                name: "tests::alpha".to_string(),
                message: "alpha text".to_string(),
                location: None,
            },
        ];
        let mut flipped = with_tests.clone();
        flipped.diagnostics.reverse();
        flipped.failing_tests.reverse();
        flipped.diagnostics[0].message = "different wording".to_string();
        flipped.diagnostics[0].col = 99;
        assert_eq!(with_tests.signature(), flipped.signature());

        let payload = "build\nE0308 src/a.rs:12\nE0425 src/b.rs:4\ntests::alpha\ntests::beta";
        assert_eq!(
            with_tests.signature(),
            format!("sha256:{}", sha256_hex(payload.as_bytes()))
        );
        let signature = with_tests.signature();
        assert!(signature.starts_with("sha256:"));
        assert_eq!(signature.len(), "sha256:".len() + 64);
        assert!(
            signature["sha256:".len()..]
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase())
        );

        flipped.diagnostics[0].line += 1;
        assert_ne!(with_tests.signature(), flipped.signature());
        assert_ne!(
            left.signature(),
            parse("lint", Tool::Cargo, &original, "").signature()
        );

        let moved = format!(
            "{}\n{}\n",
            cargo_error("src/a.rs", 13, 1, "E0308", "mismatched types"),
            cargo_error(
                "src/b.rs",
                4,
                2,
                "E0425",
                "cannot find value `rate` in this scope"
            ),
        );
        assert_ne!(
            left.signature(),
            parse("build", Tool::Cargo, &moved, "").signature()
        );
    }

    fn numbered(prefix: &str, count: usize) -> String {
        (1..=count)
            .map(|index| format!("{prefix} {index}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn cargo_error(file: &str, line: u32, col: u32, code: &str, message: &str) -> String {
        serde_json::json!({
            "reason": "compiler-message",
            "message": {
                "message": message,
                "code": { "code": code },
                "level": "error",
                "spans": [{
                    "file_name": file,
                    "line_start": line,
                    "column_start": col,
                    "is_primary": true
                }]
            }
        })
        .to_string()
    }
}
