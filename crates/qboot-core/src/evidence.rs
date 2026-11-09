//! Verifying review evidence (spec/15 §5.1): a finding counts only if qboot can check it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::formats::trace::is_id;

/// What evidence is checked against.
#[derive(Clone)]
pub struct EvidenceContext {
    /// The artifact as the reviewer saw it, one entry per document: (doc name, text).
    pub docs: Vec<(String, String)>,
    /// IDs that exist and are active (requirements, assumptions, ADRs, ACs, transitions).
    pub active_ids: BTreeSet<String>,
    /// IDs the artifact must honour (its inputs): `missing_id` must be one of these.
    pub in_scope: BTreeSet<String>,
    /// IDs the artifact cites.
    pub cited: BTreeSet<String>,
    /// What the artifact must honour, as the reviewer saw it: the second
    /// excerpt of a contradiction may quote it ("a statement and an input
    /// conflict", spec/15 §5.2).
    pub inputs: String,
    /// Exact decoded string values from an engine-owned structured input packet.
    /// Separate values are never joined; only contradiction `against` may quote them.
    pub source_literals: Vec<String>,
    /// Deterministic checks failing now (gate ids such as `G5`, or check codes such as `spec_draft.unknown_trace`).
    pub failing_checks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", content = "reason", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Verdict {
    Verified,
    Dropped(String),
}

/// An excerpt must be at least this long after [`normalise`], or it is too easy to fake.
const MIN_EXCERPT: usize = 8;

/// Whitespace-normalised text: runs of whitespace become one space, trimmed.
pub fn normalise(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut spaced = false;
    for c in text.chars() {
        if c.is_whitespace() {
            spaced = !out.is_empty();
            continue;
        }
        if spaced {
            out.push(' ');
            spaced = false;
        }
        out.push(c);
    }
    out
}

/// Verify one finding's `evidence` object (the JSON of `review_findings.findings[i].evidence`).
pub fn verify(evidence: &Value, ctx: &EvidenceContext) -> Verdict {
    if !evidence.is_object() {
        return dropped("the evidence is not an object");
    }
    let Some(kind) = json_str(evidence, "kind") else {
        return dropped("the evidence has no kind");
    };
    match kind {
        "excerpt" => verify_excerpt(evidence, ctx),
        "contradiction" => verify_contradiction(evidence, ctx),
        "missing_id" => verify_missing_id(evidence, ctx),
        "counterexample" => {
            dropped("counterexamples apply only to code, which is not reviewed yet")
        }
        "check" => verify_check(evidence, ctx),
        other => Verdict::Dropped(format!(
            "the evidence kind \"{other}\" is not one qboot can check"
        )),
    }
}

fn verify_excerpt(evidence: &Value, ctx: &EvidenceContext) -> Verdict {
    let (Some(doc), Some(excerpt)) = (json_str(evidence, "doc"), json_str(evidence, "excerpt"))
    else {
        return dropped("excerpt evidence needs a doc and an excerpt");
    };
    match locate_reason(excerpt, &texts_for(ctx, Some(doc))) {
        Some(reason) => Verdict::Dropped(reason),
        None => Verdict::Verified,
    }
}

fn verify_contradiction(evidence: &Value, ctx: &EvidenceContext) -> Verdict {
    let Some(excerpt) = json_str(evidence, "excerpt") else {
        return dropped("contradiction evidence needs an excerpt");
    };
    if let Some(reason) = locate_reason(excerpt, &texts_for(ctx, None)) {
        return Verdict::Dropped(reason);
    }
    let Some(against) = json_str(evidence, "against") else {
        return dropped("contradiction evidence needs an against value");
    };
    if is_evidence_id(against) {
        if ctx.active_ids.contains(against) {
            return Verdict::Verified;
        }
        return dropped(&format!("the id \"{against}\" is not active"));
    }
    if normalise(excerpt) == normalise(against) {
        return dropped("the two excerpts are the same");
    }
    let mut texts = texts_for(ctx, None);
    texts.push(ctx.inputs.as_str());
    texts.extend(ctx.source_literals.iter().map(String::as_str));
    match locate_reason(against, &texts) {
        Some(reason) => Verdict::Dropped(reason),
        None => Verdict::Verified,
    }
}

