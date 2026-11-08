//! Deterministic checks for the Sprint 0 code experiment. Model output is always
//! applied in a current-file scratch workspace before any project code is accepted.
use crate::{
    planning::{self, TaskDoc},
    project::Project,
    runner::{process, workspace::Workspace},
    validators::SemanticIssue,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::Duration,
};
use tokio_util::sync::CancellationToken;

pub mod exact;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeFile {
    pub path: String,
    pub content: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    #[serde(default)]
    pub files: Vec<CodeFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<exact::FileEdit>,
    #[serde(default)]
    pub dispute: Option<Dispute>,
    #[serde(default)]
    pub summary: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dispute {
    pub test_name: String,
    pub spec_ref: String,
    pub reason: String,
    #[serde(default)]
    pub spec_excerpt: String,
    #[serde(default)]
    pub ruling: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TaskState {
    pub task: String,
    pub phase: String,
    pub red_first: bool,
    pub frozen_hashes: BTreeMap<String, String>,
    #[serde(default)]
    pub accepted_hashes: BTreeMap<String, String>,
    #[serde(default)]
    pub accepted_inputs: Option<crate::execution::TaskInputs>,
    pub test_names: Vec<String>,
    pub test_run: Option<String>,
    pub code_run: Option<String>,
    pub upheld_disputes: u32,
    #[serde(default)]
    pub rewrite_test: Option<String>,
    pub counterexamples: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub elapsed_ms: u64,
}
pub fn state_path(id: &str) -> String {
    format!(".qboot/code/{id}.toml")
}

pub fn accepted(project: &Project, state: &TaskState) -> bool {
    if state.phase != "accepted" {
        return false;
    }
    let Ok(plan) = crate::execution::plan::AcceptedPlan::sprint0(project) else {
        return false;
    };
    let Ok(task) = plan.task(&state.task) else {
        return false;
    };
    accepted_for(project, &task, state)
}

/// Reuse one freshly resolved plan within an operation; never persist this handle.
pub(crate) fn accepted_for(
    project: &Project,
    task: &crate::execution::plan::TaskRef<'_>,
    state: &TaskState,
) -> bool {
    state.phase == "accepted"
        && state.task == task.card().id
        && state
            .accepted_inputs
            .as_ref()
            .is_some_and(|w| w.matches_for(project, task))
        && state.red_first
        && !state.frozen_hashes.is_empty()
        && !state.accepted_hashes.is_empty()
        && state
            .frozen_hashes
            .iter()
            .chain(&state.accepted_hashes)
            .all(|(path, hash)| {
                crate::fsio::read_project(&project.root, path, 32 * 1024 * 1024)
                    .ok()
                    .flatten()
                    .is_some_and(|bytes| crate::hash::sha256_hex(&bytes) == *hash)
            })
}
pub fn load(project: &Project, id: &str) -> TaskState {
    let empty = || TaskState {
        task: id.into(),
        phase: "not_started".into(),
        ..TaskState::default()
    };
    match crate::fsio::read_project_text(&project.root, &state_path(id)) {
        Ok(Some(text)) => match toml::from_str::<TaskState>(&text) {
            Ok(state) if state.task == id => state,
            _ => TaskState {
                phase: "invalid_state".into(),
                ..empty()
            },
        },
        Ok(None) => empty(),
        Err(_) => TaskState {
            phase: "invalid_state".into(),
            ..empty()
        },
    }
}
pub fn test_file(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    path.split('/').any(|p| matches!(p, "tests" | "__tests__"))
        || name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
}

/// Code outputs cannot alias engine artifacts or ignored build/dependency trees,
/// including on case-insensitive filesystems. These paths have no code authority.
pub(crate) fn protected_output(path: &str) -> bool {
    path.eq_ignore_ascii_case(crate::project::CONFIG)
        || path.split('/').any(|part| {
            crate::project::IGNORED_DIRS
                .iter()
                .copied()
                .chain([
                    "docs",
                    "backlog",
                    "sprints",
                    ".pnpm-store",
                    ".venv",
                    "__pycache__",
                    ".pytest_cache",
                ])
                .any(|reserved| part.eq_ignore_ascii_case(reserved))
        })
}
pub fn issue(code: &str, path: impl Into<String>, message: impl Into<String>) -> SemanticIssue {
    SemanticIssue {
        code: code.into(),
        path: path.into(),
        message: message.into(),
    }
}

pub fn precheck(
    project: &Project,
    task: &TaskDoc,
    state: &TaskState,
    tests: bool,
    value: &Value,
) -> Vec<SemanticIssue> {
    precheck_rewrite(project, task, state, tests, value, None)
}

pub fn frozen(
    project: &Project,
    except_task: Option<&str>,
) -> Result<BTreeMap<String, String>, String> {
    // The mutable state index cannot erase freezes established by the approved
    // predecessor or accepted transitions. A rewrite may exclude only its own
    // task while the separately reviewed test revision is being published.
    let test_key =
        |path: &str| path.starts_with(crate::sprint0::TASKS) && path.ends_with(".md/tests");
    let except = except_task.map(|id| format!("{}/tests", crate::sprint0::task_path(id)));
    let mut required = BTreeMap::new();
    if let Some(plan) = project.state.review.get(crate::sprint0::PLAN) {
        let ledger =
            crate::review::load_ledger(&project.root, &plan.run_id).map_err(|e| e.to_string())?;
        if ledger.scope == crate::sprint0::proposal::SCOPE {
            let proposal = crate::sprint0::proposal::load(&project.root, &plan.run_id)
                .map_err(|e| e.to_string())?;
            crate::sprint0::proposal::approval(&project.root, &proposal)
                .map_err(|e| e.to_string())?;
            let original = crate::state::StateFile::parse(
                crate::project::STATE,
                &proposal.body.original_state,
            )
            .map_err(|e| e.to_string())?;
            let active = crate::sprint0::task_ids(project);
            let historical: BTreeMap<_, _> = proposal
                .body
                .context_metadata
                .iter()
                .filter(|(path, _)| {
                    path.strip_prefix(".qboot/code/")
                        .and_then(|p| p.strip_suffix(".toml"))
                        .is_some_and(|id| !active.iter().any(|t| t == id))
                })
                .map(|(p, h)| (p.clone(), h.clone()))
                .collect();
            crate::execution::publication::require_metadata(&project.root, &historical)
                .map_err(|e| e.to_string())?;
            required.extend(
                original
                    .review
                    .into_iter()
                    .filter(|(p, r)| {
                        test_key(p) && r.status == crate::review::ReviewStatus::Accepted
                    })
                    .map(|(p, r)| (p, r.run_id)),
            );
        }
        let history = crate::execution::History::load(&project.root, &plan.run_id)
            .map_err(|e| e.to_string())?;
        let mut budget = 64 * 1024 * 1024usize;
        for run in history.runs {
            let bytes = crate::fsio::read_project(
                &project.root,
                &crate::review::ledger_path(&run),
                budget.min(32 * 1024 * 1024),
            )
            .map_err(|e| e.to_string())?
            .ok_or("accepted execution ledger is missing")?;
            budget = budget.saturating_sub(bytes.len());
            let ledger: crate::review::Ledger =
                toml::from_str(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if ledger.run_id != run || ledger.status != crate::review::ReviewStatus::Accepted {
                return Err("accepted execution ledger changed".into());
            }
            if test_key(&ledger.artifact) {
                required.insert(ledger.artifact, run);
            }
        }
    }
    for (path, run) in required {
        if except.as_ref() == Some(&path) {
            continue;
        }
        if project
            .state
            .review
            .get(&path)
            .is_none_or(|r| r.status != crate::review::ReviewStatus::Accepted || r.run_id != run)
        {
            return Err(format!(
                "frozen-test review {path} changed or disappeared; restore the recorded review before continuing"
            ));
        }
    }
    let mut hashes = BTreeMap::new();
    for (artifact, record) in &project.state.review {
        if !artifact.starts_with(crate::sprint0::TASKS)
            || !artifact.ends_with("/tests")
            || record.status != crate::review::ReviewStatus::Accepted
        {
            continue;
        }
        if except_task
            .is_some_and(|id| artifact == &format!("{}/tests", crate::sprint0::task_path(id)))
        {
            continue;
        }
        let ledger =
            crate::review::load_ledger(&project.root, &record.run_id).map_err(|e| e.to_string())?;
        let id = artifact
            .strip_prefix(&format!("{}/", crate::sprint0::TASKS))
            .and_then(|p| p.strip_suffix(".md/tests"))
            .filter(|id| crate::planning::numbered(id, "TASK-"))
            .ok_or("invalid frozen-test review key")?;
        let state = load(project, id);
        if ledger.run_id != record.run_id
            || ledger.artifact != *artifact
            || ledger.kind != "code_change"
            || ledger.scope != format!("code:{id}:tests")
            || ledger.status != crate::review::ReviewStatus::Accepted
            || ledger.attempts.last().is_none_or(|a| !a.passed)
            || ledger.frozen_hashes.is_empty()
            || state.test_run.as_deref() != Some(record.run_id.as_str())
            || state.frozen_hashes != ledger.frozen_hashes
            || ledger.frozen_outputs.keys().ne(ledger.frozen_hashes.keys())
            || ledger.frozen_hashes.iter().any(|(p, h)| {
                ledger
                    .frozen_outputs
                    .get(p)
                    .is_none_or(|t| !t.starts_with(&format!("{h}:")))
            })
        {
            return Err(format!(
                "frozen-test ledger for {id} differs from its retained state or accepted output witness"
            ));
        }
        for (path, hash) in ledger.frozen_hashes {
            hashes.insert(path, hash);
        }
    }
    Ok(hashes)
}

/// Strip only the body/signature of a named Rust test. Everything outside it
/// must remain byte-for-byte identical during an auditor-authorized rewrite.
pub fn rewrite_only(before: &str, after: &str, name: &str) -> bool {
    fn erase(text: &str, name: &str) -> Option<String> {
        use syn::visit::Visit;
        struct Find<'a> {
            name: &'a str,
            ranges: Vec<std::ops::Range<usize>>,
        }
        impl<'ast> Visit<'ast> for Find<'_> {
            fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
                if node.sig.ident == self.name
                    && node.attrs.iter().any(|a| a.path().is_ident("test"))
                {
                    let open = node.block.brace_token.span.open().byte_range();
                    let close = node.block.brace_token.span.close().byte_range();
                    self.ranges.push(open.start..close.end);
                }
                syn::visit::visit_item_fn(self, node);
            }
        }
        let parsed = syn::parse_file(text).ok()?;
        let mut visitor = Find {
            name,
            ranges: Vec::new(),
        };
        visitor.visit_file(&parsed);
        let [range] = visitor.ranges.as_slice() else {
            return None;
        };
        Some(format!(
            "{}{{}}{}",
            text.get(..range.start)?,
            text.get(range.end..)?
        ))
    }
    before == after || matches!((erase(before,name),erase(after,name)),(Some(a),Some(b)) if a==b)
}

