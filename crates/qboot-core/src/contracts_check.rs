//! Contract signature compile check (spec/15 §2 Contracts, spec/14 D6).
//!
//! Rust blocks from contract documents are turned into one scratch crate.
//! Missing types and traits are stubbed and `cargo check` runs. Warn-only:
//! a failure is reported and never blocks approval.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::runner::process::{self, Ending, StepResult};

/// Outcome of the check (warn-only: it never blocks approval).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum CheckStatus {
    Passed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CheckProblem {
    /// The contract document (`docs/contracts/order.md`) and the 1-based line in it.
    pub doc: String,
    pub line: u32,
    /// The compiler message, one line, with its code: `E0308 mismatched types`.
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ContractCheck {
    pub status: CheckStatus,
    /// One line: `4 code blocks compile (2 stub types)`, `3 errors in 2 documents`,
    /// `no Rust code blocks`, `cargo not found`.
    pub summary: String,
    pub problems: Vec<CheckProblem>,
    /// Names qboot stubbed because no contract defines them.
    pub stubbed: Vec<String>,
}

/// The `rust` code blocks of contract documents as one `lib.rs`, with a map
/// from source lines back to (doc, line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    pub source: String,
    /// Index is the `lib.rs` line minus 1. `(document, 1-based line)`.
    pub lines: Vec<(String, u32)>,
    pub blocks: usize,
}

/// Type and trait names cargo reported as missing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Missing {
    pub types: Vec<String>,
    pub traits: Vec<String>,
}

const ALLOW: &str = "#![allow(dead_code, unused, clippy::all)]";

const CARGO_TOML: &str = "\
[package]
name = \"contracts_check\"
version = \"0.0.0\"
edition = \"2021\"

[workspace]
";

const CARGO_CHECK: &str = "cargo check --offline --message-format=json --quiet";

const PASSES: usize = 3;

/// `docs`: (path, markdown). Only fenced blocks whose language is `rust` or `rs`.
pub fn extract(docs: &[(String, String)]) -> Extracted {
    let mut source = String::new();
    let mut lines = Vec::new();
    let mut blocks = 0;
    push_line(&mut source, &mut lines, "", 0, ALLOW);
    for (doc, markdown) in docs {
        for block in rust_blocks(markdown) {
            blocks += 1;
            // A marker before each block, so neighbouring blocks stay apart and
            // the generated file records where the next block came from.
            let marker = format!("// {doc}:{}", block.start_line);
            push_line(&mut source, &mut lines, doc, block.start_line, &marker);
            let kept = compile_block(&block.lines);
            for (doc_line, text) in kept {
                push_line(&mut source, &mut lines, doc, doc_line, &text);
            }
        }
    }
    Extracted {
        source,
        lines,
        blocks,
    }
}

/// Type, trait and module names cargo reports as not found, from
/// `cargo check --message-format=json` stdout (E0412, E0405, E0433, E0422,
/// E0425 for paths, E0432 unresolved imports…).
pub fn missing_names(cargo_json: &str) -> Missing {
    let mut missing = Missing::default();
    for err in cargo_errors(cargo_json) {
        match err.code.as_str() {
            "E0412" | "E0422" => push_name(&mut missing.types, first_quoted_ident(&err.message)),
            "E0405" => push_name(&mut missing.traits, first_quoted_ident(&err.message)),
            "E0433" => push_name(&mut missing.types, first_quoted_ident(&err.message)),
            "E0432" => {
                for quoted in quoted(&err.message) {
                    for name in import_idents(quoted) {
                        push_name(&mut missing.types, Some(name));
                    }
                }
            }
            // Current rustc reports missing types as E0425 (`cannot find type`).
            // Older rustc used E0412. A bare value or function is left alone; a
            // path (`chrono::Utc`) is stubbed.
            "E0425" => classify_e0425(&err.message, &mut missing),
            _ => {}
        }
    }
    missing
}

/// Stub items for missing names: `pub struct Name;` (or generic:
/// `pub struct Name<T>(std::marker::PhantomData<T>);` when the name is used
/// with generics in the source) and `pub trait Name {}`.
pub fn stubs(missing: &Missing, source: &str) -> String {
    let mut out = String::new();
    for name in &missing.types {
        if !is_stub_name(name) || missing.traits.iter().any(|trait_name| trait_name == name) {
            continue;
        }
        out.push_str("pub struct ");
        out.push_str(name);
        if used_with_generics(name, source) {
            out.push_str("<T>(std::marker::PhantomData<T>)");
        }
        out.push_str(";\n");
    }
    for name in &missing.traits {
        if !is_stub_name(name) {
            continue;
        }
        out.push_str("pub trait ");
        out.push_str(name);
        out.push_str(" {}\n");
    }
    out
}

/// Compile the signatures in a scratch crate under `dir` (created if needed,
/// contents replaced). Up to 3 passes of `cargo check`. `Skipped` when there
/// are no Rust blocks or cargo cannot run.
pub fn check(
    dir: &Path,
    docs: &[(String, String)],
    timeout: Duration,
    cancel: &CancellationToken,
) -> ContractCheck {
    let extracted = extract(docs);
    if extracted.blocks == 0 {
        return skipped("no Rust code blocks");
    }
    if let Err(err) = prepare_dir(dir) {
        return failed(
            format!("could not prepare {}: {err}", dir.display()),
            Vec::new(),
            Vec::new(),
        );
    }

    let mut stub_src = String::new();
    let mut stubbed = Vec::new();
    let mut last = None;

    for pass in 0..PASSES {
        let lib = format!("{}{stub_src}", extracted.source);
        if let Err(err) = std::fs::write(dir.join("src/lib.rs"), lib) {
            return failed(
                format!("could not write {}/src/lib.rs: {err}", dir.display()),
                Vec::new(),
                stubbed,
            );
        }
        let result = process::run(CARGO_CHECK, dir, timeout, cancel, &mut |_, _| {});
        if cargo_missing(&result) {
            return skipped("cargo not found");
        }
        if result.passed() {
            return ContractCheck {
                status: CheckStatus::Passed,
                summary: compile_summary(extracted.blocks, stubbed.len()),
                problems: Vec::new(),
                stubbed,
            };
        }
        let ended = result.ending;
        let keep_going = ended == Ending::Exited && pass + 1 < PASSES;
        let fresh = if keep_going {
            unseen(&missing_names(&result.stdout), &stubbed)
        } else {
            Missing::default()
        };
        last = Some(result);
        if !keep_going || (fresh.types.is_empty() && fresh.traits.is_empty()) {
            break;
        }
        stub_src.push_str(&stubs(&fresh, &extracted.source));
        stubbed.extend(fresh.types);
        stubbed.extend(fresh.traits);
    }

    let Some(result) = last else {
        return failed("cargo check did not run", Vec::new(), stubbed);
    };
    if result.ending == Ending::TimedOut {
        return failed("cargo check timed out", Vec::new(), stubbed);
    }
    if result.ending == Ending::Cancelled {
        return failed("cargo check cancelled", Vec::new(), stubbed);
    }
    let problems = map_problems(&extracted, &result.stdout);
    if problems.is_empty() {
        return failed(
            fallback_summary(&result.stdout, &result.stderr),
            problems,
            stubbed,
        );
    }
    let summary = failure_summary(&problems);
    ContractCheck {
        status: CheckStatus::Failed,
        summary,
        problems,
        stubbed,
    }
}

