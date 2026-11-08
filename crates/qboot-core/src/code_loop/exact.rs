//! Exact text edits carry no write authority. The approved task owns literal
//! source spans; callers still enforce frozen tests, plan versions and saving.
use super::{Change, CodeFile};
use crate::{hash::sha256_hex, planning::TaskDoc, project::Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod reconstruct;
const FILE_BYTES: usize = 1024 * 1024;
const SOURCE_BYTES: usize = 4 * FILE_BYTES;
const SPAN_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub version: u32,
    pub files: Vec<FileScope>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileScope {
    pub path: String,
    pub source_sha256: String,
    pub spans: Vec<Span>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub start: usize,
    pub text: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEdit {
    pub path: String,
    pub source_sha256: String,
    pub replacements: Vec<Replacement>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replacement {
    pub old: String,
    pub new: String,
}

pub fn scope(task: &TaskDoc) -> Result<Option<Scope>, String> {
    let count = task
        .text
        .lines()
        .filter(|line| *line == "## Exact edit scope")
        .count();
    if count == 0 {
        return Ok(None);
    }
    if count != 1 {
        return Err("exact edit scope must occur once".into());
    }
    let text = crate::planning::section(&task.text, "Exact edit scope");
    let (json, tail) = text
        .strip_prefix("```json\n")
        .and_then(|s| s.split_once("\n```"))
        .ok_or("exact edit scope must be one JSON fence")?;
    if tail.contains("```") {
        return Err("exact edit scope must be one JSON fence".into());
    }
    let scope: Scope =
        serde_json::from_str(json).map_err(|e| format!("invalid exact edit scope: {e}"))?;
    if scope.version != 1 || scope.files.is_empty() || scope.files.len() > 8 {
        return Err("unsupported exact edit scope version or file population".into());
    }
    let mut paths = BTreeSet::new();
    let mut bytes = 0usize;
    for file in &scope.files {
        if !paths.insert(&file.path)
            || !task.files.contains(&file.path)
            || super::test_file(&file.path)
            || super::protected_output(&file.path)
            || file.source_sha256.len() != 64
            || !file
                .source_sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || file.spans.is_empty()
            || file.spans.len() > 32
        {
            return Err("exact edit scope needs unique existing implementation paths, source hashes and bounded spans".into());
        }
        let mut end = 0;
        for span in &file.spans {
            bytes = bytes
                .checked_add(span.text.len())
                .ok_or("exact edit span size overflow")?;
            if span.text.is_empty() || span.start < end || bytes > SPAN_BYTES {
                return Err("exact edit spans must be nonempty, ordered, nonoverlapping and within their byte budget".into());
            }
            end = span
                .start
                .checked_add(span.text.len())
                .ok_or("exact edit span range overflow")?;
        }
    }
    Ok(Some(scope))
}

pub fn schema(task: &TaskDoc, tests: bool) -> Result<&'static str, String> {
    Ok(if scope(task)?.is_some() && !tests {
        "code_change_exact"
    } else {
        "code_change"
    })
}

pub(crate) fn validate_scope(project: &Project, task: &TaskDoc) -> Result<(), String> {
    let Some(scope) = scope(task)? else {
        return Ok(());
    };
    let mut total = 0usize;
    for file in scope.files {
        crate::planning::gates::writable_target(project, &file.path)?;
        let bytes = crate::fsio::read_project(&project.root, &file.path, FILE_BYTES)
            .map_err(|e| e.to_string())?
            .ok_or("exact edit source is missing")?;
        total = total
            .checked_add(bytes.len())
            .ok_or("exact edit source size overflow")?;
        if total > SOURCE_BYTES || sha256_hex(&bytes) != file.source_sha256 {
            return Err("exact edit source is stale or exceeds its byte budget".into());
        }
        let source = String::from_utf8(bytes).map_err(|_| "exact edit source is not UTF-8")?;
        for span in file.spans {
            let end = span
                .start
                .checked_add(span.text.len())
                .ok_or("exact edit span range overflow")?;
            if source.get(span.start..end) != Some(span.text.as_str()) {
                return Err("approved literal span differs from original bytes".into());
            }
        }
    }
    Ok(())
}

/// Only approved literal spans are supplied, with the complete source digest.
/// The full candidate is reconstructed for executable checks, never truncated.
pub(crate) fn context(
    project: &Project,
    task: &TaskDoc,
    path: &str,
) -> Result<Option<String>, String> {
    let Some(scope) = scope(task)? else {
        return Ok(None);
    };
    let Some(file) = scope.files.iter().find(|f| f.path == path) else {
        return Ok(None);
    };
    validate_scope(project, task)?;
    let mut text = format!(
        "### {path} (exact edits only)\nWhole-file source SHA-256: {}\n",
        file.source_sha256
    );
    for span in &file.spans {
        text.push_str(&format!(
            "\nLiteral span at UTF-8 byte offset {}:\n{}",
            span.start, span.text
        ));
    }
    Ok(Some(text))
}

pub(crate) fn review_docs(
    project: &Project,
    task: &TaskDoc,
    value: &serde_json::Value,
) -> Vec<crate::review::RenderedDoc> {
    let Ok(change) = serde_json::from_value::<Change>(value.clone()) else {
        return Vec::new();
    };
    let Ok(files) = resolve(project, task, &change) else {
        return Vec::new();
    };
    files.into_iter().map(|file| {
        let head=if let Some(edit)=change.edits.iter().find(|e|e.path==file.path) {
            let mut head=format!("{}\nWhole-file original SHA-256: {}\nComplete reconstructed candidate SHA-256: {}\n",file.path,edit.source_sha256,sha256_hex(file.content.as_bytes()));
            for r in &edit.replacements { head.push_str(&format!("\nOriginal exact excerpt:\n{}\nReplacement exact excerpt:\n{}\n",r.old,r.new)); }
            head
        } else {file.content};
        crate::review::RenderedDoc { name:file.path,head,sections:Vec::new() }
    }).collect()
}

pub(crate) fn originals(
    project: &Project,
    change: &Change,
) -> Result<BTreeMap<String, String>, String> {
    let mut result = BTreeMap::new();
    let mut total = 0usize;
    for edit in &change.edits {
        if result.contains_key(&edit.path) {
            return Err("duplicate exact edit target".into());
        }
        crate::planning::gates::writable_target(project, &edit.path)?;
        let bytes = crate::fsio::read_project(&project.root, &edit.path, FILE_BYTES)
            .map_err(|e| e.to_string())?
            .ok_or("exact edit target is missing")?;
        total = total
            .checked_add(bytes.len())
            .ok_or("exact edit source size overflow")?;
        if total > SOURCE_BYTES {
            return Err("exact edit source population exceeds its byte budget".into());
        }
        result.insert(
            edit.path.clone(),
            String::from_utf8(bytes).map_err(|_| "exact edit source is not UTF-8")?,
        );
    }
    Ok(result)
}

pub(crate) fn resolve(
    project: &Project,
    task: &TaskDoc,
    change: &Change,
) -> Result<Vec<CodeFile>, String> {
    if scope(task)?.is_some() {
        for file in &change.files {
            if !super::test_file(&file.path)
                && crate::planning::gates::writable_target(project, &file.path)?
            {
                return Err(
                    "existing files in exact-scope tasks require an approved edit span".into(),
                );
            }
        }
    }
    resolve_retained(task, change, &originals(project, change)?)
}

/// Recovery uses retained originals, never a partially published current file.
pub(crate) fn resolve_retained(
    task: &TaskDoc,
    change: &Change,
    originals: &BTreeMap<String, String>,
) -> Result<Vec<CodeFile>, String> {
    let scope = scope(task)?;
    if originals.len() != change.edits.len() || change.files.len() + change.edits.len() > 12 {
        return Err("exact edit source/output population is invalid".into());
    }
    let mut outputs = change.files.clone();
    let mut seen: BTreeSet<_> = change.files.iter().map(|f| f.path.clone()).collect();
    if let Some(scope) = &scope {
        if change
            .files
            .iter()
            .any(|f| scope.files.iter().any(|s| s.path == f.path))
        {
            return Err(
                "scoped files require exact edits instead of whole-file replacement".into(),
            );
        }
        if change
            .files
            .iter()
            .any(|f| !super::test_file(&f.path) && !task.files.contains(&format!("new:{}", f.path)))
        {
            return Err(
                "exact-scope tasks use full-file output only for declared new files".into(),
            );
        }
    }
    let mut changed_lines = if scope.is_some() {
        change
            .files
            .iter()
            .map(|f| f.content.lines().count())
            .sum::<usize>()
    } else {
        0
    };
    let mut source_bytes = 0usize;
    for edit in &change.edits {
        let permitted = scope
            .as_ref()
            .and_then(|s| s.files.iter().find(|f| f.path == edit.path))
            .ok_or("exact edit target has no approved literal scope")?;
        if !seen.insert(edit.path.clone()) || edit.source_sha256 != permitted.source_sha256 {
            return Err("duplicate target or stale exact edit source hash".into());
        }
        let source = originals
            .get(&edit.path)
            .ok_or("exact edit original is missing")?;
        source_bytes = source_bytes
            .checked_add(source.len())
            .ok_or("exact edit source size overflow")?;
        if source.len() > FILE_BYTES
            || source_bytes > SOURCE_BYTES
            || sha256_hex(source.as_bytes()) != permitted.source_sha256
        {
            return Err("exact edit original is stale or exceeds its byte budget".into());
        }
        for span in &permitted.spans {
            let end = span
                .start
                .checked_add(span.text.len())
                .ok_or("exact edit span range overflow")?;
            if source.get(span.start..end) != Some(span.text.as_str()) {
                return Err("approved literal span differs from original bytes".into());
            }
        }
        for replacement in &edit.replacements {
            let start = source
                .find(&replacement.old)
                .ok_or("exact edit old text is missing")?;
            let end = start
                .checked_add(replacement.old.len())
                .ok_or("exact edit range overflow")?;
            if !permitted
                .spans
                .iter()
                .any(|s| start >= s.start && end <= s.start + s.text.len())
            {
                return Err("exact edit is outside the approved literal spans".into());
            }
            changed_lines = changed_lines
                .checked_add(replacement.old.lines().count())
                .and_then(|n| n.checked_add(replacement.new.lines().count()))
                .ok_or("exact edit line count overflow")?;
        }
        let pairs: Vec<_> = edit
            .replacements
            .iter()
            .map(|r| (r.old.as_str(), r.new.as_str()))
            .collect();
        let content = reconstruct::reconstruct(source, &pairs, FILE_BYTES)?;
        outputs.push(CodeFile {
            path: edit.path.clone(),
            content,
        });
    }
    if changed_lines > 150 {
        return Err("exact edits exceed 150 changed lines; split this task".into());
    }
    Ok(outputs)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn fixture(source: &str) -> (tempfile::TempDir, Project, TaskDoc, Change) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("qboot.toml"), "[intake]\nname='scope'\n").unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/file.rs"), source).unwrap();
        let hash = sha256_hex(source.as_bytes());
        let scope = json!({"version":1,"files":[{"path":"src/file.rs","source_sha256":hash,"spans":[{"start":0,"text":source}]}]});
        let task = TaskDoc {
            id: "TASK-001".into(),
            story: "sprint0".into(),
            title: "Exact change".into(),
            est_lines: 10,
            files: vec!["src/file.rs".into(), "new:src/new.rs".into()],
            context_files: vec![],
            depends_on: vec![],
            tests: vec![],
            text: format!("## Exact edit scope\n```json\n{scope}\n```\n"),
        };
        let change=serde_json::from_value(json!({"edits":[{"path":"src/file.rs","source_sha256":hash,"replacements":[{"old":source,"new":"replacement"}]}]})).unwrap();
        let project = Project::load(dir.path()).unwrap();
        (dir, project, task, change)
    }

    #[test]
    fn exact_edits_require_admitted_originals_and_preserve_the_legacy_contract() {
        let (_dir, p, mut task, change) = fixture("original\r\n");
        validate_scope(&p, &task).unwrap();
        assert_eq!(schema(&task, false).unwrap(), "code_change_exact");
        assert_eq!(schema(&task, true).unwrap(), "code_change");
        let outputs = resolve(&p, &task, &change).unwrap();
        assert_eq!(outputs[0].content, "replacement");
        let mut retained = originals(&p, &change).unwrap();
        retained.insert("src/file.rs".into(), "different".into());
        assert!(resolve_retained(&task, &change, &retained).is_err());
        task.text.clear();
        assert_eq!(schema(&task, false).unwrap(), "code_change");
        assert!(resolve(&p, &task, &change).is_err());
    }

    #[test]
    fn scopes_refuse_stale_bytes_malformed_fences_and_overlapping_spans() {
        let (_dir, p, mut task, change) = fixture("abc\n");
        fs::write(p.root.join("src/file.rs"), "outside edit\n").unwrap();
        assert!(validate_scope(&p, &task).is_err());
        assert!(resolve(&p, &task, &change).is_err());
        task.text
            .push_str("\n## Exact edit scope\n```json\n{}\n```\n");
        assert!(scope(&task).is_err());
        task.text = "## Exact edit scope\nnot a JSON fence".into();
        assert!(scope(&task).is_err());
        let scope = json!({"version":1,"files":[{"path":"src/file.rs","source_sha256":"a".repeat(64),"spans":[{"start":0,"text":"ab"},{"start":1,"text":"bc"}]}]});
        task.text = format!("## Exact edit scope\n```json\n{scope}\n```\n");
        assert!(super::scope(&task).is_err());
    }

    #[test]
    fn limits_include_new_files_and_all_edit_replacements() {
        let (_dir, p, task, mut change) = fixture("original\n");
        change.files.push(CodeFile {
            path: "src/new.rs".into(),
            content: "// new line\n".repeat(149),
        });
        assert!(resolve(&p, &task, &change).is_err());
        change.files[0].content = "// new line\n".repeat(148);
        assert!(resolve(&p, &task, &change).is_ok());
        change.edits[0].replacements[0].new = "x".repeat(FILE_BYTES + 1);
        assert!(resolve(&p, &task, &change).is_err());
    }
}
