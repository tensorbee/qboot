//! Framing shared by every newly generated operator decision.
//! Model reasons are explicit; canonical why retains impact and reason verbatim.
//! Choices are suggestions; only an explicit answer resolves a question.
use crate::validators::SemanticIssue;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A narrow review task. A verified quotation anchors a finding; it does not
/// mechanically prove the finding's semantic reasoning.
pub fn review_instructions(lens: &str) -> &'static str {
    match lens {
        "faithfulness" => {
            "For this operator question, inspect the question, every option, why and recommendation_reason. Try to construct a scenario that satisfies every settled input while a claimed factual deduction in why or recommendation_reason is false. Missing information and provisional assumptions are not prohibitions or confirmed owner intent. A recommendation may propose a tradeoff; do not require the preferred choice itself to be entailed, or replace it with an invented opposite. If a concrete scenario exposes an unsupported inference, quote the exact challenged candidate passage using excerpt evidence and describe the scenario in claim. A hypothetical scenario is reasoning, not a new source fact. Do not fabricate an opposite source quotation or use executable-code counterexample evidence. Suggest separating the inference from known facts, without deciding new product behaviour. Report genuine defects only, in plain English."
        }
        "prose" => {
            "For this operator question, identify the single matter being asked and compare every option on that matter. Try to describe an operator preference that satisfies every settled input but accepts one clause of an option while rejecting another. Also check whether two options give the same primary answer but vary an additional permission, mechanism or policy. A list of people can be one actor-set choice; the word and alone proves no defect. If a concrete combination exposes multiple decisions, quote the exact candidate passage using excerpt evidence and explain the combination in claim. Keep hypothetical reasoning separate from source facts. Suggest asking the decisions separately or varying only the asked matter; do not choose new product behaviour or a new recommended answer. Check all fields remain complete and plain English. Report genuine defects only."
        }
        _ => "",
    }
}

/// The exact question documents used by normal blind critique and replay probes.
/// Rendering data grants no acceptance or publication authority.
pub fn review_documents(value: &Value, keys: &[&str]) -> Vec<crate::review::RenderedDoc> {
    keys.iter()
        .filter_map(|key| {
            let questions = value.get(*key)?.as_array()?;
            if questions.is_empty() {
                return None;
            }
            Some(crate::review::RenderedDoc {
                name: (*key).into(),
                head: format!("# Operator decisions: {key}"),
                sections: questions
                    .iter()
                    .enumerate()
                    .map(|(i, q)| {
                        format!(
                            "## Decision {}\n{}",
                            i + 1,
                            serde_json::to_string_pretty(q).unwrap_or_default()
                        )
                    })
                    .collect(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OperatorQuestion {
    pub question: String,
    pub why: String,
    #[serde(default)]
    pub recommendation_reason: String,
    pub proposed_default: String,
    pub options: Vec<String>,
}

/// Preserve both model fields as literal canonical premise text. Old rows with
/// no separate reason keep their v1 why/fingerprint bytes unchanged.
pub fn canonical_why(impact: &str, recommendation_reason: &str) -> String {
    if recommendation_reason.is_empty() {
        return impact.to_string();
    }
    format!("{impact}\n\nWhy this is recommended: {recommendation_reason}")
}

fn safe_content(text: &str) -> bool {
    if text.contains('\0') {
        return false;
    }
    let wrapper =
        format!("<!-- qboot:question id=Q-VIS-001 -->\n{text}\n<!-- /qboot:question -->\n");
    crate::formats::markers::Marked::parse("question", &wrapper).is_ok_and(|m| {
        m.segments.len() == 1
            && m.blocks()
                .next()
                .is_some_and(|b| b.kind == "question" && b.attr("id") == Some("Q-VIS-001"))
    })
}

/// Mechanical checks only. Blind prose/meaning review establishes usefulness.
/// Never trim or normalize the persisted wording or the selected answer.
pub fn check(value: &Value, path: &str) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    let mut fail = |field: &str, message: &str| {
        issues.push(SemanticIssue {
            code: format!("operator_question.{field}"),
            path: format!("{path}/{field}"),
            message: message.into(),
        })
    };
    let text = |field: &str| value.get(field).and_then(Value::as_str).unwrap_or("");
    for field in [
        "question",
        "why",
        "recommendation_reason",
        "proposed_default",
    ] {
        let s = text(field);
        if s.trim().is_empty() || s.chars().count() > 300 {
            fail(
                field,
                "Supply nonblank plain-English wording of at most 300 characters; why must explain the decision and the recommendation.",
            );
        }
    }
    for field in [
        "question",
        "why",
        "proposed_default",
        "recommendation_reason",
        "explanation",
        "category",
    ] {
        if let Some(s) = value.get(field).and_then(Value::as_str)
            && (!safe_content(s) || (field == "category" && s.contains(['\n', '\r'])))
        {
            fail(
                field,
                "Generated wording must remain inside its question block; escape reserved qboot markers and remove NUL or multiline category labels.",
            );
        }
    }
    for field in ["options", "blocks"] {
        if value
            .get(field)
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().filter_map(Value::as_str).any(|s| !safe_content(s)))
        {
            fail(
                field,
                "Generated choices and block references must not contain reserved qboot markers or NUL.",
            );
        }
    }
    let options = value.get("options").and_then(Value::as_array);
    let labels: Vec<&str> = options
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if options.is_none_or(|a| !(2..=6).contains(&a.len()) || a.len() != labels.len())
        || labels
            .iter()
            .any(|s| s.trim().is_empty() || *s != s.trim() || s.chars().count() > 300)
        || labels.iter().enumerate().any(|(i, s)| {
            labels[..i]
                .iter()
                .any(|earlier| earlier.eq_ignore_ascii_case(s))
        })
    {
        fail(
            "options",
            "Offer two to six nonblank choices without surrounding whitespace or case-insensitive duplicates. Free-text entry is provided separately by qboot.",
        );
    }
    if !labels.contains(&text("proposed_default")) {
        fail(
            "proposed_default",
            "Recommend exactly one of the offered choices, using its exact wording. The operator must still submit an answer.",
        );
    }
    issues
}

pub fn check_array(value: &Value, key: &str) -> Vec<SemanticIssue> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .flat_map(|(i, q)| check(q, &format!("/{key}/{i}")))
        .collect()
}
