//! Traceable model projections, not a proof that the model understood a question.
//! Admission checks completeness/anchors; blockers are derived after admission,
//! so a failing assessment is never retried merely to obtain a passing verdict.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use qboot_model::{Issue, SemanticValidator};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{FindingRecord, Severity, artifact_hash};
use crate::evidence::Verdict;

pub(crate) mod split;
pub use split::SplitReview;

pub const RULE: &str = "question-projection-v2";
pub const INSTRUCTIONS: &str = "Return question_assessment JSON for the prose lens. In question_checks cover EVERY question and contradiction by its exact zero-based JSON pointer (/questions/0 or /contradictions/0), including EVERY option once by index. Copy the exact question text into primary_axis; do not paraphrase, broaden or reinterpret the asked matter. Answer precisely that question. For a question beginning Who, primary_answer labels must name only the people, groups or roles responsible for the asked action. Use short role noun phrases, not action descriptions, capabilities, interaction models or login/viewing conditions. Reuse identical role labels whenever two choices assign the same people; their different actions or extra permissions cannot make those people different. For each option project only its answer on that axis as primary_answer, an array of short literal labels copied from that SAME option (case-insensitive matches allowed). Reuse the same labels for the same primary answer across options. An actor-set choice may have several labels; conjunction alone is not an extra decision. In extra_commitments quote exact option-local text for each additional unsettled permission, mechanism or policy bundled with the primary answer; explain the added decision. Do not list context already settled in the supplied inputs as an added decision. Distinct options giving the same primary answer while varying an additional decision need repair. Keep proposed tradeoffs separate from claims of settled owner intent. Give ruling pass, repair or uncertain, and a plain-English explanation. Empty findings does not replace these checks. An honest failing or uncertain assessment is valid output; do not relabel it merely to obtain pass. Use empty question_checks only if the artifact contains no decisions. Report genuine defects only.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AssessmentRecord {
    pub call_id: String,
    pub artifact_hash: String,
    pub inputs_hash: String,
    pub response_hash: String,
    pub rule: String,
    pub schema_hash: String,
    /// Actual admitted response. In split mode this is the projection wire value;
    /// the separate prose call is retained in split_review, never synthesized here.
    pub response_json: String,
    pub derived_checks: Vec<String>,
    /// A single original candidate pointer; absent for legacy full-batch review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub question_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub split_review: Option<SplitReview>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assessment {
    question_checks: Vec<QuestionCheck>,
    lens: String,
    findings: Vec<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestionCheck {
    question_path: String,
    primary_axis: String,
    options: Vec<OptionCheck>,
    ruling: String,
    explanation: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionCheck {
    index: usize,
    primary_answer: Vec<String>,
    extra_commitments: Vec<Commitment>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commitment {
    excerpt: String,
    decision: String,
}

fn questions(artifact: &Value) -> BTreeMap<String, &Value> {
    ["questions", "contradictions"]
        .into_iter()
        .flat_map(|key| {
            artifact
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .enumerate()
                .map(move |(i, q)| (format!("/{key}/{i}"), q))
        })
        .collect()
}
fn label(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Schema validation runs first in Client. This check never decides semantic
/// truth, and deliberately admits duplicate projections and negative rulings.
pub struct Check<'a>(pub &'a Value);
impl SemanticValidator<Value> for Check<'_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        check_assessment(value, self.0, None)
    }
}

pub(crate) struct ScopedCheck<'a>(pub &'a Value, pub &'a str);
impl SemanticValidator<Value> for ScopedCheck<'_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        check_assessment(value, self.0, Some(self.1))
    }
}