pub fn precheck_rewrite(
    project: &Project,
    task: &TaskDoc,
    state: &TaskState,
    tests: bool,
    value: &Value,
    rewrite: Option<&str>,
) -> Vec<SemanticIssue> {
    let schema = match exact::schema(task, tests) {
        Ok(schema) => schema,
        Err(e) => return vec![issue("code.exact_edit", &task.id, e)],
    };
    let mut errors = planning::artifacts::schema(schema, value);
    let Ok(change) = serde_json::from_value::<Change>(value.clone()) else {
        return errors;
    };
    if change.dispute.is_some() {
        errors.push(issue(
            if tests || state.frozen_hashes.is_empty() {
                "code.invalid_dispute"
            } else {
                "code.dispute"
            },
            &task.id,
            "the repairer disputed a frozen test",
        ));
        return errors;
    }
    let files = match exact::resolve(project, task, &change) {
        Ok(files) => files,
        Err(e) => {
            errors.push(issue("code.exact_edit", &task.id, e));
            return errors;
        }
    };
    if tests && !change.edits.is_empty() {
        errors.push(issue(
            "code.exact_edit",
            &task.id,
            "test changes require complete files, never implementation edit scopes",
        ));
    }
    let allowed: BTreeSet<_> = task
        .files
        .iter()
        .map(|p| p.strip_prefix("new:").unwrap_or(p).to_string())
        .collect();
    let mut frozen = match frozen(project, rewrite.map(|_| task.id.as_str())) {
        Ok(hashes) => hashes,
        Err(e) => {
            errors.push(issue("code.frozen_input", &task.id, e));
            BTreeMap::new()
        }
    };
    frozen.extend(state.frozen_hashes.clone());
    let mut seen = BTreeSet::new();
    for file in &files {
        if let Err(message) = planning::gates::writable_target(project, &file.path) {
            errors.push(issue("code.target", &file.path, message));
        }
        if !seen.insert(file.path.clone()) {
            errors.push(issue("code.path", &file.path, "duplicate file"));
        }
        let protected = protected_output(&file.path);
        if !allowed.contains(&file.path)
            || protected
            || planning::gates::safe_path(project, &file.path).is_none()
        {
            errors.push(issue(
                "code.path",
                &file.path,
                "the file must be a permitted code file in the task card, inside this project",
            ));
        }
        if tests && !test_file(&file.path) {
            errors.push(issue(
                "code.test_file",
                &file.path,
                "the test writer may write only the task's test files",
            ));
        }
        if tests && file.content.contains(&marker(task)) {
            errors.push(issue(
                "code.red_first",
                &file.path,
                "tests must assert the specification rather than reproduce the stub failure",
            ));
        }
        if !tests
            && (file.content.contains("todo!(")
                || file.content.contains("TODO")
                || file.content.contains("FIXME")
                || file.content.contains(&marker(task)))
        {
            errors.push(issue(
                "code.placeholder",
                &file.path,
                "accepted implementation files may not retain placeholders",
            ));
        }
        if let Some(name) = rewrite {
            let before = fs::read_to_string(project.root.join(&file.path));
            if before
                .as_ref()
                .map_or(true, |old| !rewrite_only(old, &file.content, name))
            {
                errors.push(issue("code.rewrite_scope",&file.path,"rewrite only the disputed test; preserve all other bytes (automatic multi-test rewrites currently require Rust function tests)"));
            }
        } else if tests && state.frozen_hashes.is_empty() && project.root.join(&file.path).exists()
        {
            errors.push(issue(
                "code.existing_tests",
                &file.path,
                "use a new test file instead of replacing an existing test suite",
            ));
        }
        if let Some(hash) = frozen.get(&file.path) {
            if crate::hash::sha256_hex(file.content.as_bytes()) != *hash {
                errors.push(issue(
                    "code.frozen_input",
                    &file.path,
                    "a frozen test cannot be changed",
                ));
            }
        } else if !tests && test_file(&file.path) {
            errors.push(issue(
                "code.frozen_input",
                &file.path,
                "the implementer cannot create or change tests",
            ));
        }
    }
    for (path, hash) in &frozen {
        if fs::read(project.root.join(path))
            .ok()
            .is_none_or(|bytes| crate::hash::sha256_hex(&bytes) != *hash)
        {
            errors.push(issue(
                "code.frozen_input",
                path,
                "a frozen test changed on disk",
            ));
        }
    }
    errors
}