fn push_line(
    source: &mut String,
    lines: &mut Vec<(String, u32)>,
    doc: &str,
    line: u32,
    text: &str,
) {
    source.push_str(text);
    source.push('\n');
    lines.push((doc.to_string(), line));
}

struct RustBlock {
    start_line: u32,
    lines: Vec<(u32, String)>,
}

/// Fenced blocks whose info string is `rust` or `rs` (CommonMark fences).
fn rust_blocks(markdown: &str) -> Vec<RustBlock> {
    let mut out = Vec::new();
    let mut open: Option<OpenFence> = None;
    for (index, line) in markdown.lines().enumerate() {
        let line_no = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let closing = open
            .as_ref()
            .is_some_and(|fence| closes(line, fence.ch, fence.len));
        if closing {
            if let Some(fence) = open.take()
                && fence.rust
            {
                out.push(fence.finish());
            }
            continue;
        }
        if let Some(fence) = open.as_mut() {
            if fence.rust {
                fence.lines.push((line_no, line.to_string()));
            }
            continue;
        }
        if let Some(fence) = opens(line) {
            open = Some(OpenFence {
                ch: fence.ch,
                len: fence.len,
                rust: is_rust_lang(&fence.lang),
                open_line: line_no,
                lines: Vec::new(),
            });
        }
    }
    if let Some(fence) = open
        && fence.rust
    {
        out.push(fence.finish());
    }
    out
}

struct OpenFence {
    ch: u8,
    len: usize,
    rust: bool,
    open_line: u32,
    lines: Vec<(u32, String)>,
}

impl OpenFence {
    fn finish(self) -> RustBlock {
        let start_line = self
            .lines
            .first()
            .map(|(line, _)| *line)
            .unwrap_or(self.open_line);
        RustBlock {
            start_line,
            lines: self.lines,
        }
    }
}

struct FenceOpen {
    ch: u8,
    len: usize,
    lang: String,
}

fn opens(line: &str) -> Option<FenceOpen> {
    let trimmed = line.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    let ch = bytes[0];
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = bytes.iter().take_while(|byte| **byte == ch).count();
    if len < 3 {
        return None;
    }
    let rest = trimmed[len..].trim();
    if ch == b'`' && rest.contains('`') {
        return None;
    }
    let lang = rest.split_whitespace().next().unwrap_or("").to_string();
    Some(FenceOpen { ch, len, lang })
}

fn closes(line: &str, ch: u8, min_len: usize) -> bool {
    let trimmed = line.trim();
    let bytes = trimmed.as_bytes();
    bytes.len() >= min_len && bytes.iter().all(|byte| *byte == ch)
}

fn is_rust_lang(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("rust") || lang.eq_ignore_ascii_case("rs")
}

/// Validate the same transformed Rust declarations used by executable stubs.
/// This checks bounded syntax, not type resolution or successful compilation.
pub(crate) fn stub_syntax(code: &str) -> Result<(), String> {
    if code.len() > 32 * 1024 {
        return Err("Rust contract exceeds the stub-syntax byte budget".into());
    }
    // Count raw punctuation conservatively, including comments and literals.
    // The extraction lexer skips those and treats numeric dot-runs as one token;
    // neither behavior is a safe admission bound for syn's recursive AST.
    let mut complexity = code
        .bytes()
        .filter(|b| b.is_ascii_punctuation() && *b != b'_')
        .count();
    if complexity > 32 {
        return Err("Rust contract expression/type complexity exceeds the stub-syntax budget; split the task".into());
    }
    let tokens = tokenize(code);
    if tokens.len() > 2048 {
        return Err("Rust contract exceeds the stub-syntax token budget; split the task".into());
    }
    let mut depth = 0usize;
    for token in tokens {
        match token.kind {
            Kind::LBrace | Kind::LParen | Kind::LBracket => {
                depth += 1;
                if depth > 64 {
                    return Err("Rust contract nesting exceeds the stub-syntax budget".into());
                }
            }
            Kind::RBrace | Kind::RParen | Kind::RBracket => depth = depth.saturating_sub(1),
            Kind::Ident
                if code.get(token.start..token.end).is_some_and(|s| {
                    matches!(
                        s,
                        "return"
                            | "yield"
                            | "break"
                            | "dyn"
                            | "impl"
                            | "for"
                            | "async"
                            | "move"
                            | "const"
                            | "unsafe"
                            | "try"
                    )
                }) =>
            {
                complexity += 1
            }
            _ => {}
        }
        if complexity > 32 {
            return Err("Rust contract expression/type complexity exceeds the stub-syntax budget; split the task".into());
        }
    }
    let lines = code
        .lines()
        .enumerate()
        .map(|(i, line)| (i as u32 + 1, line.to_string()))
        .collect::<Vec<_>>();
    let source = compile_block(&lines)
        .into_iter()
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n");
    syn::parse_file(&source).map(|_|()).map_err(|e|format!("Rust contract cannot form a syntactic stub: {e}. Complete function prototypes with ';' and preserve the approved signature"))
}

