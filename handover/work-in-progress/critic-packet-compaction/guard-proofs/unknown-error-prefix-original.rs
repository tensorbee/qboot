//! Pure logical edits. This module never writes files or admits a model review.
use crate::error::CoreError;
use qboot_model::Issue;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_BYTES: usize = 256 * 1024;
const MAX_TARGETS: usize = 32;
const MAX_VALUE_BYTES: usize = 4096;

fn refused(message: &str) -> CoreError {
    CoreError::Refused(format!("critic field refinement: {message}"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Evidence,
    ConflictingFix,
    Text,
    Options,
    Recommendation(usize),
}

fn selected<'a>(response: &'a Value, path: &str) -> Result<(&'a Value, Field), CoreError> {
    let parts: Vec<_> = path.split('/').collect();
    let ["", "findings", index, rest @ ..] = parts.as_slice() else {
        return Err(refused("only named invalid finding fields may be edited"));
    };
    let number: usize = index
        .parse()
        .map_err(|_| refused("invalid finding index"))?;
    if number >= 20 || number.to_string() != *index {
        return Err(refused("finding index must be canonical and in range"));
    }
    let finding = response["findings"]
        .as_array()
        .and_then(|findings| findings.get(number))
        .and_then(Value::as_object)
        .ok_or_else(|| refused("the original finding is missing"))?;
    let field = match rest {
        ["evidence"] => Field::Evidence,
        ["fix"]
            if finding
                .get("question_for_user")
                .is_some_and(Value::is_object) =>
        {
            Field::ConflictingFix
        }
        ["question_for_user", "options"] => Field::Options,
        ["question_for_user", "proposed_default"] => Field::Recommendation(number),
        [
            "question_for_user",
            "question" | "why" | "recommendation_reason",
        ] => Field::Text,
        _ => {
            return Err(refused(
                "this field is protected or outside the correction boundary",
            ));
        }
    };
    let before = response
        .pointer(path)
        .ok_or_else(|| refused("the original field is missing"))?;
    if !right_type(field, before) {
        return Err(refused("the original field has the wrong shape"));
    }
    Ok((before, field))
}

fn right_type(field: Field, value: &Value) -> bool {
    match field {
        Field::Evidence => value.is_object(),
        Field::Options => value.is_array(),
        _ => value.is_string(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Replace { id: usize, value: Value },
    Remove { id: usize },
}

impl Edit {
    fn id(&self) -> usize {
        match self {
            Self::Replace { id, .. } | Self::Remove { id } => *id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    path: String,
    before_hash: String,
    reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    response_hash: String,
    targets: Vec<Target>,
}

impl Plan {
    pub(super) fn build(response: &Value, issues: &[Issue]) -> Result<Self, CoreError> {
        if response.to_string().len() > MAX_BYTES || issues.is_empty() || issues.len() > 64 {
            return Err(refused(
                "missing or oversized original response/issue population",
            ));
        }
        let mut reasons: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for issue in issues {
            selected(response, &issue.path)?;
            if issue.message.is_empty() || issue.message.len() > 2000 {
                return Err(refused("a complete bounded failure reason is required"));
            }
            reasons
                .entry(issue.path.clone())
                .or_default()
                .insert(issue.message.clone());
        }
        if reasons.len() > MAX_TARGETS {
            return Err(refused("too many correction targets"));
        }
        let targets = reasons
            .into_iter()
            .map(|(path, messages)| {
                let (before, _) = selected(response, &path)?;
                Ok(Target {
                    before_hash: crate::review::artifact_hash(before),
                    path,
                    reasons: messages.into_iter().collect(),
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        Ok(Self {
            response_hash: crate::review::artifact_hash(response),
            targets,
        })
    }

    #[cfg(test)]
    pub(super) fn for_model(&self) -> Value {
        serde_json::json!({"targets":self.targets.iter().enumerate().map(|(id,target)| {
            serde_json::json!({"id":id,"path":target.path,"errors":target.reasons,
                "allowed_action":if target.path.ends_with("/fix") {"remove"} else {"replace"}})
        }).collect::<Vec<_>>()})
    }

    pub(super) fn first(&self) -> Self {
        Self {
            response_hash: self.response_hash.clone(),
            targets: self.targets.iter().take(1).cloned().collect(),
        }
    }

    pub(super) fn path(&self) -> Result<&str, CoreError> {
        match self.targets.as_slice() {
            [target] => Ok(&target.path),
            _ => Err(refused("one engine-selected field is required")),
        }
    }

    pub(super) fn field_view(&self, response: &Value) -> Result<Value, CoreError> {
        let path = self.path()?;
        let finding_path = path.split('/').take(3).collect::<Vec<_>>().join("/");
        let target = &self.targets[0];
        Ok(
            serde_json::json!({"view":"one current finding, not a complete actual response",
            "finding": response.pointer(&finding_path).ok_or_else(|| refused("finding missing"))?,
            "path":path,"current_value":response.pointer(path).ok_or_else(||refused("field missing"))?,
            "errors":target.reasons,"allowed_action":if path.ends_with("/fix") {"remove"} else {"replace"}}),
        )
    }

    pub(super) fn model_field_view(&self, response: &Value) -> Result<Value, CoreError> {
        if crate::review::artifact_hash(response) != self.response_hash {
            return Err(refused("response hash mismatch"));
        }
        let full = self.field_view(response)?;
        let expected_keys = BTreeSet::from([
            "view",
            "finding",
            "path",
            "current_value",
            "errors",
            "allowed_action",
        ]);
        let keys: BTreeSet<&str> = full
            .as_object()
            .ok_or_else(|| refused("field view not an object"))?
            .keys()
            .map(|k| k.as_str())
            .collect();
        if keys != expected_keys {
            return Err(refused("field view shape mismatch"));
        }
        if full["view"]
            != Value::String("one current finding, not a complete actual response".to_owned())
        {
            return Err(refused("view caption mismatch"));
        }
        let path = self.path()?;
        let finding_path = path.split('/').take(3).collect::<Vec<_>>().join("/");
        let relative = path
            .strip_prefix(&finding_path)
            .ok_or_else(|| refused("path does not start with finding prefix"))?;
        let finding = &full["finding"];
        let selected = finding
            .pointer(relative)
            .ok_or_else(|| refused("selected pointer missing in finding"))?;
        if full["current_value"] != *selected {
            return Err(refused("current_value differs from selected value"));
        }
        let errors = full["errors"]
            .as_array()
            .ok_or_else(|| refused("errors not an array"))?;
        let mut compact_errors = Vec::with_capacity(errors.len());
        for err in errors {
            let s = err
                .as_str()
                .ok_or_else(|| refused("error entry not a string"))?;
            if s.starts_with("Evidence does not verify:")
                && s.ends_with(" Use exact text from this unit or a permitted active ID/current check. Preserve valid findings and their severity; this retry requests admissible evidence, not a passing verdict.")
            {
                let suffix = " Use exact text from this unit or a permitted active ID/current check. Preserve valid findings and their severity; this retry requests admissible evidence, not a passing verdict.";
                let fact = &s[..s.len() - suffix.len()];
                compact_errors.push(Value::String(fact.to_owned()));
            } else {
                compact_errors.push(err.clone());
            }
        }
        Ok(serde_json::json!({
            "finding": full["finding"],
            "path": full["path"],
            "errors": compact_errors,
            "allowed_action": full["allowed_action"],
        }))
    }

    /// The wire reply has no IDs or paths. Only the engine derives this edit.
    pub(super) fn apply_field(&self, response: &Value, wire: &Value) -> Result<Value, CoreError> {
        self.path()?;
        let fields = wire
            .as_object()
            .ok_or_else(|| refused("one field reply is required"))?;
        if fields.len() != 1 {
            return Err(refused("one field action is required"));
        }
        let derived = if let Some(value) = fields.get("replacement") {
            serde_json::json!({"edits":[{"action":"replace","id":0,"value":value}]})
        } else if fields.get("remove") == Some(&Value::Bool(true)) {
            serde_json::json!({"edits":[{"action":"remove","id":0}]})
        } else {
            return Err(refused("unsupported field action or honest refusal"));
        };
        self.apply(response, &derived)
    }

    pub(super) fn apply(&self, response: &Value, edits: &Value) -> Result<Value, CoreError> {
        if self.response_hash != crate::review::artifact_hash(response)
            || self.targets.is_empty()
            || self.targets.len() > MAX_TARGETS
            || edits.to_string().len() > MAX_BYTES
        {
            return Err(refused(
                "original response binding or edit population differs",
            ));
        }
        let mut paths = BTreeSet::new();
        for target in &self.targets {
            let (before, _) = selected(response, &target.path)?;
            if !paths.insert(&target.path)
                || target.before_hash != crate::review::artifact_hash(before)
            {
                return Err(refused(
                    "a correction target is repeated or its original value changed",
                ));
            }
        }
        let changes: Changes = serde_json::from_value(edits.clone())
            .map_err(|_| refused("invalid exact-edit response"))?;
        if changes.edits.is_empty() || changes.edits.len() > self.targets.len() {
            return Err(refused("a bounded nonempty edit set is required"));
        }
        let mut ids = BTreeSet::new();
        for edit in &changes.edits {
            let target = self
                .targets
                .get(edit.id())
                .ok_or_else(|| refused("unknown target ID"))?;
            if !ids.insert(edit.id()) {
                return Err(refused("a target ID occurs more than once"));
            }
            let (before, field) = selected(response, &target.path)?;
            match edit {
                Edit::Remove { .. } if field == Field::ConflictingFix => {}
                Edit::Replace { value, .. } if field != Field::ConflictingFix => {
                    if !right_type(field, value) {
                        return Err(refused(
                            "replacement has the wrong JSON type for this target; preserve its field shape",
                        ));
                    }
                    if value == before {
                        return Err(refused(
                            "replacement is identical to the original JSON value; key order is irrelevant. Supply a changed permitted value, or return cannot_correct if this unchanged claim has no admissible evidence",
                        ));
                    }
                    if value.to_string().len() > MAX_VALUE_BYTES {
                        return Err(refused("replacement exceeds the 4096-byte field limit"));
                    }
                    if field == Field::Evidence && value["kind"] != before["kind"] {
                        return Err(refused(
                            "an evidence correction cannot change its evidence kind",
                        ));
                    }
                    if let Field::Recommendation(index) = field
                        && response["findings"][index]["question_for_user"]["options"]
                            .as_array()
                            .is_none_or(|options| !options.contains(value))
                    {
                        return Err(refused("recommend exactly one existing offered option"));
                    }
                }
                _ => return Err(refused("this target does not permit that edit action")),
            }
        }
        // No mutation occurs until the entire edit batch is checked. The caller
        // must still re-run the complete original schema and admission checks;
        // a partial field refinement is never a passing review by itself.
        let mut logical = response.clone();
        for edit in changes.edits {
            let path = &self.targets[edit.id()].path;
            match edit {
                Edit::Replace { value, .. } => {
                    *logical
                        .pointer_mut(path)
                        .ok_or_else(|| refused("target disappeared"))? = value;
                }
                Edit::Remove { .. } => {
                    let (parent, _) = path
                        .rsplit_once('/')
                        .ok_or_else(|| refused("invalid fix path"))?;
                    logical
                        .pointer_mut(parent)
                        .and_then(Value::as_object_mut)
                        .and_then(|finding| finding.remove("fix"))
                        .ok_or_else(|| refused("conflicting fix disappeared"))?;
                }
            }
        }
        Ok(logical)
    }
}

#[cfg(test)]
mod tests;