fn verify_missing_id(evidence: &Value, ctx: &EvidenceContext) -> Verdict {
    let Some(id) = json_str(evidence, "id") else {
        return dropped("missing_id evidence needs an id");
    };
    if !ctx.active_ids.contains(id) {
        return dropped(&format!("the id \"{id}\" is not active"));
    }
    if !ctx.in_scope.contains(id) {
        return dropped(&format!("the id \"{id}\" is not in scope"));
    }
    if ctx.cited.contains(id) {
        return dropped(&format!("the id \"{id}\" is already cited"));
    }
    Verdict::Verified
}

fn verify_check(evidence: &Value, ctx: &EvidenceContext) -> Verdict {
    let Some(check) = json_str(evidence, "check") else {
        return dropped("check evidence needs a check");
    };
    if ctx
        .failing_checks
        .iter()
        .any(|failing| check_hits(check, failing))
    {
        Verdict::Verified
    } else {
        dropped(&format!("the check {check} passes"))
    }
}

/// `check` equals `failing` (case-insensitive), or is a prefix of it followed by `.`.
fn check_hits(check: &str, failing: &str) -> bool {
    if failing.eq_ignore_ascii_case(check) {
        return true;
    }
    strip_ignore_ascii_case(failing, check).is_some_and(|rest| rest.starts_with('.'))
}

fn strip_ignore_ascii_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut rest = text.chars();
    for expected in prefix.chars() {
        let got = rest.next()?;
        if !got.eq_ignore_ascii_case(&expected) {
            return None;
        }
    }
    Some(rest.as_str())
}

fn locate_reason(excerpt: &str, texts: &[&str]) -> Option<String> {
    let needle = normalise(excerpt);
    if needle.chars().count() < MIN_EXCERPT {
        return Some(format!(
            "the excerpt \"{needle}\" is shorter than 8 characters"
        ));
    }
    let found = texts
        .iter()
        .any(|text| normalise(text).contains(needle.as_str()));
    if found {
        None
    } else {
        Some(format!("the excerpt \"{needle}\" is not in the artifact"))
    }
}

/// Texts to search. A named doc limits the search to name matches; when nothing
/// matches the name, every document is searched. `None` always searches all.
fn texts_for<'a>(ctx: &'a EvidenceContext, doc: Option<&str>) -> Vec<&'a str> {
    if let Some(doc) = doc {
        let matched: Vec<&str> = ctx
            .docs
            .iter()
            .filter(|(name, _)| doc_names_match(name, doc))
            .map(|(_, text)| text.as_str())
            .collect();
        if !matched.is_empty() {
            return matched;
        }
    }
    ctx.docs.iter().map(|(_, text)| text.as_str()).collect()
}

/// Doc names compare trimmed and case-insensitive. A path matches its file name
/// (`docs/vision.md` vs `vision.md`) and its stem (`docs/vision.md` vs `vision`).
fn doc_names_match(stored: &str, requested: &str) -> bool {
    let stored = stored.trim();
    let requested = requested.trim();
    if stored.eq_ignore_ascii_case(requested) {
        return true;
    }
    let stored_file = file_name(stored);
    let requested_file = file_name(requested);
    if stored_file.eq_ignore_ascii_case(requested)
        || requested_file.eq_ignore_ascii_case(stored)
        || (!stored_file.is_empty() && stored_file.eq_ignore_ascii_case(requested_file))
    {
        return true;
    }
    let stored_stem = file_stem(stored_file);
    let requested_stem = file_stem(requested_file);
    stored_stem.eq_ignore_ascii_case(requested) || requested_stem.eq_ignore_ascii_case(stored)
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn file_stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => stem,
        _ => name,
    }
}