/// Make one block's lines compilable.
///
/// Line-based, with brace depth: no Rust parser. A `fn` signature (the `;` that
/// ends it, including multi-line signatures) gets `{ todo!() }` unless it sits
/// directly in a trait or `extern` block. `use` lines of crates other than
/// `std`, `core`, `alloc`, `crate`, `self` and `super` are dropped, and those
/// lines are not recorded.
fn compile_block(block_lines: &[(u32, String)]) -> Vec<(u32, String)> {
    if block_lines.is_empty() {
        return Vec::new();
    }
    let mut joined = String::new();
    let mut starts = Vec::with_capacity(block_lines.len());
    for (index, (_, text)) in block_lines.iter().enumerate() {
        starts.push(joined.len());
        joined.push_str(text);
        if index + 1 != block_lines.len() {
            joined.push('\n');
        }
    }
    let tokens = tokenize(&joined);
    let edits = edits_for(&joined, &tokens, &starts);
    apply_edits(block_lines, &starts, &edits)
}

struct Edits {
    drop_lines: BTreeSet<usize>,
    semis: Vec<usize>,
}

fn apply_edits(
    block_lines: &[(u32, String)],
    starts: &[usize],
    edits: &Edits,
) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for (index, (doc_line, text)) in block_lines.iter().enumerate() {
        if edits.drop_lines.contains(&index) {
            continue;
        }
        let start = starts[index];
        let mut locals = Vec::new();
        for &semi in &edits.semis {
            if semi >= start && semi < start + text.len() {
                locals.push(semi - start);
            }
        }
        locals.sort_unstable();
        let mut owned = text.clone();
        for local in locals.into_iter().rev() {
            let end = local + 1;
            if owned.as_bytes().get(local) == Some(&b';') {
                owned.replace_range(local..end, " { todo!() }");
            }
        }
        out.push((*doc_line, owned));
    }
    out
}

fn edits_for(src: &str, tokens: &[Tok], starts: &[usize]) -> Edits {
    let mut scan = Scan {
        src,
        tokens,
        starts,
        index: 0,
        paren: 0,
        bracket: 0,
        brace: 0,
        trait_depths: Vec::new(),
        extern_depths: Vec::new(),
        at_item: true,
        expect_trait_brace: false,
        after_extern: false,
        item_start: None,
        semis: Vec::new(),
        drop_lines: BTreeSet::new(),
    };
    scan.walk();
    Edits {
        drop_lines: scan.drop_lines,
        semis: scan.semis,
    }
}

struct Scan<'a> {
    src: &'a str,
    tokens: &'a [Tok],
    starts: &'a [usize],
    index: usize,
    paren: i32,
    bracket: i32,
    brace: i32,
    trait_depths: Vec<i32>,
    extern_depths: Vec<i32>,
    at_item: bool,
    expect_trait_brace: bool,
    after_extern: bool,
    item_start: Option<usize>,
    semis: Vec<usize>,
    drop_lines: BTreeSet<usize>,
}