fn check_assessment(value: &Value, artifact: &Value, selected: Option<&str>) -> Vec<Issue> {
    let mut issues: Vec<_> = crate::validators::review_findings(value, "prose")
        .into_iter()
        .map(|i| Issue::new(i.path, i.message))
        .collect();
    let parsed = match serde_json::from_value::<Assessment>(value.clone()) {
        Ok(a) => a,
        Err(e) => {
            issues.push(Issue::new("/question_checks", e.to_string()));
            return issues;
        }
    };
    let mut expected = questions(artifact);
    if let Some(path) = selected {
        if !expected.contains_key(path) {
            return vec![Issue::new(
                path,
                "the selected review question does not exist",
            )];
        }
        expected.retain(|p, _| p == path);
    }
    let mut seen = BTreeSet::new();
    for q in &parsed.question_checks {
        let path = &q.question_path;
        let Some(options) = expected
            .get(path)
            .and_then(|q| q.get("options"))
            .and_then(Value::as_array)
        else {
            issues.push(Issue::new(path, "assessment refers to an absent decision"));
            continue;
        };
        if !seen.insert(path.clone()) {
            issues.push(Issue::new(path, "decision assessed twice"));
        }
        if expected
            .get(path)
            .and_then(|q| q.get("question"))
            .and_then(Value::as_str)
            != Some(q.primary_axis.as_str())
        {
            issues.push(Issue::new(path, "primary_axis must copy the exact question text, without broadening or paraphrasing it"));
        }
        if q.primary_axis.trim().is_empty() || q.explanation.trim().is_empty() {
            issues.push(Issue::new(path, "axis and explanation must contain words"));
        }
        let mut indices = BTreeSet::new();
        for o in &q.options {
            let Some(option) = options.get(o.index).and_then(Value::as_str) else {
                issues.push(Issue::new(path, "assessment refers to an absent option"));
                continue;
            };
            if !indices.insert(o.index) {
                issues.push(Issue::new(path, "option assessed twice"));
            }
            if o.primary_answer.is_empty()
                || o.primary_answer
                    .iter()
                    .any(|s| s.trim().is_empty() || !label(option).contains(&label(s)))
            {
                issues.push(Issue::new(
                    path,
                    "each primary label must quote its own option (case/whitespace folded)",
                ));
            }
            for extra in &o.extra_commitments {
                if extra.excerpt.trim().is_empty()
                    || !option.contains(&extra.excerpt)
                    || extra.decision.trim().is_empty()
                {
                    issues.push(Issue::new(path, "added decisions need an exact nonempty quotation from their own option and an explanation"));
                }
            }
        }
        if indices.len() != options.len() {
            issues.push(Issue::new(path, "assess every option exactly once"));
        }
    }
    if seen != expected.keys().cloned().collect() {
        issues.push(Issue::new(
            "/question_checks",
            "assess every question and contradiction exactly once",
        ));
    }
    issues
}

/// A conservative output-space preflight, not a guarantee of model compliance.
/// Never trim a decision or omit a contradiction to fit a review response.
pub fn output_reserve(artifact: &Value) -> u32 {
    questions(artifact).values().fold(256u32, |total, q| {
        total.saturating_add(160).saturating_add(
            u32::try_from(
                q.get("options")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len),
            )
            .unwrap_or(u32::MAX)
            .saturating_mul(128),
        )
    })
}

pub(crate) fn question_output_reserve(artifact: &Value, path: &str) -> Result<u32, String> {
    let expected = questions(artifact);
    let q = expected
        .get(path)
        .ok_or("the selected review question does not exist")?;
    Ok(output_reserve(&serde_json::json!({"questions":[q]})))
}

/// Called only for an admitted response. These findings describe what the
/// model's recorded projection says, rather than claiming semantic certainty.
pub fn derive(
    value: &Value,
    artifact: &Value,
    inputs: &str,
    call_id: &str,
) -> Result<(AssessmentRecord, Vec<FindingRecord>), String> {
    derive_scoped(value, artifact, inputs, call_id, None)
}

pub(crate) fn derive_question(
    value: &Value,
    artifact: &Value,
    inputs: &str,
    call_id: &str,
    path: &str,
) -> Result<(AssessmentRecord, Vec<FindingRecord>), String> {
    derive_scoped(value, artifact, inputs, call_id, Some(path))
}

