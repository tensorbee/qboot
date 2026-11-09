//! Feature critics must supply admissible evidence before their call completes.
//! Invalid evidence uses bounded output retry; valid negative reviews are admitted.
use qboot_model::{Issue, SemanticValidator};
use serde_json::Value;

use super::question_assessment;
use crate::evidence::{EvidenceContext, Verdict};

pub(super) struct Projection<'a> {
    pub artifact: &'a Value,
    pub inputs: &'a str,
    pub path: Option<&'a str>,
}

struct Check<'a> {
    base: Box<dyn SemanticValidator<Value> + 'a>,
    context: &'a EvidenceContext,
    kinds: &'a [&'a str],
    projection: Option<Projection<'a>>,
}

pub(super) fn wrap<'a>(
    kind: &str,
    base: Box<dyn SemanticValidator<Value> + 'a>,
    context: &'a EvidenceContext,
    kinds: &'a [&'a str],
    projection: Option<Projection<'a>>,
) -> Box<dyn SemanticValidator<Value> + 'a> {
    if super::feature_kind(kind) {
        Box::new(Check {
            base,
            context,
            kinds,
            projection,
        })
    } else {
        base
    }
}

impl SemanticValidator<Value> for Check<'_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        let mut issues = self.base.validate(value);
        if self.projection.is_some() && !issues.is_empty() {
            return issues;
        }
        let mut context = self.context.clone();
        if let Some(p) = &self.projection {
            // Reuse the exact response-bound derivation. This temporary record is
            // discarded; only the admitted call is recorded with its real call ID.
            let derived = match p.path {
                Some(path) => question_assessment::derive_question(
                    value,
                    p.artifact,
                    p.inputs,
                    "admission-only",
                    path,
                ),
                None => question_assessment::derive(value, p.artifact, p.inputs, "admission-only"),
            };
            match derived {
                Ok((record, _)) => context.failing_checks = record.derived_checks,
                Err(message) => return vec![Issue::new("/question_checks", message)],
            }
        }
        // Whole-feature feedback includes independent evidence defects even when
        // a resolution field is invalid. Do not spend a bounded retry teaching
        // only the first defect. Projection-derived checks retain their original
        // admission boundary above; an invalid projection lends no check evidence.
        issues.extend(value["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(n, finding)| {
                let evidence = &finding["evidence"];
                let kind = evidence["kind"].as_str().unwrap_or_default();
                let verdict = if self.kinds.contains(&kind) {
                    crate::evidence::verify(evidence, &context)
                } else {
                    Verdict::Dropped("this evidence kind is not allowed in this feature unit".into())
                };
                match verdict {
                    Verdict::Verified => None,
                    Verdict::Dropped(reason) => Some(Issue::new(
                        format!("/findings/{n}/evidence"),
                        format!("Evidence does not verify: {reason}. Use exact text from this unit or a permitted active ID/current check. Preserve valid findings and their severity; this retry requests admissible evidence, not a passing verdict."),
                    )),
                }
            })
        );
        issues
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use qboot_model::NoValidation;
    use serde_json::json;

    fn context() -> EvidenceContext {
        EvidenceContext {
            source_literals: Vec::new(),
            docs: vec![(
                "artifact".into(),
                "The library returns a sum for every input.".into(),
            )],
            active_ids: ["R-CON-001".into()].into(),
            in_scope: ["R-CON-001".into()].into(),
            cited: Default::default(),
            inputs: "Return the exact sum when representable.".into(),
            failing_checks: vec![],
        }
    }
    fn finding() -> Value {
        json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"The universal claim exceeds its input.","evidence":{"kind":"contradiction","excerpt":"The library returns a sum for every input.","against":"Return the exact sum when representable."},"fix":"Bound the claim to representable results."}]})
    }

    #[test]
    fn a_resolution_conflict_does_not_hide_invalid_evidence_in_the_same_critic_response() {
        let value: Value = serde_json::from_str(include_str!(
            "../../../qboot-testkit/fixtures/feature_reviews/qwen-classification-invented-domain.json"
        ))
        .unwrap();
        let mut context = context();
        context.cited.insert("R-CON-001".into());
        let check = wrap(
            "feature_assurance_classification",
            Box::new(crate::review::LensCheck("faithfulness".into())),
            &context,
            super::super::DOCUMENT_EVIDENCE,
            None,
        );
        let original = value.clone();
        let issues = check.validate(&value);
        assert!(issues.iter().any(|issue| issue.path == "/findings/0/fix"));
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == "/findings/0/evidence"),
            "The same bounded retry must learn that R-CON-001 is already cited: {issues:?}"
        );
        assert_eq!(
            value, original,
            "Admission never repairs or drops findings."
        );
        let legacy = wrap(
            "spec_draft",
            Box::new(crate::review::LensCheck("faithfulness".into())),
            &context,
            super::super::DOCUMENT_EVIDENCE,
            None,
        );
        assert_eq!(
            legacy.validate(&value).len(),
            1,
            "Legacy rules are unchanged."
        );
    }

    #[test]
    fn literal_negative_evidence_is_admitted_without_rewriting_severity() {
        let context = context();
        let check = wrap(
            "feature_design",
            Box::new(NoValidation),
            &context,
            &["contradiction"],
            None,
        );
        for severity in ["blocking", "major", "minor"] {
            let mut value = finding();
            value["findings"][0]["severity"] = severity.into();
            let original = value.clone();
            assert!(check.validate(&value).is_empty());
            assert_eq!(value, original);
        }
    }

    #[test]
    fn invalid_literals_and_disallowed_evidence_are_rejected_only_for_feature_reviews() {
        let context = context();
        let mut bad = finding();
        bad["findings"][0]["evidence"]["against"] =
            "R-CON-001 text: an invented analysis of source policy.".into();
        for kind in ["feature_design", "spec_draft", "question_batch"] {
            let check = wrap(
                kind,
                Box::new(NoValidation),
                &context,
                &["contradiction"],
                None,
            );
            assert_eq!(check.validate(&bad).is_empty(), kind != "feature_design");
        }
        let check = wrap(
            "feature_design",
            Box::new(NoValidation),
            &context,
            &["excerpt"],
            None,
        );
        assert!(!check.validate(&finding()).is_empty());
    }

    #[test]
    fn another_question_cannot_supply_an_excerpt_for_this_unit() {
        let context = context();
        let value = json!({"lens":"prose","findings":[{"severity":"blocking","claim":"Another question has a defect.","evidence":{"kind":"excerpt","doc":"artifact","excerpt":"Which delivery mode is needed?"},"fix":"Clarify that question."}]});
        let check = wrap(
            "feature_design",
            Box::new(NoValidation),
            &context,
            &["excerpt"],
            None,
        );
        assert!(!check.validate(&value).is_empty());
    }

    #[test]
    fn valid_negative_projections_are_admitted_but_checks_cannot_be_borrowed() {
        let artifact =
            json!({"questions":[{"question":"Who approves?","options":["Owner","Reviewer"]}]});
        let mut context = context();
        context.docs = vec![("artifact".into(), artifact["questions"][0].to_string())];
        context.failing_checks = vec!["question_projection.unresolved".into()];
        let check = wrap(
            "feature_design",
            Box::new(question_assessment::ScopedCheck(&artifact, "/questions/0")),
            &context,
            &["check"],
            Some(Projection {
                artifact: &artifact,
                inputs: &context.inputs,
                path: Some("/questions/0"),
            }),
        );
        let mut response = json!({"lens":"prose","findings":[{"severity":"blocking","claim":"The projection is uncertain.","evidence":{"kind":"check","check":"question_projection.unresolved"},"fix":"Clarify the unresolved question."}],"question_checks":[{"question_path":"/questions/0","primary_axis":"Who approves?","options":[{"index":0,"primary_answer":["Owner"],"extra_commitments":[]},{"index":1,"primary_answer":["Reviewer"],"extra_commitments":[]}],"ruling":"uncertain","explanation":"The decision is not settled."}]});
        assert!(
            check.validate(&response).is_empty(),
            "a genuine negative is valid, not an invitation to retry until pass"
        );
        response["question_checks"][0]["ruling"] = "pass".into();
        assert!(
            !check.validate(&response).is_empty(),
            "the old context check must not bless this response's invented failing check"
        );
    }
}
