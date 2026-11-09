use super::*;
impl AssuranceInputs<'_, '_, '_, '_, '_> {
    /// Complete population and literal provenance only; classification meaning
    /// still needs independent review and does not establish any guard coverage.
    pub fn check_classifications(&self, value: &Value) -> Vec<SemanticIssue> {
        let mut issues = planning::artifacts::schema(SCHEMA, value);
        if !issues.is_empty() {
            return issues;
        }
        let owner = self.tasks.design.packet.owner();
        if text(value, "story_id") != owner.id {
            issues.push(issue("/story_id", "Use the exact retained story."));
        }
        let expected: BTreeSet<_> = array(self.body(), "planned_surfaces")
            .iter()
            .map(|r| (text(r, "task_key"), text(r, "path")))
            .collect();
        let mut seen = BTreeSet::new();
        let active = self.active_requirements();
        let questions = array(value, "questions").len();
        for (n, row) in array(value, "surfaces").iter().enumerate() {
            let at = format!("/surfaces/{n}");
            let key = (text(row, "task_key"), text(row, "path"));
            if !expected.contains(&key) || !seen.insert(key) {
                issues.push(issue(&at, "Classify every exact retained task/path once; do not invent or duplicate a surface."));
            }
            self.traces(row, &at, &active, &mut issues);
            self.citations(
                array(row, "citations"),
                &format!("{at}/citations"),
                &mut issues,
            );
            let domains = array(row, "domains");
            if domains.iter().any(|d| d == "unknown")
                && (domains.len() != 1 || array(row, "question_refs").is_empty())
            {
                issues.push(issue(
                    &at,
                    "Unknown must stand alone and identify a complete operator question.",
                ));
            }
            let mut refs = BTreeSet::new();
            for r in array(row, "question_refs") {
                if r.as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .is_none_or(|v| v >= questions || !refs.insert(v))
                {
                    issues.push(issue(
                        &at,
                        "Question references must be distinct existing question indexes.",
                    ));
                }
            }
        }
        if seen != expected {
            issues.push(issue(
                "/surfaces",
                "Every planned write needs a classification; missing rows remain unresolved.",
            ));
        }
        issues.extend(crate::operator_question::check_array(value, "questions"));
        issues
    }
    pub(super) fn classification_blockers(
        &self,
        candidate: Option<&Value>,
        reviewed: bool,
    ) -> Vec<String> {
        let mut blockers = vec!["Draft classifications only: skill/guard applicability, executable proof, promotion and exact plan approval remain separate requirements.".into()];
        if !reviewed {
            blockers.push("The bounded classification review needs attention.".into());
        }
        if !self.observation.missing_registries().is_empty() {
            blockers.push(
                "Prepare missing canonical assurance registries through reviewed proposals.".into(),
            );
        }
        if let Some(v) = candidate {
            if !array(v, "questions").is_empty() {
                blockers.push(
                    "Settle proposed operator questions through the canonical question workflow."
                        .into(),
                );
            }
            if array(v, "surfaces")
                .iter()
                .any(|s| array(s, "domains").iter().any(|d| d == "unknown"))
            {
                blockers.push(
                    "Surface meaning remains unresolved; no coverage or exemption is established."
                        .into(),
                );
            }
        }
        blockers
    }
}