impl Scan<'_> {
    fn walk(&mut self) {
        while self.index < self.tokens.len() {
            if self.at_item_pos() && self.tokens[self.index].kind == Kind::Hash {
                self.note_item_start(self.tokens[self.index].start);
                self.index = skip_attribute(self.tokens, self.index);
                continue;
            }
            let tok = &self.tokens[self.index];
            match tok.kind {
                Kind::Ident if self.at_item_pos() => self.on_item_ident(),
                Kind::LParen => {
                    self.paren += 1;
                    self.at_item = false;
                    self.index += 1;
                }
                Kind::RParen => {
                    self.paren -= 1;
                    self.index += 1;
                }
                Kind::LBracket => {
                    self.bracket += 1;
                    self.at_item = false;
                    self.index += 1;
                }
                Kind::RBracket => {
                    self.bracket -= 1;
                    self.index += 1;
                }
                Kind::LBrace => self.on_lbrace(),
                Kind::RBrace => self.on_rbrace(),
                Kind::Semi if self.paren == 0 && self.bracket == 0 => {
                    self.at_item = true;
                    self.item_start = None;
                    self.expect_trait_brace = false;
                    self.after_extern = false;
                    self.index += 1;
                }
                _ => {
                    if self.at_item_pos() {
                        self.after_extern = false;
                        self.at_item = false;
                    }
                    self.index += 1;
                }
            }
        }
    }

    fn at_item_pos(&self) -> bool {
        self.at_item && self.paren == 0 && self.bracket == 0
    }

    fn note_item_start(&mut self, byte: usize) {
        if self.item_start.is_none() {
            self.item_start = Some(byte);
        }
    }

    fn on_item_ident(&mut self) {
        let tok = &self.tokens[self.index];
        let text = &self.src[tok.start..tok.end];
        self.note_item_start(tok.start);
        match text {
            "pub" => self.index = skip_pub(self.tokens, self.index),
            "async" | "unsafe" | "const" => {
                self.after_extern = false;
                self.index += 1;
            }
            "extern" => {
                self.after_extern = true;
                self.index += 1;
            }
            "trait" => {
                self.expect_trait_brace = true;
                self.after_extern = false;
                self.at_item = false;
                self.index += 1;
            }
            "fn" => self.on_fn(),
            "use" => self.on_use(),
            _ => {
                self.after_extern = false;
                self.at_item = false;
                self.index += 1;
            }
        }
    }

    fn on_fn(&mut self) {
        let keep_semi =
            self.trait_depths.contains(&self.brace) || self.extern_depths.contains(&self.brace);
        self.after_extern = false;
        self.at_item = false;
        let base_brace = self.brace;
        let base_paren = self.paren;
        let base_bracket = self.bracket;
        self.index += 1;
        while self.index < self.tokens.len() {
            let kind = self.tokens[self.index].kind;
            let at_base = self.paren == base_paren
                && self.bracket == base_bracket
                && self.brace == base_brace;
            match kind {
                Kind::LParen => self.paren += 1,
                Kind::RParen => self.paren -= 1,
                Kind::LBracket => self.bracket += 1,
                Kind::RBracket => self.bracket -= 1,
                Kind::LBrace if at_base => {
                    self.item_start = None;
                    return;
                }
                Kind::LBrace => self.brace += 1,
                Kind::RBrace => self.brace -= 1,
                Kind::Semi if at_base => {
                    if !keep_semi {
                        self.semis.push(self.tokens[self.index].start);
                    }
                    self.index += 1;
                    self.at_item = true;
                    self.item_start = None;
                    return;
                }
                _ => {}
            }
            self.index += 1;
        }
    }

    fn on_use(&mut self) {
        let use_index = self.index;
        self.after_extern = false;
        self.at_item = false;
        let external = self.use_is_external(use_index + 1);
        let base_brace = self.brace;
        let base_paren = self.paren;
        self.index += 1;
        while self.index < self.tokens.len() {
            let kind = self.tokens[self.index].kind;
            match kind {
                Kind::LParen => self.paren += 1,
                Kind::RParen => self.paren -= 1,
                Kind::LBrace => self.brace += 1,
                Kind::RBrace => self.brace -= 1,
                Kind::Semi if self.paren == base_paren && self.brace == base_brace => {
                    if external {
                        self.drop_use(
                            self.item_start.unwrap_or(self.tokens[use_index].start),
                            self.tokens[self.index].start,
                        );
                    }
                    self.index += 1;
                    self.at_item = true;
                    self.item_start = None;
                    return;
                }
                _ => {}
            }
            self.index += 1;
        }
    }

    fn use_is_external(&self, mut index: usize) -> bool {
        if index < self.tokens.len() && self.tokens[index].kind == Kind::ColonColon {
            index += 1;
        }
        let Some(tok) = self.tokens.get(index) else {
            return false;
        };
        if tok.kind != Kind::Ident {
            return false;
        }
        let name = &self.src[tok.start..tok.end];
        !matches!(name, "std" | "core" | "alloc" | "crate" | "self" | "super")
    }

    fn drop_use(&mut self, item_byte: usize, semi_byte: usize) {
        let start_line = line_index(self.starts, item_byte);
        let end_line = line_index(self.starts, semi_byte);
        let prefix_clear = self.starts.get(start_line).is_some_and(|start| {
            let local = item_byte.saturating_sub(*start);
            self.line_text(start_line).is_some_and(|text| {
                text.get(..local)
                    .is_some_and(|prefix| prefix.trim().is_empty())
            })
        });
        let suffix_clear = self.starts.get(end_line).is_some_and(|start| {
            let local = semi_byte.saturating_sub(*start).saturating_add(1);
            self.line_text(end_line).is_some_and(|text| {
                text.get(local..)
                    .is_some_and(|suffix| suffix.trim().is_empty())
            })
        });
        if prefix_clear && suffix_clear {
            for line in start_line..=end_line {
                self.drop_lines.insert(line);
            }
        }
    }

    fn line_text(&self, index: usize) -> Option<&str> {
        let start = *self.starts.get(index)?;
        let end = match self.starts.get(index + 1) {
            Some(next) => next.saturating_sub(1),
            None => self.src.len(),
        };
        self.src.get(start..end.max(start))
    }

    fn on_lbrace(&mut self) {
        self.brace += 1;
        if self.paren == 0 && self.bracket == 0 {
            if self.expect_trait_brace {
                self.trait_depths.push(self.brace);
                self.expect_trait_brace = false;
            } else if self.after_extern {
                self.extern_depths.push(self.brace);
            }
            self.after_extern = false;
            self.at_item = true;
            self.item_start = None;
        }
        self.index += 1;
    }

    fn on_rbrace(&mut self) {
        if self.trait_depths.last() == Some(&self.brace) {
            self.trait_depths.pop();
        }
        if self.extern_depths.last() == Some(&self.brace) {
            self.extern_depths.pop();
        }
        self.brace -= 1;
        if self.paren == 0 && self.bracket == 0 {
            self.at_item = true;
            self.item_start = None;
        }
        self.index += 1;
    }
}

fn skip_pub(tokens: &[Tok], index: usize) -> usize {
    let next = index + 1;
    if tokens.get(next).is_some_and(|tok| tok.kind == Kind::LParen) {
        return skip_balanced(tokens, next, Kind::LParen, Kind::RParen);
    }
    next
}

fn skip_attribute(tokens: &[Tok], index: usize) -> usize {
    let mut next = index + 1;
    if tokens.get(next).is_some_and(|tok| tok.kind == Kind::Bang) {
        next += 1;
    }
    if tokens
        .get(next)
        .is_some_and(|tok| tok.kind == Kind::LBracket)
    {
        return skip_balanced(tokens, next, Kind::LBracket, Kind::RBracket);
    }
    next
}

fn skip_balanced(tokens: &[Tok], index: usize, open: Kind, close: Kind) -> usize {
    let mut depth = 0i32;
    let mut cursor = index;
    while cursor < tokens.len() {
        let kind = tokens[cursor].kind;
        if kind == open {
            depth += 1;
        } else if kind == close {
            depth -= 1;
            if depth == 0 {
                return cursor + 1;
            }
        }
        cursor += 1;
    }
    cursor
}

fn line_index(starts: &[usize], offset: usize) -> usize {
    starts
        .partition_point(|&start| start <= offset)
        .saturating_sub(1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ident,
    Semi,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Hash,
    Bang,
    ColonColon,
    Other,
}

struct Tok {
    kind: Kind,
    start: usize,
    end: usize,
}

fn tokenize(src: &str) -> Vec<Tok> {
    let bytes = src.as_bytes();
    let mut index = 0;
    let mut out = Vec::new();
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            index = skip_block_comment(bytes, index);
            continue;
        }
        if byte == b'b' && byte_string_at(bytes, index) {
            index = skip_byte_string(bytes, index);
            continue;
        }
        if byte == b'r' && raw_string_at(bytes, index) {
            index = skip_raw_string(bytes, index);
            continue;
        }
        if byte == b'"' {
            index = skip_string(bytes, index);
            continue;
        }
        if byte == b'\'' {
            index = skip_char_or_lifetime(bytes, index);
            continue;
        }
        if byte.is_ascii_digit() {
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric()
                    || bytes[index] == b'_'
                    || bytes[index] == b'.')
            {
                index += 1;
            }
            continue;
        }
        if is_ident_byte(byte) {
            let start = index;
            index += 1;
            while index < bytes.len() && is_ident_byte(bytes[index]) {
                index += 1;
            }
            out.push(Tok {
                kind: Kind::Ident,
                start,
                end: index,
            });
            continue;
        }
        let kind = match byte {
            b';' => Kind::Semi,
            b'{' => Kind::LBrace,
            b'}' => Kind::RBrace,
            b'(' => Kind::LParen,
            b')' => Kind::RParen,
            b'[' => Kind::LBracket,
            b']' => Kind::RBracket,
            b'#' => Kind::Hash,
            b'!' => Kind::Bang,
            b':' if bytes.get(index + 1) == Some(&b':') => {
                out.push(Tok {
                    kind: Kind::ColonColon,
                    start: index,
                    end: index + 2,
                });
                index += 2;
                continue;
            }
            _ => Kind::Other,
        };
        out.push(Tok {
            kind,
            start: index,
            end: index + 1,
        });
        index += 1;
    }
    out
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn skip_block_comment(bytes: &[u8], mut index: usize) -> usize {
    index += 2;
    let mut depth = 1i32;
    while index + 1 < bytes.len() && depth > 0 {
        if bytes[index] == b'/' && bytes[index + 1] == b'*' {
            depth += 1;
            index += 2;
        } else if bytes[index] == b'*' && bytes[index + 1] == b'/' {
            depth -= 1;
            index += 2;
        } else {
            index += 1;
        }
    }
    index
}

