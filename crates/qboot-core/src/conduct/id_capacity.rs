//! Allocation admission for complete model outputs. Namespace exhaustion is a
//! project guard; a model cannot repair it by discarding owner information.
use super::Kind;
use crate::{ids::Ids, project::Project, validators::SemanticIssue};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) const EXHAUSTED: &str = "ids.exhausted";

/// Legacy unanchored projects may infer IDs from existing files. A project with
/// initialization evidence must retain its allocator; present files are always
/// validated, including when no catalogue has been activated.
pub(super) fn require_allocator(project: &Project) -> Result<(), crate::error::CoreError> {
    if let Some(allocator) = crate::fsio::read_project_text(&project.root, crate::project::IDS)? {
        Ids::parse(crate::project::IDS, &allocator)?.check_ranges()?;
    } else if project.catalogue.is_some()
        || project.state.project.catalogue_version.is_some()
        || crate::init::receipt::load(&project.root)?.is_some()
    {
        return Err(crate::error::CoreError::Refused(
            "The ID allocator is missing. Restore it before starting a model task.".into(),
        ));
    }
    project.ids.check_ranges()?;
    Ok(())
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value], String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("The candidate has no valid {key} array."))
}
fn counts(
    project: &Project,
    kind: Kind,
    scope: &str,
    value: &Value,
    reviewed: usize,
) -> Result<BTreeMap<String, usize>, String> {
    let mut counts = BTreeMap::<String, usize>::new();
    let mut add = |prefix: String, count: usize| -> Result<(), String> {
        let old = counts.entry(prefix).or_default();
        *old = old
            .checked_add(count)
            .ok_or_else(|| "ID allocation count overflow.".to_string())?;
        Ok(())
    };
    let code = crate::interview::code(scope);
    let q = format!("Q-{code}");
    add(q.clone(), reviewed)?;
    match kind {
        Kind::QuestionBatch => {
            add(q.clone(), array(value, "questions")?.len())?;
            add(q, array(value, "contradictions")?.len())?;
        }
        Kind::AnswerAnalysis => {
            add(format!("R-{code}"), array(value, "new_requirements")?.len())?;
            add(format!("A-{code}"), array(value, "assumptions")?.len())?;
            add(q, array(value, "contradictions")?.len())?;
        }
        Kind::QuestionFraming => add(q, 1)?,
        Kind::DiagramSet | Kind::Wireframes => add(q, array(value, "new_questions")?.len())?,
        Kind::SpecDraft => {
            add(q, array(value, "new_questions")?.len())?;
            let mut new = 0usize;
            for doc in array(value, "documents")?
                .iter()
                .filter(|d| d.get("doc").and_then(Value::as_str) == Some("adr"))
            {
                let title = doc
                    .get("title")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "An ADR has no title.".to_string())?;
                let slug = crate::drafting::slug(title);
                if !project.files.iter().any(|path| {
                    path.strip_prefix("docs/adr/")
                        .and_then(|p| p.strip_suffix(".md"))
                        .and_then(|p| p.get(9..))
                        == Some(slug.as_str())
                }) {
                    new += 1;
                }
            }
            add("ADR".into(), new)?;
        }
        Kind::StorySet => {
            let set: crate::planning::artifacts::StorySet =
                serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
            let (epics, stories) =
                crate::planning::artifacts::new_story_id_counts(&project.backlog, &set);
            add("E".into(), epics)?;
            add("STORY".into(), stories)?;
            add(q, set.new_questions.len())?;
        }
        Kind::TaskCards | Kind::Sprint0 => add("TASK".into(), array(value, "tasks")?.len())?,
        Kind::TestList => {}
    }
    Ok(counts)
}
pub(super) fn checks(
    project: &Project,
    kind: Kind,
    scope: &str,
    value: &Value,
    reviewed: usize,
) -> Vec<SemanticIssue> {
    let counts = match counts(project, kind, scope, value, reviewed) {
        Ok(counts) => counts,
        Err(message) => {
            return vec![SemanticIssue {
                code: "ids.candidate".into(),
                path: String::new(),
                message,
            }];
        }
    };
    counts
        .into_iter()
        .filter_map(|(prefix, count)| issue(&project.ids, &prefix, count))
        .collect()
}
fn issue(ids: &Ids, prefix: &str, count: usize) -> Option<SemanticIssue> {
    ids.check_capacity(prefix, count)
        .err()
        .map(|error| SemanticIssue {
            code: if ids.check_capacity(prefix, 1).is_err() {
                EXHAUSTED
            } else {
                "ids.batch_capacity"
            }
            .into(),
            path: crate::project::IDS.into(),
            message: error.message,
        })
}
pub(super) fn author_checks(
    project: &Project,
    kind: Kind,
    scope: &str,
    value: &Value,
) -> Vec<SemanticIssue> {
    // The existing task-card validator owns its specialized one-revision repair
    // and established diagnostic. Final admission still checks the whole batch.
    if kind == Kind::TaskCards {
        return Vec::new();
    }
    checks(project, kind, scope, value, 0)
}