pub fn spec_text(project: &Project, reference: &str) -> Option<String> {
    if !project.active_ids().contains(reference) {
        return None;
    }
    let mut parts = Vec::new();
    if let Some(requirement) = project
        .requirements
        .items
        .iter()
        .find(|r| r.id == reference && r.status == "active")
    {
        parts.push(format!("{reference}: {}", requirement.text));
    }
    for path in crate::gates::layer_documents(project, crate::Layer::Contracts) {
        if let Ok(text) = fs::read_to_string(project.root.join(&path)) {
            parts.extend(
                text.split("\n\n")
                    .filter(|part| part.contains(reference))
                    .map(|part| format!("### {path}\n{part}")),
            );
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

pub fn frozen_text(project: &Project, state: &TaskState) -> String {
    state
        .frozen_hashes
        .keys()
        .filter_map(|path| {
            fs::read_to_string(project.root.join(path))
                .ok()
                .map(|text| format!("### {path}\n{text}"))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn counterexample_file(
    project: &Project,
    state: &TaskState,
    evidence: &Value,
) -> Result<CodeFile, String> {
    let path = state
        .frozen_hashes
        .keys()
        .next()
        .ok_or("this task has no frozen test file")?;
    let text = fs::read_to_string(project.root.join(path)).map_err(|e| e.to_string())?;
    let code = evidence
        .get("test_code")
        .and_then(Value::as_str)
        .ok_or("counterexample has no test code")?;
    Ok(CodeFile {
        path: path.clone(),
        content: format!("{text}\n{code}\n"),
    })
}

pub fn counterexample(
    project: &Project,
    task: &TaskDoc,
    state: &TaskState,
    evidence: &Value,
    artifact: &Value,
    cancel: &CancellationToken,
) -> crate::evidence::Verdict {
    let check = || -> Result<(), String> {
        let reference = evidence
            .get("covers")
            .and_then(Value::as_str)
            .ok_or("the counterexample must name its contract or requirement in covers")?;
        let _ = spec_text(project, reference)
            .ok_or("the counterexample cites no active specification text")?;
        let name = evidence
            .get("test_name")
            .and_then(Value::as_str)
            .ok_or("the counterexample has no test name")?;
        if state.test_names.iter().any(|t| t == name) {
            return Err("the counterexample must introduce a new test name".into());
        }
        let file = counterexample_file(project, state, evidence)?;
        let change: Change = serde_json::from_value(artifact.clone()).map_err(|e| e.to_string())?;
        let files = exact::resolve(project, task, &change)?;
        let ws =
            Workspace::create_current(&project.root, &crate::review::new_run_id("counterexample"))
                .map_err(|e| e.to_string())?;
        apply_files(ws.path(), &files)?;
        apply_files(ws.path(), std::slice::from_ref(&file))?;
        let rust = file.path.ends_with(".rs");
        let python = file.path.ends_with(".py");
        let compile = if rust {
            "cargo test --no-run --message-format=json"
        } else if python {
            "python3 -m compileall -q ."
        } else {
            "pnpm exec tsc --noEmit"
        };
        let result = step(
            project,
            ws.path(),
            "counterexample-compile",
            compile,
            cancel,
            &mut |_, _| {},
        );
        if !result.passed() {
            return Err("the counterexample does not compile against this artifact".into());
        }
        let command = if rust {
            format!("cargo test {} -- --nocapture", shell(name))
        } else if python {
            format!("python3 -m pytest -q -k {} --tb=long", shell(name))
        } else {
            format!(
                "pnpm exec vitest run --reporter=json -t {}",
                shell(&format!("^{name}$"))
            )
        };
        let result = step(
            project,
            ws.path(),
            "counterexample",
            &command,
            cancel,
            &mut |_, _| {},
        );
        let output = format!("{}\n{}", result.stdout, result.stderr);
        if result.passed()
            || result.ending != process::Ending::Exited
            || !output.contains(name)
            || output.contains(&marker(task))
        {
            return Err(
                "the counterexample did not demonstrate a failing test against the implementation"
                    .into(),
            );
        }
        if rust && !output.contains("... FAILED") {
            return Err("the Rust counterexample did not run and fail".into());
        }
        Ok(())
    };
    match check() {
        Ok(()) => crate::evidence::Verdict::Verified,
        Err(e) => crate::evidence::Verdict::Dropped(e),
    }
}

pub fn marker(task: &TaskDoc) -> String {
    format!("QBOOT_STUB_{}", task.id.replace('-', "_"))
}

/// Conservative stub generation: unsupported/multiple implementation targets
/// are surfaced instead of guessing a file map or changing contract signatures.
pub fn stub(task: &TaskDoc) -> Result<CodeFile, String> {
    let sources: Vec<_> = task
        .files
        .iter()
        .map(|p| p.strip_prefix("new:").unwrap_or(p))
        .filter(|p| {
            !test_file(p)
                && matches!(
                    Path::new(p).extension().and_then(|e| e.to_str()),
                    Some("rs" | "ts" | "tsx" | "py")
                )
        })
        .collect();
    if sources.len() != 1 {
        return Err("automatic stubs require one implementation source file per task; split the card or supply a compilable contract for one target".into());
    }
    let path = sources[0];
    let contract = planning::section(&task.text, "Contract");
    let mut lines = contract.lines();
    let fence = lines.position(|l| l.starts_with("```"));
    if fence.is_none() {
        return Err("the task has no contract code block".into());
    }
    let code = lines
        .take_while(|l| !l.starts_with("```"))
        .collect::<Vec<_>>()
        .join("\n");
    let sentinel = marker(task);
    let content = if path.ends_with(".rs") {
        crate::contracts_check::extract(&[(task.id.clone(), format!("```rust\n{code}\n```"))])
            .source
            .replace("todo!()", &format!("todo!(\"{sentinel}\")"))
    } else if path.ends_with(".py") {
        let mut out = String::new();
        for line in code.lines() {
            let trimmed = line.trim();
            if (trimmed.starts_with("def ") || trimmed.starts_with("async def "))
                && trimmed.contains(':')
            {
                let signature = line.split_once(": ...").map_or(line, |(s, _)| s);
                out.push_str(signature.trim_end_matches(':'));
                out.push_str(":\n");
                let indent = line.len() - line.trim_start().len() + 4;
                out.push_str(&format!(
                    "{}raise NotImplementedError(\"{sentinel}\")\n",
                    " ".repeat(indent)
                ));
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    } else {
        code.lines()
            .map(|line| {
                if line.contains("function ") && line.trim_end().ends_with(';') {
                    format!(
                        "{} {{ throw new Error(\"{sentinel}\"); }}",
                        line.trim_end().trim_end_matches(';')
                    )
                } else {
                    line.into()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    if !content.contains(&sentinel) {
        return Err("no supported function signature was found for stub generation".into());
    }
    Ok(CodeFile {
        path: path.into(),
        content,
    })
}

pub fn apply_files(root: &Path, files: &[CodeFile]) -> Result<(), String> {
    for file in files {
        let path = crate::project::safe_join(root, &file.path).map_err(|e| e.to_string())?;
        crate::fsio::write_atomic(&path, file.content.as_bytes(), None)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub fn shell(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Every subprocess result is kept, while the repairer sees only a bounded digest.
pub fn step(
    project: &Project,
    cwd: &Path,
    name: &str,
    command: &str,
    cancel: &CancellationToken,
    on_line: &mut dyn FnMut(process::Stream, &str),
) -> process::StepResult {
    let result = process::run(
        command,
        cwd,
        Duration::from_secs(u64::from(project.config_u32(
            "review",
            "step_timeout_s",
            300,
        ))),
        cancel,
        on_line,
    );
    let dir = project.root.join(".qboot/log/code");
    if fs::create_dir_all(&dir).is_ok() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let _ = fs::write(
            dir.join(format!("{stamp}-{name}.log")),
            format!(
                "Command: {command}\nExit: {:?}\nEnding: {:?}\n{}\n{}",
                result.exit_code, result.ending, result.stdout, result.stderr
            ),
        );
    }
    result
}

fn failures(step_name: &str, result: &process::StepResult) -> Vec<SemanticIssue> {
    if result.passed() {
        return Vec::new();
    }
    let tool = if result.stdout.contains("compiler-message") {
        crate::runner::digest::Tool::Cargo
    } else {
        crate::runner::digest::Tool::Raw
    };
    let digest = crate::runner::digest::parse(step_name, tool, &result.stdout, &result.stderr);
    let mut lines = digest.lines();
    if lines.is_empty() {
        lines.extend(digest.head);
        lines.extend(digest.tail);
    }
    vec![issue(
        "code.verify",
        step_name,
        format!(
            "{step_name} failed ({:?}): {}",
            result.ending,
            lines.join("\n")
        ),
    )]
}

fn vitest_failure(stdout: &str, name: &str, sentinel: &str, source: &str) -> bool {
    let Some(start) = stdout.find('{') else {
        return false;
    };
    let Some(Ok(report)) = serde_json::Deserializer::from_str(&stdout[start..])
        .into_iter::<Value>()
        .next()
    else {
        return false;
    };
    let cases: Vec<_> = report["testResults"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|suite| suite["assertionResults"].as_array().into_iter().flatten())
        .filter(|case| case["fullName"].as_str() == Some(name))
        .collect();
    let [case] = cases.as_slice() else {
        return false;
    };
    let failure = case["failureMessages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    case["status"] == "failed" && failure.contains(sentinel) && failure.contains(source)
}

fn pytest_failure(xml: &str, name: &str, sentinel: &str, source: &str) -> bool {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xml);
    let (mut cases, mut failures, mut skipped, mut errors, mut named) = (0, 0, 0, 0, false);
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag) | Event::Empty(tag)) => match tag.name().as_ref() {
                "testcase" => {
                    cases += 1;
                    named = tag.attributes().flatten().any(|a| {
                        a.key.as_ref() == "name"
                            && a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .is_ok_and(|v| v == name)
                    });
                }
                "failure" => failures += 1,
                "skipped" => skipped += 1,
                "error" => errors += 1,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => return false,
            _ => {}
        }
    }
    cases == 1
        && named
        && failures == 1
        && skipped == 0
        && errors == 0
        && xml.contains(sentinel)
        && xml.contains(source)
}

fn exact_pattern(name: &str) -> String {
    let mut pattern = String::from("^");
    for ch in name.chars() {
        if ".*+?^${}()|[]\\".contains(ch) {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('$');
    pattern
}

pub fn verify(
    project: &Project,
    task: &TaskDoc,
    state: &TaskState,
    tests: bool,
    value: &Value,
    cancel: &CancellationToken,
    on_line: &mut dyn FnMut(process::Stream, &str),
) -> Vec<SemanticIssue> {
    let Ok(change) = serde_json::from_value::<Change>(value.clone()) else {
        return vec![issue("code.shape", &task.id, "invalid code change")];
    };
    let files = match exact::resolve(project, task, &change) {
        Ok(files) => files,
        Err(e) => return vec![issue("code.exact_edit", &task.id, e)],
    };
    let ws =
        match Workspace::create_current(&project.root, &crate::review::new_run_id("code-verify")) {
            Ok(ws) => ws,
            Err(e) => return vec![issue("code.workspace", &task.id, e.to_string())],
        };
    let mut stub_path = String::new();
    if tests {
        let stub = match stub(task) {
            Ok(stub) => stub,
            Err(e) => return vec![issue("code.stub", &task.id, e)],
        };
        stub_path = stub.path.clone();
        if let Err(e) = apply_files(ws.path(), &[stub]) {
            return vec![issue("code.stub", &task.id, e)];
        }
    }
    if let Err(e) = apply_files(ws.path(), &files) {
        return vec![issue("code.apply", &task.id, e)];
    }
    let language = task
        .files
        .iter()
        .find_map(|p| {
            Path::new(p)
                .extension()
                .and_then(|s| s.to_str())
                .filter(|s| matches!(*s, "rs" | "ts" | "tsx" | "py"))
        })
        .unwrap_or("");
    let compile = match language {
        "rs" => "cargo test --no-run --message-format=json",
        "ts" | "tsx" => "pnpm exec tsc --noEmit",
        "py" => "python3 -m compileall -q .",
        _ => {
            return vec![issue(
                "code.framework",
                &task.id,
                "no supported test framework; configure Rust, TypeScript/Vitest or Python/pytest",
            )];
        }
    };
    let build = step(project, ws.path(), "compile", compile, cancel, on_line);
    if !build.passed() {
        return failures("compile", &build);
    }
    if tests {
        let mut errors = Vec::new();
        let listed = if language == "rs" {
            let result = step(
                project,
                ws.path(),
                "list-tests",
                "cargo test -- --list",
                cancel,
                on_line,
            );
            if !result.passed() {
                return failures("list-tests", &result);
            }
            result
                .stdout
                .lines()
                .filter_map(|line| line.strip_suffix(": test").map(str::to_string))
                .collect::<Vec<_>>()
        } else if language == "py" {
            let result = step(
                project,
                ws.path(),
                "list-tests",
                "python3 -m pytest --collect-only -q",
                cancel,
                on_line,
            );
            if !result.passed() {
                return failures("list-tests", &result);
            }
            result
                .stdout
                .lines()
                .filter(|line| line.contains("::"))
                .map(str::trim)
                .map(str::to_string)
                .collect()
        } else {
            Vec::new()
        };
        for name in &state.test_names {
            let matching: Vec<_> = listed
                .iter()
                .filter(|candidate| *candidate == name || candidate.ends_with(&format!("::{name}")))
                .collect();
            if matches!(language, "rs" | "py") && matching.len() != 1 {
                errors.push(issue(
                    "code.red_first",
                    name,
                    "the named test must be discovered exactly once",
                ));
                continue;
            }
            let command = match language {
                "rs" => format!("cargo test {} -- --exact --nocapture", shell(matching[0])),
                "ts" | "tsx" => format!(
                    "pnpm exec vitest run --reporter=json -t {}",
                    shell(&exact_pattern(name))
                ),
                _ => format!(
                    "python3 -m pytest -q {} --tb=long --junitxml=.qboot-red-first.xml",
                    shell(matching[0])
                ),
            };
            let result = step(project, ws.path(), "red-first", &command, cancel, on_line);
            let output = format!("{}\n{}", result.stdout, result.stderr);
            let ran = if language == "rs" {
                output.contains(&format!("test {name} ... FAILED"))
                    || output.contains(&format!("::{name} ... FAILED"))
            } else if language == "py" {
                fs::read_to_string(ws.path().join(".qboot-red-first.xml"))
                    .is_ok_and(|xml| pytest_failure(&xml, name, &marker(task), &stub_path))
            } else {
                vitest_failure(&result.stdout, name, &marker(task), &stub_path)
            };
            if result.passed()
                || !ran
                || !output.contains(&marker(task))
                || (language == "rs" && !output.contains(&format!("panicked at {stub_path}:")))
                || result.ending != process::Ending::Exited
            {
                errors.push(issue("code.red_first",name,"every named test must run and fail from the generated not-implemented stub; passing, skipped, missing and infrastructure failures are rejected"));
            }
        }
        if state.test_names.is_empty() {
            errors.push(issue(
                "code.red_first",
                &task.id,
                "the task has no named tests",
            ));
        }
        for (path, hash) in &state.frozen_hashes {
            if fs::read(ws.path().join(path))
                .ok()
                .is_none_or(|bytes| crate::hash::sha256_hex(&bytes) != *hash)
            {
                errors.push(issue(
                    "code.frozen_input",
                    path,
                    "running the tests modified another frozen test",
                ));
            }
        }
        return errors;
    }
    let commands: [(&str, String); 2] = [
        (
            "tests",
            match language {
                "rs" => "cargo test".into(),
                "ts" | "tsx" => "pnpm exec vitest run --reporter=json".into(),
                _ => "python3 -m pytest -q".into(),
            },
        ),
        ("full", "bash scripts/check.sh".into()),
    ];
    for (name, command) in commands {
        let result = step(project, ws.path(), name, &command, cancel, on_line);
        if !result.passed() {
            return failures(name, &result);
        }
    }
    for (path, hash) in &state.frozen_hashes {
        if fs::read(ws.path().join(path))
            .ok()
            .is_none_or(|bytes| crate::hash::sha256_hex(&bytes) != *hash)
        {
            return vec![issue(
                "code.frozen_input",
                path,
                "a verification command changed a frozen test",
            )];
        }
    }
    Vec::new()
}

#[cfg(test)]
mod red_reports {
    use super::*;
    #[test]
    fn vitest_requires_the_named_failed_assertion_and_its_stub_origin() {
        let report = serde_json::json!({"testResults":[{"assertionResults":[{"fullName":"adds_values","status":"failed","failureMessages":["Error: QBOOT_STUB_TASK-001 at src/math.ts:2"]}]}]});
        let check = |v: &Value| {
            vitest_failure(
                &v.to_string(),
                "adds_values",
                "QBOOT_STUB_TASK-001",
                "src/math.ts",
            )
        };
        assert!(check(&report));
        let mut skipped = report.clone();
        skipped["testResults"][0]["assertionResults"][0]["status"] = Value::from("pending");
        assert!(!check(&skipped));
        assert!(!vitest_failure(
            &report.to_string(),
            "different_test",
            "QBOOT_STUB_TASK-001",
            "src/math.ts"
        ));
        assert!(!vitest_failure(
            &report.to_string(),
            "adds_values",
            "QBOOT_STUB_TASK-001",
            "src/other.ts"
        ));
        assert_eq!(exact_pattern("adds(1)"), "^adds\\(1\\)$");
    }
    #[test]
    fn pytest_requires_one_failed_case_and_rejects_skips_and_collection_errors() {
        let report = "<testsuites><testsuite><testcase name=\"test_adds\"><failure>NotImplementedError: QBOOT_STUB_TASK-001 src/math.py:2</failure></testcase></testsuite></testsuites>";
        let check =
            |xml: &str| pytest_failure(xml, "test_adds", "QBOOT_STUB_TASK-001", "src/math.py");
        assert!(check(report));
        assert!(!check(&report.replace("failure", "error")));
        assert!(!check(&report.replace("<failure>", "<skipped/><failure>")));
        assert!(!check(&report.replace("test_adds", "test_other")));
        assert!(!check(&report.replace("src/math.py", "src/other.py")));
    }
}