fn skip_string(bytes: &[u8], mut index: usize) -> usize {
    index += 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index = index.saturating_add(2).min(bytes.len()),
            b'"' => return index + 1,
            b'\n' => return index,
            _ => index += 1,
        }
    }
    index
}

fn raw_string_at(bytes: &[u8], index: usize) -> bool {
    let mut cursor = index + 1;
    while bytes.get(cursor) == Some(&b'#') {
        cursor += 1;
    }
    bytes.get(cursor) == Some(&b'"')
}

fn byte_string_at(bytes: &[u8], index: usize) -> bool {
    match bytes.get(index + 1) {
        Some(b'"') => true,
        Some(b'r') => raw_string_at(bytes, index + 1),
        _ => false,
    }
}

fn skip_byte_string(bytes: &[u8], index: usize) -> usize {
    if bytes.get(index + 1) == Some(&b'"') {
        return skip_string(bytes, index + 1);
    }
    skip_raw_string(bytes, index + 1)
}

fn hashes_follow(bytes: &[u8], start: usize, hashes: usize) -> bool {
    bytes
        .get(start..start + hashes)
        .is_some_and(|slice| slice.iter().all(|byte| *byte == b'#'))
}

fn skip_raw_string(bytes: &[u8], index: usize) -> usize {
    let mut cursor = index + 1;
    let mut hashes = 0usize;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'"') {
        return index + 1;
    }
    cursor += 1;
    while cursor < bytes.len() {
        if bytes[cursor] == b'"' && hashes_follow(bytes, cursor + 1, hashes) {
            return cursor + 1 + hashes;
        }
        cursor += 1;
    }
    cursor
}

fn skip_char_or_lifetime(bytes: &[u8], index: usize) -> usize {
    let Some(next) = bytes.get(index + 1).copied() else {
        return index + 1;
    };
    if is_ident_byte(next) {
        let mut cursor = index + 2;
        while cursor < bytes.len() && is_ident_byte(bytes[cursor]) {
            cursor += 1;
        }
        return cursor;
    }
    let mut cursor = index + 1;
    if bytes.get(cursor) == Some(&b'\\') {
        cursor = cursor.saturating_add(2).min(bytes.len());
    } else if cursor < bytes.len() {
        cursor += 1;
    }
    if bytes.get(cursor) == Some(&b'\'') {
        cursor += 1;
    }
    cursor
}

fn quoted(message: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = message;
    while let Some(start) = rest.find('`') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('`') else {
            break;
        };
        out.push(&rest[..end]);
        rest = &rest[end + 1..];
    }
    out
}

fn classify_e0425(message: &str, missing: &mut Missing) {
    if message.contains("cannot find trait") {
        push_name(&mut missing.traits, first_quoted_ident(message));
        return;
    }
    if is_type_lookup(message) {
        push_name(&mut missing.types, first_quoted_ident(message));
        return;
    }
    for quoted in quoted(message) {
        if quoted.contains("::") {
            push_name(&mut missing.types, path_ident(quoted, true));
        }
    }
}

fn is_type_lookup(message: &str) -> bool {
    [
        "cannot find type",
        "cannot find struct",
        "cannot find union",
        "cannot find variant",
        "cannot find module",
        "cannot find crate",
    ]
    .iter()
    .any(|marker| message.contains(marker))
}

fn first_quoted_ident(message: &str) -> Option<&str> {
    let first = quoted(message).into_iter().next()?;
    path_ident(first, true)
}

/// `last` selects the final path segment (`DateTime` in `chrono::DateTime`);
/// otherwise the first (`chrono`).
fn path_ident(path: &str, last: bool) -> Option<&str> {
    let segment = if last {
        path.rsplit("::").next()?
    } else {
        path.split("::").next()?
    };
    let segment = segment.trim().strip_prefix("r#").unwrap_or(segment.trim());
    let end = segment
        .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .unwrap_or(segment.len());
    let name = &segment[..end];
    is_stub_name(name).then_some(name)
}

fn import_idents(path: &str) -> Vec<&str> {
    let mut names = Vec::new();
    if let Some(first) = path_ident(path, false) {
        names.push(first);
    }
    if let Some(last) = path_ident(path, true)
        && !names.contains(&last)
    {
        names.push(last);
    }
    names
}

fn push_name(out: &mut Vec<String>, name: Option<&str>) {
    let Some(name) = name else {
        return;
    };
    if is_stub_name(name) && !out.iter().any(|have| have == name) {
        out.push(name.to_string());
    }
}

fn is_stub_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() && first != '_' {
        return false;
    }
    if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return false;
    }
    !matches!(
        name,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "std"
            | "core"
            | "alloc"
    )
}

fn used_with_generics(name: &str, source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut rest = source;
    while let Some(index) = rest.find(name) {
        let absolute = source.len() - rest.len() + index;
        let before_ok = absolute == 0 || !is_ident_byte(bytes[absolute - 1]);
        let after = absolute + name.len();
        let after_ok = after >= bytes.len() || !is_ident_byte(bytes[after]);
        if before_ok && after_ok && opens_generics(source.get(after..).unwrap_or("")) {
            return true;
        }
        rest = &rest[index + name.len()..];
    }
    false
}

