//! Reviewed local-Qwen semantic adapter; authority is checked separately.
use crate as qboot_core;

pub fn question_context_from_row(
    question: &qboot_core::formats::stores::Question,
    scope: &str,
) -> Option<qboot_core::knowledge::input::QuestionContext> {
    if !qboot_core::planning::in_scope(&question.layer, &question.story, scope) {
        return None;
    }

    let context = qboot_core::knowledge::input::QuestionContext {
        question_id: question.id.clone(),
        scope: scope.to_string(),
        category: question.category.clone(),
        text: question.text.clone(),
        why: question.why.clone(),
        options: question.options.clone(),
        proposed_default: question.proposed_default.clone(),
        blocks: question.blocks.clone(),
        mandatory: question.mandatory,
    };

    match context.fingerprint() {
        Ok(_) => Some(context),
        Err(_) => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::question_context_from_row;
    use crate::{formats::stores::Question, knowledge::input::QuestionContext};

    fn row() -> Question {
        Question {
            id: "Q-VIS-007".into(),
            layer: "vision".into(),
            story: String::new(),
            round: 2,
            category: "actors".into(),
            priority: 1,
            text: "  Who uses Café?  ".into(),
            why: " Preserve this spacing. ".into(),
            proposed_default: "second".into(),
            options: vec!["first".into(), "second".into()],
            blocks: vec!["docs/vision.md".into(), "R-VIS-001".into()],
            mandatory: true,
            origin: "interview".into(),
            status: "open".into(),
            answer_ref: "docs/interview/vision/round-02.md#Q-VIS-007".into(),
            extra: Default::default(),
        }
    }

    #[test]
    fn independent_copies_exact_semantics_and_supplied_scope() {
        let expected = QuestionContext {
            question_id: "Q-VIS-007".into(),
            scope: "vision".into(),
            category: "actors".into(),
            text: "  Who uses Café?  ".into(),
            why: " Preserve this spacing. ".into(),
            proposed_default: "second".into(),
            options: vec!["first".into(), "second".into()],
            blocks: vec!["docs/vision.md".into(), "R-VIS-001".into()],
            mandatory: true,
        };
        assert_eq!(question_context_from_row(&row(), "vision"), Some(expected));
        let mut story = row();
        story.id = "Q-STY-007".into();
        story.layer = "story".into();
        story.story = "STORY-001".into();
        let context =
            question_context_from_row(&story, "story:STORY-001").expect("valid story context");
        assert_eq!(context.scope, "story:STORY-001");
        assert_eq!(context.question_id, "Q-STY-007");
    }

    #[test]
    fn independent_ignores_nonsemantic_metadata_without_claiming_authority() {
        let original = row();
        let mut changed = original.clone();
        changed.status = "withdrawn or even an unknown status".into();
        changed.priority = u32::MAX;
        changed.round = u32::MAX;
        changed.origin = "untrusted external origin".into();
        changed.answer_ref = "../../outside#forged".into();
        changed
            .extra
            .insert("question_id".into(), "forged metadata".into());
        assert_eq!(
            question_context_from_row(&original, "vision"),
            question_context_from_row(&changed, "vision")
        );
        assert!(question_context_from_row(&changed, "vision").is_some());
    }

    #[test]
    fn independent_requires_exact_layer_and_story_scope() {
        assert!(question_context_from_row(&row(), "architecture").is_none());
        let mut mismatched = row();
        mismatched.layer = "architecture".into();
        assert!(question_context_from_row(&mismatched, "vision").is_none());
        mismatched = row();
        mismatched.story = "STORY-001".into();
        assert!(question_context_from_row(&mismatched, "vision").is_none());
        let mut story = row();
        story.id = "Q-STY-007".into();
        story.layer = "story".into();
        story.story = "STORY-002".into();
        assert!(question_context_from_row(&story, "story:STORY-001").is_none());
        story.story.clear();
        assert!(question_context_from_row(&story, "story:STORY-001").is_none());
        let mut arbitrary = row();
        arbitrary.layer = "unknown".into();
        assert!(question_context_from_row(&arbitrary, "unknown").is_none());
        arbitrary.layer = "Vision".into();
        assert!(question_context_from_row(&arbitrary, "Vision").is_none());
    }

    #[test]
    fn independent_propagates_fingerprint_failures_and_allows_empty_optional_fields() {
        let mut invalid = Vec::new();
        let mut q = row();
        q.id = "Q-ARC-007".into();
        invalid.push(q);
        let mut q = row();
        q.id = "forged-id".into();
        invalid.push(q);
        let mut q = row();
        q.category = "  ".into();
        invalid.push(q);
        let mut q = row();
        q.text.clear();
        invalid.push(q);
        let mut q = row();
        q.why = "bad\0why".into();
        invalid.push(q);
        let mut q = row();
        q.text = "x".repeat(16 * 1024 + 1);
        invalid.push(q);
        let mut q = row();
        q.options = vec!["x".into(); 65];
        invalid.push(q);
        let mut q = row();
        q.blocks = vec!["x".into(); 65];
        invalid.push(q);
        let mut q = row();
        q.proposed_default = "bad\0default".into();
        invalid.push(q);
        for q in invalid {
            assert!(
                question_context_from_row(&q, "vision").is_none(),
                "invalid semantic context admitted: {q:?}"
            );
        }
        let mut empty = row();
        empty.why.clear();
        empty.proposed_default.clear();
        empty.options.clear();
        empty.blocks.clear();
        empty.mandatory = false;
        let result =
            question_context_from_row(&empty, "vision").expect("empty optional fields are valid");
        assert!(
            result.why.is_empty()
                && result.proposed_default.is_empty()
                && result.options.is_empty()
                && result.blocks.is_empty()
        );
        assert!(!result.mandatory);
    }
}