/// Recheck the retained response, not just its declared pass/hash fields.
/// Used only for feature question units, with their original candidate pointer.
pub(crate) fn require_passing_unit(
    record: &AssessmentRecord,
    artifact: &Value,
    inputs: &str,
    active_ids: &BTreeSet<String>,
    source_literals: &[String],
) -> Result<(), crate::error::CoreError> {
    let refused = |message: String| {
        crate::error::CoreError::Refused(format!("feature question evidence: {message}"))
    };
    let path = record
        .question_path
        .as_deref()
        .ok_or_else(|| refused("missing original question pointer".into()))?;
    if record.call_id.is_empty()
        || record.call_id.len() > 160
        || record.response_json.len() > 256 * 1024
    {
        return Err(refused("invalid retained identity or response size".into()));
    }
    let response: Value =
        serde_json::from_str(&record.response_json).map_err(|e| refused(e.to_string()))?;
    let (derived, findings) =
        derive_question(&response, artifact, inputs, &record.call_id, path).map_err(refused)?;
    if &derived != record
        || findings
            .iter()
            .any(|finding| finding.blocks() || finding.asks())
    {
        return Err(refused(
            "the recorded projection or original bindings do not pass".into(),
        ));
    }
    let docs = super::question_documents(artifact, path)?;
    let mut context = super::evidence_context(&docs, inputs, active_ids);
    context.source_literals = source_literals.to_vec();
    super::augment_literal_evidence(&mut context, artifact, None, Some(path));
    let check = super::feature_admission::wrap(
        "feature_design",
        Box::new(ScopedCheck(artifact, path)),
        &context,
        super::DOCUMENT_EVIDENCE,
        Some(super::feature_admission::Projection {
            artifact,
            inputs,
            path: Some(path),
        }),
    );
    if !check.validate(&response).is_empty()
        || response["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|f| f["severity"] == "blocking")
    {
        return Err(refused(
            "the retained question response has invalid or blocking evidence".into(),
        ));
    }
    Ok(())
}

fn derive_scoped(
    value: &Value,
    artifact: &Value,
    inputs: &str,
    call_id: &str,
    selected: Option<&str>,
) -> Result<(AssessmentRecord, Vec<FindingRecord>), String> {
    static SCHEMAS: OnceLock<Result<qboot_model::SchemaStore, String>> = OnceLock::new();
    let schemas = SCHEMAS
        .get_or_init(|| qboot_model::SchemaStore::builtin().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(Clone::clone)?;
    if !schemas
        .validate("question_assessment", value)
        .ok_or("assessment schema missing")?
        .is_empty()
        || !check_assessment(value, artifact, selected).is_empty()
    {
        return Err("cannot derive blockers from an unadmitted question assessment".into());
    }
    let schema = schemas
        .bundled("question_assessment")
        .ok_or("assessment schema missing")?;
    let mut findings = Vec::new();
    if let Ok(a) = serde_json::from_value::<Assessment>(value.clone()) {
        // lens and findings are independently checked by the normal review path.
        let _ = (&a.lens, &a.findings);
        for q in a.question_checks {
            let mut primary = BTreeSet::new();
            let mut add = |code: &str, claim: String| {
                findings.push(FindingRecord {
                    refinement_call_ids: Vec::new(),
                lens: "prose".into(), call_id: call_id.into(), severity: Severity::Blocking,
                claim, evidence_kind: "check".into(), evidence: format!("check {code}"),
                excerpt: None, verdict: Verdict::Verified, counterexample_json: None,
                fix: Some("Separate unsettled decisions and offer distinct answers to the question being asked.".into()),
                question: None, question_prompt: None,
            })
            };
            for o in &q.options {
                let answer: BTreeSet<_> = o.primary_answer.iter().map(|s| label(s)).collect();
                if !primary.insert(answer) {
                    add(
                        "question_projection.duplicate_primary",
                        format!(
                            "Model projection for {} groups option {} with an earlier option on the same primary answer ({}).",
                            q.question_path, o.index, q.primary_axis
                        ),
                    );
                }
                if !o.extra_commitments.is_empty() {
                    add(
                        "question_projection.extra_decision",
                        format!(
                            "Model projection for {} option {} declares additional decisions: {}",
                            q.question_path,
                            o.index,
                            o.extra_commitments
                                .iter()
                                .map(|e| format!("{}: {}", e.excerpt, e.decision))
                                .collect::<Vec<_>>()
                                .join("; ")
                        ),
                    );
                }
            }
            if q.ruling != "pass" {
                add(
                    "question_projection.unresolved",
                    format!(
                        "Model projection for {} rules {}: {}",
                        q.question_path, q.ruling, q.explanation
                    ),
                );
            }
        }
    }
    let derived_checks: BTreeSet<_> = findings
        .iter()
        .filter_map(|f| f.evidence.strip_prefix("check ").map(str::to_string))
        .collect();
    Ok((
        AssessmentRecord {
            call_id: call_id.into(),
            artifact_hash: artifact_hash(artifact),
            inputs_hash: crate::hash::sha256_hex(inputs.as_bytes()),
            response_hash: artifact_hash(value),
            rule: if selected.is_some() {
                format!("{RULE}/question-unit-v1")
            } else {
                RULE.into()
            },
            schema_hash: artifact_hash(schema),
            response_json: value.to_string(),
            derived_checks: derived_checks.into_iter().collect(),
            question_path: selected.map(str::to_string),
            split_review: None,
        },
        findings,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    fn artifact() -> Value {
        json!({"questions":[{"question":"Who can approve?","options":["Author", "Reviewer", "Author and Reviewer"]}],"contradictions":[]})
    }
    fn assessment() -> Value {
        json!({"lens":"prose","findings":[],"question_checks":[{
            "question_path":"/questions/0", "primary_axis":"Who can approve?",
            "options":[
                {"index":0,"primary_answer":["Author"],"extra_commitments":[]},
                {"index":1,"primary_answer":["Reviewer"],"extra_commitments":[]},
                {"index":2,"primary_answer":["Reviewer", "Author"],"extra_commitments":[]}
            ],"ruling":"pass","explanation":"Three distinct approver sets."}]})
    }
    fn admitted(v: &Value, a: &Value) -> bool {
        qboot_model::SchemaStore::builtin()
            .unwrap()
            .validate("question_assessment", v)
            .unwrap()
            .is_empty()
            && Check(a).validate(v).is_empty()
    }
    #[test]
    fn a_question_unit_requires_exact_selected_coverage_and_binds_the_whole_candidate() {
        let mut whole = artifact();
        let duplicate = whole["questions"][0].clone();
        whole["questions"].as_array_mut().unwrap().push(duplicate);
        let mut response = assessment();
        response["question_checks"][0]["question_path"] = "/questions/1".into();
        assert!(
            ScopedCheck(&whole, "/questions/1")
                .validate(&response)
                .is_empty()
        );
        assert!(!Check(&whole).validate(&response).is_empty());
        for path in ["/questions/0", "/questions/2", "/questions/../0"] {
            assert!(
                !ScopedCheck(&whole, path).validate(&response).is_empty(),
                "{path}"
            );
        }
        let (record, findings) = derive_question(
            &response,
            &whole,
            "complete approved inputs",
            "call-unit",
            "/questions/1",
        )
        .unwrap();
        assert!(findings.is_empty());
        assert_eq!(record.question_path.as_deref(), Some("/questions/1"));
        assert_eq!(record.artifact_hash, artifact_hash(&whole));
        assert!(question_output_reserve(&whole, "/questions/1").unwrap() < output_reserve(&whole));
        assert!(question_output_reserve(&whole, "/questions/2").is_err());
        let (legacy, _) = derive(&assessment(), &artifact(), "inputs", "legacy").unwrap();
        assert!(
            serde_json::to_value(legacy)
                .unwrap()
                .get("questionPath")
                .is_none()
        );
    }
    #[test]
    fn sets_and_conjunctions_are_allowed_and_passing_witness_is_complete() {
        let a = artifact();
        let v = assessment();
        assert!(admitted(&v, &a));
        let (record, findings) = derive(&v, &a, "settled inputs", "call-a").unwrap();
        assert!(findings.is_empty());
        assert_eq!(
            serde_json::from_str::<Value>(&record.response_json).unwrap(),
            v
        );
        assert_eq!(record.artifact_hash, artifact_hash(&a));
        assert_eq!(record.response_hash, artifact_hash(&v));
        assert_eq!(record.rule, RULE);
    }
    #[test]
    fn every_decision_and_option_must_be_present_with_local_literal_anchors() {
        let a = artifact();
        let good = assessment();
        let mut bad = Vec::new();
        let mut v = good.clone();
        v["question_checks"] = json!([]);
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["options"]
            .as_array_mut()
            .unwrap()
            .pop();
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["options"][1]["index"] = json!(0);
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["options"][1]["index"] = json!(5);
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["options"][0]["primary_answer"] = json!(["Reviewer"]);
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["options"][0]["extra_commitments"] =
            json!([{"excerpt":"invented text","decision":"Invented policy"}]);
        bad.push(v);
        let mut v = good.clone();
        let copy = v["question_checks"][0].clone();
        v["question_checks"].as_array_mut().unwrap().push(copy);
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["primary_axis"] = json!("  ");
        bad.push(v);
        let mut v = good.clone();
        v["question_checks"][0]["options"][0]["primary_answer"] = json!([" "]);
        bad.push(v);
        for v in bad {
            assert!(!admitted(&v, &a), "{v}");
        }
        let mut a = a;
        a["contradictions"] = json!([{"options":["Keep", "Change"]}]);
        assert!(!admitted(&good, &a), "contradiction cannot be omitted");
    }
    #[test]
    fn declared_pass_cannot_hide_duplicate_answers_or_extra_decisions() {
        let a = json!({"questions":[{"question":"Who approves?","options":["Reviewer approves; export is enabled", "Reviewer approves; export is disabled"]}],"contradictions":[]});
        let v = json!({"lens":"prose","findings":[],"question_checks":[{
            "question_path":"/questions/0","primary_axis":"Who approves?",
            "options":[
                {"index":0,"primary_answer":["Reviewer"],"extra_commitments":[{"excerpt":"export is enabled","decision":"Export permission"}]},
                {"index":1,"primary_answer":["reviewer"],"extra_commitments":[]}
            ],"ruling":"pass","explanation":"Claimed passing, but projection says otherwise."}]});
        assert!(
            admitted(&v, &a),
            "negative results must be admitted without coaching/retry"
        );
        let (record, findings) = derive(&v, &a, "inputs", "call-b").unwrap();
        assert_eq!(
            record.derived_checks,
            vec![
                "question_projection.duplicate_primary",
                "question_projection.extra_decision"
            ]
        );
        assert_eq!(findings.len(), 2);
        assert!(findings.iter().all(FindingRecord::blocks));
        let context = crate::evidence::EvidenceContext {
            source_literals: Vec::new(),
            docs: vec![],
            active_ids: BTreeSet::new(),
            in_scope: BTreeSet::new(),
            cited: BTreeSet::new(),
            inputs: String::new(),
            failing_checks: record.derived_checks,
        };
        assert_eq!(
            crate::evidence::verify(
                &json!({"kind":"check","check":"question_projection.duplicate_primary"}),
                &context
            ),
            Verdict::Verified
        );
        assert!(matches!(
            crate::evidence::verify(
                &json!({"kind":"check","check":"question_projection.unresolved"}),
                &context
            ),
            Verdict::Dropped(_)
        ));
    }
    #[test]
    fn uncertain_is_a_blocker_not_an_invalid_output() {
        let a = artifact();
        let mut v = assessment();
        v["question_checks"][0]["ruling"] = json!("uncertain");
        assert!(admitted(&v, &a));
        let (_, findings) = derive(&v, &a, "inputs", "call-c").unwrap();
        assert_eq!(findings.len(), 1);
        assert!(findings[0].blocks());
    }

    #[test]
    fn a_projection_cannot_rewrite_the_asked_question_as_a_broader_matter() {
        let a = json!({"questions":[{"question":"Who approves a change?","options":["Author", "Reviewer"]}],"contradictions":[]});
        let v = json!({"lens":"prose","findings":[],"question_checks":[{
            "question_path":"/questions/0","primary_axis":"the change interaction model",
            "options":[
                {"index":0,"primary_answer":["Author"],"extra_commitments":[]},
                {"index":1,"primary_answer":["Reviewer"],"extra_commitments":[]}
            ],"ruling":"pass","explanation":"A complete but differently framed projection."}]});
        assert!(
            !admitted(&v, &a),
            "the assessment must be bound to the exact question, not a paraphrased broader decision"
        );
    }
    #[test]
    fn repeated_settled_context_is_allowed_and_large_batches_are_not_trimmed() {
        let a = json!({"questions":[{"question":"Who can approve?","options":["Author signs in and approves", "Reviewer signs in and approves"]}],"contradictions":[]});
        let mut v = assessment();
        v["question_checks"][0]["options"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(admitted(&v, &a));
        let (r, f) = derive(&v, &a, "All approvers must sign in.", "call-d").unwrap();
        assert!(f.is_empty());
        assert!(r.derived_checks.is_empty());
        let mut a = a;
        a["contradictions"] = json!(
            (0..10)
                .map(|_| json!({"options":["Keep", "Change", "Ask"]}))
                .collect::<Vec<_>>()
        );
        assert!(output_reserve(&a) > 4000);
    }
}