fn opens_generics(rest: &str) -> bool {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("::").map(str::trim_start).unwrap_or(rest);
    let Some(after) = rest.strip_prefix('<') else {
        return false;
    };
    !after.starts_with('=')
}

fn unseen(missing: &Missing, stubbed: &[String]) -> Missing {
    let mut fresh = Missing::default();
    for name in &missing.traits {
        if accept_new(name, stubbed, &fresh) {
            fresh.traits.push(name.clone());
        }
    }
    for name in &missing.types {
        if fresh.traits.iter().any(|trait_name| trait_name == name) {
            continue;
        }
        if accept_new(name, stubbed, &fresh) {
            fresh.types.push(name.clone());
        }
    }
    fresh
}

fn accept_new(name: &str, stubbed: &[String], fresh: &Missing) -> bool {
    is_stub_name(name)
        && !stubbed.iter().any(|have| have == name)
        && !fresh.types.iter().any(|have| have == name)
        && !fresh.traits.iter().any(|have| have == name)
}

struct CargoError {
    code: String,
    message: String,
    file: String,
    line: u32,
}

fn cargo_errors(stdout: &str) -> Vec<CargoError> {
    let mut out = Vec::new();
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
        let Some(code) = message
            .code
            .and_then(|code| code.code)
            .filter(|code| !code.is_empty())
        else {
            continue;
        };
        let span = message
            .spans
            .iter()
            .find(|span| span.is_primary && is_lib(&span.file_name))
            .or_else(|| message.spans.iter().find(|span| is_lib(&span.file_name)));
        let (file, line_no) = span
            .map(|span| (span.file_name.clone(), span.line_start))
            .unwrap_or_default();
        out.push(CargoError {
            code,
            message: message.message,
            file,
            line: line_no,
        });
    }
    out
}

fn is_lib(file: &str) -> bool {
    file == "src/lib.rs" || file.ends_with("/src/lib.rs") || file.ends_with("\\src\\lib.rs")
}

fn map_problems(extracted: &Extracted, stdout: &str) -> Vec<CheckProblem> {
    let mut problems = Vec::new();
    for err in cargo_errors(stdout) {
        let Some((doc, line)) = locate(extracted, &err) else {
            continue;
        };
        let problem = CheckProblem {
            doc,
            line,
            message: one_line(&err.code, &err.message),
        };
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    }
    problems
}

fn locate(extracted: &Extracted, err: &CargoError) -> Option<(String, u32)> {
    if !is_lib(&err.file) || err.line == 0 {
        return None;
    }
    let (doc, line) = extracted
        .lines
        .get(usize::try_from(err.line).ok()?.checked_sub(1)?)?;
    if doc.is_empty() || *line == 0 {
        return None;
    }
    // Marker comments are not contract text. Errors on them are not reported.
    let source_line = extracted
        .source
        .lines()
        .nth(usize::try_from(err.line).ok()?.saturating_sub(1))?;
    if source_line.starts_with("// ") {
        return None;
    }
    Some((doc.clone(), *line))
}

fn one_line(code: &str, message: &str) -> String {
    let message = message.lines().next().unwrap_or("").trim();
    if code.is_empty() {
        message.to_string()
    } else if message.is_empty() {
        code.to_string()
    } else {
        format!("{code} {message}")
    }
}

fn prepare_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut children = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        children.push(entry?.path());
    }
    for path in children {
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
    }
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(dir.join("Cargo.toml"), CARGO_TOML)?;
    Ok(())
}

fn cargo_missing(result: &StepResult) -> bool {
    if result.ending == Ending::FailedToStart || result.exit_code == Some(127) {
        return true;
    }
    let stderr = result.stderr.to_ascii_lowercase();
    stderr.contains("cargo: command not found") || stderr.contains("cargo: not found")
}

fn compile_summary(blocks: usize, stubs: usize) -> String {
    let block = if blocks == 1 {
        "code block compiles"
    } else {
        "code blocks compile"
    };
    let stub = if stubs == 1 {
        "stub type"
    } else {
        "stub types"
    };
    format!("{blocks} {block} ({stubs} {stub})")
}

fn failure_summary(problems: &[CheckProblem]) -> String {
    let errors = problems.len();
    let mut docs: Vec<&str> = problems
        .iter()
        .map(|problem| problem.doc.as_str())
        .collect();
    docs.sort_unstable();
    docs.dedup();
    let error = if errors == 1 { "error" } else { "errors" };
    let document = if docs.len() == 1 {
        "document"
    } else {
        "documents"
    };
    format!("{errors} {error} in {} {document}", docs.len())
}

fn fallback_summary(stdout: &str, stderr: &str) -> String {
    if let Some(err) = cargo_errors(stdout).into_iter().next() {
        return one_line(&err.code, &err.message);
    }
    if let Some(line) = stderr.lines().find(|line| !line.trim().is_empty()) {
        return line.to_string();
    }
    "cargo check failed".to_string()
}

fn skipped(summary: &str) -> ContractCheck {
    ContractCheck {
        status: CheckStatus::Skipped,
        summary: summary.to_string(),
        problems: Vec::new(),
        stubbed: Vec::new(),
    }
}

fn failed(
    summary: impl Into<String>,
    problems: Vec<CheckProblem>,
    stubbed: Vec<String>,
) -> ContractCheck {
    ContractCheck {
        status: CheckStatus::Failed,
        summary: summary.into(),
        problems,
        stubbed,
    }
}

#[derive(Deserialize)]
struct CargoEnvelope {
    reason: String,
    #[serde(default)]
    message: Option<CargoMessage>,
}