/// An id `against` may cite: a trace id, `STORY-NNN/ACn`, or `transition:<diagram>/<id>`.
fn is_evidence_id(value: &str) -> bool {
    is_id(value) || is_local_ac(value) || is_story_ac(value) || is_transition_ref(value)
}

fn is_local_ac(value: &str) -> bool {
    value.strip_prefix("AC").is_some_and(|digits| {
        (1..=2).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn is_story_ac(value: &str) -> bool {
    let Some((story, ac)) = value.split_once('/') else {
        return false;
    };
    let Some(n) = story.strip_prefix("STORY-") else {
        return false;
    };
    if n.len() != 3 || !n.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    is_local_ac(ac)
}

fn is_transition_ref(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("transition:") else {
        return false;
    };
    let Some((diagram, id)) = rest.split_once('/') else {
        return false;
    };
    is_diagram_slug(diagram) && is_transition_id(id)
}

fn is_diagram_slug(value: &str) -> bool {
    slug_part(value, 48, false)
}

fn is_transition_id(value: &str) -> bool {
    slug_part(value, 32, true)
}

fn slug_part(value: &str, max: usize, underscore: bool) -> bool {
    let Some(first) = value.bytes().next() else {
        return false;
    };
    if !first.is_ascii_lowercase() || value.len() > max {
        return false;
    }
    value.bytes().skip(1).all(|byte| {
        byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || byte == b'-'
            || (underscore && byte == b'_')
    })
}

fn json_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn dropped(reason: &str) -> Verdict {
    Verdict::Dropped(reason.to_string())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn ctx(
        docs: &[(&str, &str)],
        active: &[&str],
        in_scope: &[&str],
        cited: &[&str],
        failing: &[&str],
    ) -> EvidenceContext {
        let set = |items: &[&str]| items.iter().map(|item| (*item).to_string()).collect();
        EvidenceContext {
            source_literals: Vec::new(),
            docs: docs
                .iter()
                .map(|(name, text)| ((*name).to_string(), (*text).to_string()))
                .collect(),
            active_ids: set(active),
            in_scope: set(in_scope),
            cited: set(cited),
            failing_checks: failing.iter().map(|item| (*item).to_string()).collect(),
            inputs: "R-VIS-002 — Only coordinators may invite users.".into(),
        }
    }

    fn artifact() -> EvidenceContext {
        ctx(
            &[(
                "vision",
                "The user\n\napproves   documents today. The admin rejects documents.",
            )],
            &["R-VIS-001", "STORY-014/AC2", "transition:checkout/pay"],
            &["R-VIS-001"],
            &[],
            &["G5", "spec_draft.unknown_trace"],
        )
    }

    #[test]
    fn contradiction_may_quote_the_inputs_but_an_excerpt_may_not() {
        let c = artifact();
        let against_input = json!({"kind": "contradiction", "excerpt": "The admin rejects documents.",
            "against": "Only coordinators may invite users."});
        assert_eq!(verify(&against_input, &c), Verdict::Verified);
        let excerpt_of_input = json!({"kind": "excerpt", "doc": "vision",
            "excerpt": "Only coordinators may invite users."});
        assert!(matches!(verify(&excerpt_of_input, &c), Verdict::Dropped(_)));
        let first_from_input = json!({"kind": "contradiction",
            "excerpt": "Only coordinators may invite users.", "against": "The admin rejects documents."});
        assert!(matches!(verify(&first_from_input, &c), Verdict::Dropped(_)));
    }

    #[test]
    fn normalise_collapses_whitespace() {
        assert_eq!(normalise("  a \n\t b  "), "a b");
    }

    #[test]
    fn excerpt_found_despite_whitespace() {
        let found = verify(
            &json!({"kind": "excerpt", "doc": "vision", "excerpt": "user approves documents"}),
            &artifact(),
        );
        assert_eq!(found, Verdict::Verified);
    }

    #[test]
    fn excerpt_not_found() {
        let verdict = verify(
            &json!({"kind": "excerpt", "doc": "vision", "excerpt": "completely missing text"}),
            &artifact(),
        );
        assert_eq!(
            verdict,
            Verdict::Dropped(
                "the excerpt \"completely missing text\" is not in the artifact".into()
            )
        );
    }

    #[test]
    fn excerpt_is_case_sensitive() {
        let verdict = verify(
            &json!({"kind": "excerpt", "doc": "vision", "excerpt": "User Approves documents"}),
            &artifact(),
        );
        assert_eq!(
            verdict,
            Verdict::Dropped(
                "the excerpt \"User Approves documents\" is not in the artifact".into()
            )
        );
    }

    #[test]
    fn excerpt_too_short() {
        let verdict = verify(
            &json!({"kind": "excerpt", "doc": "vision", "excerpt": "1234567 "}),
            &artifact(),
        );
        assert_eq!(
            verdict,
            Verdict::Dropped("the excerpt \"1234567\" is shorter than 8 characters".into())
        );
    }

    #[test]
    fn excerpt_doc_name_matches_file_name() {
        let stored = ctx(
            &[("docs/vision.md", "The user approves documents today.")],
            &[],
            &[],
            &[],
            &[],
        );
        assert_eq!(
            verify(
                &json!({"kind": "excerpt", "doc": "vision", "excerpt": "user approves"}),
                &stored
            ),
            Verdict::Verified
        );
        let logical = ctx(
            &[("Vision", "The user approves documents today.")],
            &[],
            &[],
            &[],
            &[],
        );
        assert_eq!(
            verify(
                &json!({"kind": "excerpt", "doc": "docs/vision.md", "excerpt": "user approves"}),
                &logical
            ),
            Verdict::Verified
        );
    }

    #[test]
    fn excerpt_unknown_doc_searches_every_doc() {
        let docs = ctx(
            &[
                ("vision", "aaaaaaaa is only here"),
                ("glossary", "Terms are defined in the glossary"),
            ],
            &[],
            &[],
            &[],
            &[],
        );
        assert_eq!(
            verify(
                &json!({"kind": "excerpt", "doc": "no-such-doc", "excerpt": "Terms are defined"}),
                &docs
            ),
            Verdict::Verified
        );
        assert_eq!(
            verify(
                &json!({"kind": "excerpt", "doc": "vision", "excerpt": "Terms are defined"}),
                &docs
            ),
            Verdict::Dropped("the excerpt \"Terms are defined\" is not in the artifact".into())
        );
    }

    #[test]
    fn contradiction_with_active_and_inactive_id() {
        let sample = artifact();
        assert_eq!(
            verify(
                &json!({"kind": "contradiction", "excerpt": "user approves", "against": "R-VIS-001"}),
                &sample
            ),
            Verdict::Verified
        );
        assert_eq!(
            verify(
                &json!({"kind": "contradiction", "excerpt": "user approves", "against": "R-VIS-099"}),
                &sample
            ),
            Verdict::Dropped("the id \"R-VIS-099\" is not active".into())
        );
        assert_eq!(
            verify(
                &json!({"kind": "contradiction", "excerpt": "user approves", "against": "STORY-014/AC2"}),
                &sample
            ),
            Verdict::Verified
        );
        assert_eq!(
            verify(
                &json!({
                    "kind": "contradiction",
                    "excerpt": "user approves",
                    "against": "transition:checkout/pay"
                }),
                &sample
            ),
            Verdict::Verified
        );
        assert_eq!(
            verify(
                &json!({"kind": "contradiction", "excerpt": "user approves", "against": "STORY-014/AC9"}),
                &sample
            ),
            Verdict::Dropped("the id \"STORY-014/AC9\" is not active".into())
        );
        let raw = json!({"kind":"contradiction","excerpt":"user approves","against":"AC2"});
        assert_eq!(
            verify(&raw, &sample),
            Verdict::Dropped("the id \"AC2\" is not active".into())
        );
        let mut scoped = artifact();
        scoped.active_ids.insert("AC2".into());
        assert_eq!(verify(&raw, &scoped), Verdict::Verified);
    }

    #[test]
    fn contradiction_with_second_excerpt() {
        let sample = artifact();
        assert_eq!(
            verify(
                &json!({
                    "kind": "contradiction",
                    "excerpt": "user approves",
                    "against": "admin rejects"
                }),
                &sample
            ),
            Verdict::Verified
        );
        assert_eq!(
            verify(
                &json!({
                    "kind": "contradiction",
                    "excerpt": "user approves",
                    "against": "user   approves"
                }),
                &sample
            ),
            Verdict::Dropped("the two excerpts are the same".into())
        );
    }

    #[test]
    fn missing_id_cases() {
        let ok = ctx(&[], &["R-VIS-001"], &["R-VIS-001"], &[], &[]);
        assert_eq!(
            verify(&json!({"kind": "missing_id", "id": "R-VIS-001"}), &ok),
            Verdict::Verified
        );
        let inactive = ctx(&[], &[], &["R-VIS-001"], &[], &[]);
        assert_eq!(
            verify(&json!({"kind": "missing_id", "id": "R-VIS-001"}), &inactive),
            Verdict::Dropped("the id \"R-VIS-001\" is not active".into())
        );
        let outside = ctx(&[], &["R-VIS-001"], &[], &[], &[]);
        assert_eq!(
            verify(&json!({"kind": "missing_id", "id": "R-VIS-001"}), &outside),
            Verdict::Dropped("the id \"R-VIS-001\" is not in scope".into())
        );
        let cited = ctx(&[], &["R-VIS-001"], &["R-VIS-001"], &["R-VIS-001"], &[]);
        assert_eq!(
            verify(&json!({"kind": "missing_id", "id": "R-VIS-001"}), &cited),
            Verdict::Dropped("the id \"R-VIS-001\" is already cited".into())
        );
    }

    #[test]
    fn counterexample_is_dropped() {
        let verdict = verify(
            &json!({
                "kind": "counterexample",
                "test_name": "breaks_it",
                "test_code": "assert false"
            }),
            &artifact(),
        );
        assert_eq!(
            verdict,
            Verdict::Dropped(
                "counterexamples apply only to code, which is not reviewed yet".into()
            )
        );
    }

    #[test]
    fn check_matches_failing_prefix_or_not() {
        let sample = artifact();
        assert_eq!(
            verify(&json!({"kind": "check", "check": "spec_draft"}), &sample),
            Verdict::Verified
        );
        assert_eq!(
            verify(&json!({"kind": "check", "check": "g5"}), &sample),
            Verdict::Verified
        );
        assert_eq!(
            verify(
                &json!({"kind": "check", "check": "spec_draft.unknown_trace"}),
                &sample
            ),
            Verdict::Verified
        );
        assert_eq!(
            verify(&json!({"kind": "check", "check": "G6"}), &sample),
            Verdict::Dropped("the check G6 passes".into())
        );
        assert_eq!(
            verify(&json!({"kind": "check", "check": "spec"}), &sample),
            Verdict::Dropped("the check spec passes".into())
        );
    }

    #[test]
    fn malformed_evidence_is_dropped() {
        let sample = artifact();
        let reasons = [
            (Value::Null, "the evidence is not an object"),
            (json!({}), "the evidence has no kind"),
            (json!({"kind": 1}), "the evidence has no kind"),
            (
                json!({"kind": "opinion"}),
                "the evidence kind \"opinion\" is not one qboot can check",
            ),
            (
                json!({"kind": "excerpt"}),
                "excerpt evidence needs a doc and an excerpt",
            ),
            (
                json!({"kind": "excerpt", "doc": "vision"}),
                "excerpt evidence needs a doc and an excerpt",
            ),
            (
                json!({"kind": "contradiction", "excerpt": "user approves documents"}),
                "contradiction evidence needs an against value",
            ),
            (
                json!({"kind": "missing_id"}),
                "missing_id evidence needs an id",
            ),
            (json!({"kind": "check"}), "check evidence needs a check"),
        ];
        for (value, reason) in reasons {
            assert_eq!(
                verify(&value, &sample),
                Verdict::Dropped(reason.to_string()),
                "{value}"
            );
        }
    }
}