#[derive(Deserialize)]
struct CargoMessage {
    #[serde(default)]
    message: String,
    #[serde(default)]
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
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    line_start: u32,
    #[serde(default)]
    is_primary: bool,
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn recursive_syntax_is_refused_before_entering_the_parser() {
        const NAME: &str =
            "contracts_check::tests::recursive_syntax_is_refused_before_entering_the_parser";
        if std::env::var("QBOOT_STUB_SYNTAX_CHILD").as_deref() == Ok("1") {
            std::thread::Builder::new()
                .stack_size(2 * 1024 * 1024)
                .spawn(|| {
                    for code in [
                        format!("pub type T = {}i32;", "&".repeat(16)),
                        format!("pub type T = {}i32{};", "Box<".repeat(15), ">".repeat(15)),
                        format!("pub type T = {}();", "fn()->".repeat(5)),
                        format!("pub fn f() {{ a{}; }}", ".0".repeat(20)),
                    ] {
                        assert!(
                            super::stub_syntax(&code).is_ok(),
                            "bounded syntax remains admissible"
                        );
                    }
                    for operator in [
                        "=", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "<<=", ">>=",
                    ] {
                        let code = format!(
                            "pub fn f() {{ {}0; }}",
                            format!("a {operator} ").repeat(256)
                        );
                        let error = super::stub_syntax(&code)
                            .expect_err("recursive syntax must be refused");
                        assert!(error.contains("complexity"), "{operator}: {error}");
                    }
                    for code in [
                        format!("pub fn f() {{ a{}; }}", ".0".repeat(15000)),
                        format!("pub fn f() {{ 0{}; }}", ".0".repeat(15000)),
                        format!("pub type T = {}();", "fn()->".repeat(64)),
                        format!("pub type T = {}i32;", "&".repeat(64)),
                        format!("pub type T = {}i32;", "*const ".repeat(64)),
                        format!("pub type T = {}i32{};", "Box<".repeat(48), ">".repeat(48)),
                        format!(
                            "pub type T = {}i32{};",
                            "dyn Trait<Assoc=".repeat(48),
                            ">".repeat(48)
                        ),
                    ] {
                        let error =
                            super::stub_syntax(&code).expect_err("recursive types must be refused");
                        assert!(error.contains("complexity"), "{error}");
                    }
                })
                .unwrap()
                .join()
                .unwrap();
            return;
        }
        // Isolate a parser regression: an abort must fail this test, rather than
        // kill the entire suite. The ordinary runner bounds output/time/processes.
        let executable = std::env::current_exe().unwrap();
        let quoted = executable.to_str().unwrap().replace('\'', "'\\''");
        let dir = tempfile::tempdir().unwrap();
        let result = crate::runner::process::run(
            &format!(
                "ulimit -c 0; QBOOT_STUB_SYNTAX_CHILD=1 exec '{quoted}' --exact {NAME} --nocapture"
            ),
            dir.path(),
            std::time::Duration::from_secs(10),
            &tokio_util::sync::CancellationToken::new(),
            &mut |_, _| {},
        );
        assert!(result.passed(), "{result:?}");
    }

    #[test]
    fn task_stub_syntax_preserves_unknown_types_and_rejects_incomplete_or_excessive_input() {
        for code in [
            "pub fn load(input: DomainInput) -> Result<DomainOutput, DomainError>;",
            "pub fn typed<'a>(value: &'a str) -> Option<&'a str>;",
        ] {
            assert!(super::stub_syntax(code).is_ok(), "{code}");
        }
        for code in [
            "pub fn f() -> bool",
            "pub fn f() -> bool // a comment with a fake ;",
            "pub fn f( -> bool;",
        ] {
            assert!(super::stub_syntax(code).is_err(), "{code}");
        }
        let nested = format!("pub fn f() {{ {}0{} }}", "(".repeat(100), ")".repeat(100));
        assert!(super::stub_syntax(&nested).is_err());
        let prefix = format!("pub fn f() -> {}i32;", "&".repeat(200));
        assert!(super::stub_syntax(&prefix).is_err());
        assert!(super::stub_syntax(&"x".repeat(32 * 1024 + 1)).is_err());
    }
    use super::*;
    use pretty_assertions::assert_eq;

    const ORDER: &str = r#"<!-- qboot:doc layer=contracts version=1 form=entity -->
# Order

## Fields

```rust
pub struct Order {
    pub id: OrderId,
}
```
Traces: [R-ORD-001]

```toml
[package]
name = "ignored"
```
Traces: [R-ORD-001]

## Lifecycle

```rs
pub enum Status {
    Open,
    Closed,
}
```
Traces: [R-ORD-002]
"#;

    const ORDERS: &str = r#"<!-- qboot:doc layer=contracts version=1 form=module -->
# Orders

## Signatures

```rust
use std::fmt::Display;
use chrono::DateTime;

pub trait Repository {
    fn x(&self) -> u32;
}

pub fn create(o: Order) -> Result<OrderId, OrderError>;

pub fn created_at(
    o: Order,
) -> DateTime<Utc>;
```
Traces: [R-ORD-003]
"#;

    const EXPECTED_SOURCE: &str = r#"#![allow(dead_code, unused, clippy::all)]
// docs/contracts/order.md:7
pub struct Order {
    pub id: OrderId,
}
// docs/contracts/order.md:22
pub enum Status {
    Open,
    Closed,
}
// docs/contracts/orders.md:7
use std::fmt::Display;

pub trait Repository {
    fn x(&self) -> u32;
}

pub fn create(o: Order) -> Result<OrderId, OrderError> { todo!() }

pub fn created_at(
    o: Order,
) -> DateTime<Utc> { todo!() }
"#;

    #[test]
    fn extract_rewrites_signatures_and_maps_lines() {
        let docs = vec![
            ("docs/contracts/order.md".to_string(), ORDER.to_string()),
            ("docs/contracts/orders.md".to_string(), ORDERS.to_string()),
        ];
        let extracted = extract(&docs);
        assert_eq!(extracted.blocks, 3);
        assert_eq!(extracted.source, EXPECTED_SOURCE);
        assert_eq!(extracted.source.lines().count(), extracted.lines.len());
        assert!(!extracted.source.contains("chrono"));
        assert!(!extracted.source.contains("ignored"));
        assert!(extracted.source.contains("fn x(&self) -> u32;"));
        assert!(
            !extracted
                .source
                .lines()
                .find(|line| line.contains("fn x("))
                .unwrap()
                .contains("todo!")
        );
        assert!(extracted.source.contains("{ todo!() }"));

        let order = "docs/contracts/order.md";
        let orders = "docs/contracts/orders.md";
        let expected_lines = vec![
            (String::new(), 0),
            (order.to_string(), 7),
            (order.to_string(), 7),
            (order.to_string(), 8),
            (order.to_string(), 9),
            (order.to_string(), 22),
            (order.to_string(), 22),
            (order.to_string(), 23),
            (order.to_string(), 24),
            (order.to_string(), 25),
            (orders.to_string(), 7),
            (orders.to_string(), 7),
            (orders.to_string(), 9),
            (orders.to_string(), 10),
            (orders.to_string(), 11),
            (orders.to_string(), 12),
            (orders.to_string(), 13),
            (orders.to_string(), 14),
            (orders.to_string(), 15),
            (orders.to_string(), 16),
            (orders.to_string(), 17),
            (orders.to_string(), 18),
        ];
        assert_eq!(extracted.lines, expected_lines);
    }

    #[test]
    fn missing_names_reads_cargo_json() {
        let stdout = concat!(
            r#"{"reason":"compiler-message","message":{"message":"cannot find type `OrderId` in this scope","code":{"code":"E0412"},"level":"error","spans":[{"file_name":"src/lib.rs","line_start":4,"is_primary":true}]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"cannot find trait `Repository` in this scope","code":{"code":"E0405"},"level":"error","spans":[{"file_name":"src/lib.rs","line_start":8,"is_primary":true}]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"failed to resolve: use of unresolved module or unlinked crate `chrono`","code":{"code":"E0433"},"level":"error","spans":[{"file_name":"src/lib.rs","line_start":2,"is_primary":true}]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"cannot find struct, variant or union type `Order` in this scope","code":{"code":"E0422"},"level":"error","spans":[]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"unresolved import `chrono::DateTime`","code":{"code":"E0432"},"level":"error","spans":[]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"cannot find value `helper` in this scope","code":{"code":"E0425"},"level":"error","spans":[]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"cannot find value `chrono::Utc` in this scope","code":{"code":"E0425"},"level":"error","spans":[]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"cannot find type `Widget` in this scope","code":{"code":"E0425"},"level":"error","spans":[]}}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"message":"unused import","code":{"code":"unused_imports"},"level":"warning","spans":[]}}"#,
            "\n",
        );
        let missing = missing_names(stdout);
        assert_eq!(
            missing.types,
            vec![
                "OrderId".to_string(),
                "chrono".to_string(),
                "Order".to_string(),
                "DateTime".to_string(),
                "Utc".to_string(),
                "Widget".to_string(),
            ]
        );
        assert_eq!(missing.traits, vec!["Repository".to_string()]);
    }

    #[test]
    fn stubs_plain_and_generic() {
        let missing = Missing {
            types: vec!["OrderId".to_string(), "DateTime".to_string()],
            traits: vec!["Repository".to_string()],
        };
        let source = "pub fn at(t: DateTime<Utc>) -> OrderId { todo!() }\n";
        assert_eq!(
            stubs(&missing, source),
            "pub struct OrderId;\npub struct DateTime<T>(std::marker::PhantomData<T>);\npub trait Repository {}\n"
        );
        assert_eq!(
            stubs(
                &Missing {
                    types: vec!["OrderId".to_string()],
                    traits: vec![],
                },
                "fn f() -> OrderId;"
            ),
            "pub struct OrderId;\n"
        );
    }

    fn cargo_available() -> bool {
        std::process::Command::new("cargo")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn run_check(docs: &[(String, String)]) -> ContractCheck {
        let dir = tempfile::tempdir().expect("tempdir");
        check(
            dir.path(),
            docs,
            Duration::from_secs(120),
            &CancellationToken::new(),
        )
    }

    #[test]
    fn check_stubs_undefined_types() {
        // cargo is on PATH in this environment; skip the compile if it is not.
        if !cargo_available() {
            return;
        }
        let docs = vec![(
            "docs/contracts/order.md".to_string(),
            "\
# Orders

## Signatures

```rust
pub fn create(o: Order) -> Result<OrderId, OrderError>;
pub fn at(t: DateTime<Utc>) -> OrderId;
```
Traces: [R-ORD-001]
"
            .to_string(),
        )];
        let report = run_check(&docs);
        assert_eq!(report.status, CheckStatus::Passed, "{report:?}");
        assert!(report.problems.is_empty(), "{report:?}");
        for name in ["OrderId", "DateTime", "Utc"] {
            assert!(
                report.stubbed.iter().any(|stub| stub == name),
                "{name} missing from {:?}",
                report.stubbed
            );
        }
        assert_eq!(report.summary, "1 code block compiles (5 stub types)");
    }

    #[test]
    fn check_reports_a_type_error_at_the_doc_line() {
        // cargo is on PATH in this environment; skip the compile if it is not.
        if !cargo_available() {
            return;
        }
        let markdown = "\
# Orders

## Signatures

```rust
fn f() -> u32 {
    \"x\"
}
```
Traces: [R-ORD-001]
";
        let string_line = markdown
            .lines()
            .position(|line| line.contains("\"x\""))
            .unwrap() as u32
            + 1;
        let docs = vec![("docs/contracts/order.md".to_string(), markdown.to_string())];
        let report = run_check(&docs);
        assert_eq!(report.status, CheckStatus::Failed, "{report:?}");
        assert_eq!(
            report.problems,
            vec![CheckProblem {
                doc: "docs/contracts/order.md".to_string(),
                line: string_line,
                message: "E0308 mismatched types".to_string(),
            }]
        );
        assert_eq!(report.summary, "1 error in 1 document");
        assert!(report.stubbed.is_empty(), "{report:?}");
    }

    #[test]
    fn check_skips_when_there_are_no_rust_blocks() {
        let docs = vec![(
            "docs/contracts/order.md".to_string(),
            "\
# Order

```toml
name = \"x\"
```
Traces: [R-ORD-001]
"
            .to_string(),
        )];
        let dir = tempfile::tempdir().expect("tempdir");
        let report = check(
            dir.path(),
            &docs,
            Duration::from_secs(5),
            &CancellationToken::new(),
        );
        assert_eq!(
            report,
            ContractCheck {
                status: CheckStatus::Skipped,
                summary: "no Rust code blocks".to_string(),
                problems: vec![],
                stubbed: vec![],
            }
        );
    }
}
