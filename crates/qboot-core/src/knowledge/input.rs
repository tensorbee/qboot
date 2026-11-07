//! Typed user inputs bind raw answers to the exact question premise shown.
//! Receipt/extraction versions remain unchanged; committed input events provide
//! the separate citation capability for their immutable semantic binding.
mod evidence;
mod row;
use super::*;
use crate::formats::{round::Answer, trace::is_id};
pub use evidence::typed_input_evidence_version;
pub use row::question_context_from_row;
pub const MAX_BINDING_BYTES: usize = 64 * 1024;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionContext {
    pub question_id: String,
    pub scope: String,
    pub category: String,
    pub text: String,
    pub why: String,
    pub options: Vec<String>,
    pub proposed_default: String,
    pub blocks: Vec<String>,
    pub mandatory: bool,
}
fn invalid(message: impl Into<String>) -> ParseError {
    ParseError::new("knowledge.input.binding", "knowledge", 1, message)
}
impl QuestionContext {
    pub fn fingerprint(&self) -> Result<String, ParseError> {
        let scope_valid = matches!(
            self.scope.as_str(),
            "vision" | "architecture" | "contracts" | "backlog"
        ) || crate::planning::scope_story(&self.scope).is_some();
        if !scope_valid
            || !is_id(&self.question_id)
            || !self
                .question_id
                .starts_with(&format!("Q-{}-", crate::interview::code(&self.scope)))
            || self.text.trim().is_empty()
            || self.category.trim().is_empty()
            || self.options.len() > 64
            || self.blocks.len() > 64
        {
            return Err(invalid("question identity, scope or population is invalid"));
        }
        let fields = [
            &self.question_id,
            &self.scope,
            &self.category,
            &self.text,
            &self.why,
            &self.proposed_default,
        ];
        let mut bytes = 0usize;
        for field in fields
            .into_iter()
            .chain(self.options.iter())
            .chain(self.blocks.iter())
        {
            bytes = bytes
                .checked_add(field.len())
                .ok_or_else(|| invalid("question context size overflow"))?;
            if field.len() > 16 * 1024 || field.contains('\0') || bytes > MAX_BINDING_BYTES {
                return Err(invalid(
                    "question context exceeds its byte limit or contains NUL",
                ));
            }
        }
        let data = serde_json::to_vec(&(
            "qboot-question-context-v1",
            &self.question_id,
            &self.scope,
            &self.category,
            &self.text,
            &self.why,
            &self.options,
            &self.proposed_default,
            &self.blocks,
            self.mandatory,
        ))
        .map_err(|e| invalid(e.to_string()))?;
        if data.len() > MAX_BINDING_BYTES {
            return Err(invalid("encoded question context exceeds its byte limit"));
        }
        Ok(sha256_hex(&data))
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnswerClass {
    Clear,
    Default,
    Skipped,
    Option { selected: String },
    Free,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerBinding {
    pub question: QuestionContext,
    pub question_sha256: String,
    pub answer_ref: String,
    pub question_block_sha256: String,
    pub class: AnswerClass,
}
impl AnswerBinding {
    pub fn capture(
        question: QuestionContext,
        answer_ref: String,
        question_block_sha256: String,
        raw: &str,
    ) -> Result<Self, ParseError> {
        let question_sha256 = question.fingerprint()?;
        if raw.len() > MAX_TEXT_BYTES || raw.contains('\0') {
            return Err(invalid("answer exceeds its byte limit or contains NUL"));
        }
        let class = match Answer::parse(raw, &question.options).map_err(invalid)? {
            Answer::Unanswered => AnswerClass::Clear,
            Answer::Default => AnswerClass::Default,
            Answer::Skip => AnswerClass::Skipped,
            Answer::Option(selected) => AnswerClass::Option { selected },
            Answer::Free(_) => AnswerClass::Free,
        };
        let result = Self {
            question,
            question_sha256,
            answer_ref,
            question_block_sha256,
            class,
        };
        result.validate_shape()?;
        Ok(result)
    }
    pub fn verify(&self, raw: &str) -> Result<(), ParseError> {
        self.validate_shape()?;
        if Self::capture(
            self.question.clone(),
            self.answer_ref.clone(),
            self.question_block_sha256.clone(),
            raw,
        )? != *self
        {
            return Err(invalid("answer classification differs from its raw bytes"));
        }
        Ok(())
    }
    fn validate_shape(&self) -> Result<(), ParseError> {
        if self.question.fingerprint()? != self.question_sha256
            || !catalogue::valid_sha256(&self.question_block_sha256)
            || self.answer_ref.len() > 2048
        {
            return Err(invalid("question snapshot or block fingerprint is invalid"));
        }
        let (path, qid) = self
            .answer_ref
            .split_once('#')
            .ok_or_else(|| invalid("answer reference has no question ID"))?;
        let directory = crate::interview::dir(&self.question.scope);
        let leaf = path
            .strip_prefix(&format!("{directory}/"))
            .ok_or_else(|| invalid("answer reference is outside its canonical interview"))?;
        let round = leaf
            .strip_prefix("round-")
            .and_then(|s| s.strip_suffix(".md"))
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|n| *n > 0);
        let valid_file =
            leaf == "adhoc.md" || round.is_some_and(|n| leaf == format!("round-{n:02}.md"));
        if qid != self.question.question_id || !valid_file || !catalogue::valid_physical_path(path)
        {
            return Err(invalid(
                "answer reference does not identify its exact question",
            ));
        }
        match &self.class {
            AnswerClass::Default if self.question.proposed_default.trim().is_empty() => {
                return Err(invalid("this question has no proposed default"));
            }
            AnswerClass::Option { selected } if !self.question.options.contains(selected) => {
                return Err(invalid("selected option is absent from its bound question"));
            }
            _ => {}
        }
        Ok(())
    }
    pub fn fingerprint(&self) -> Result<String, ParseError> {
        self.validate_shape()?;
        json_hash(&("qboot-answer-binding-v1", self))
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn question() -> QuestionContext {
        QuestionContext {
            question_id: "Q-VIS-001".into(),
            scope: "vision".into(),
            category: "actors".into(),
            text: "Who may reset progress?".into(),
            why: "This controls access.".into(),
            options: vec!["Coordinator".into(), "Owner".into()],
            proposed_default: "Coordinator".into(),
            blocks: vec!["vision".into()],
            mandatory: true,
        }
    }
    fn binding(question: QuestionContext, raw: &str) -> AnswerBinding {
        AnswerBinding::capture(
            question,
            "docs/interview/vision/round-01.md#Q-VIS-001".into(),
            "a".repeat(64),
            raw,
        )
        .unwrap()
    }
    #[test]
    fn default_answer_identity_changes_when_its_question_premise_changes() {
        let original = question();
        let mut changed = original.clone();
        changed.proposed_default = "Owner".into();
        assert_ne!(
            original.fingerprint().unwrap(),
            changed.fingerprint().unwrap()
        );
        let before = binding(original, " default \n");
        let after = binding(changed, " default \n");
        assert_ne!(before.fingerprint().unwrap(), after.fingerprint().unwrap());
        assert_eq!(before.class, AnswerClass::Default);
        before.verify(" default \n").unwrap();
        assert!(before.verify("option: Owner").is_err());
    }
    #[test]
    fn clear_skip_option_and_free_text_retain_the_existing_answer_grammar() {
        for (raw, class) in [
            (" \n", AnswerClass::Clear),
            ("skip", AnswerClass::Skipped),
            (
                "option: owner",
                AnswerClass::Option {
                    selected: "Owner".into(),
                },
            ),
            ("The coordinator on duty.", AnswerClass::Free),
        ] {
            let bound = binding(question(), raw);
            assert_eq!(bound.class, class);
            bound.verify(raw).unwrap();
        }
        assert!(
            AnswerBinding::capture(
                question(),
                "docs/interview/vision/round-01.md#Q-VIS-001".into(),
                "a".repeat(64),
                "option: Stranger"
            )
            .is_err()
        );
    }
    #[test]
    fn fabricated_bindings_unsafe_references_and_oversized_context_fail_closed() {
        let mut bound = binding(question(), "default");
        bound.question.proposed_default = "Owner".into();
        assert!(bound.verify("default").is_err());
        for reference in [
            "../outside#Q-VIS-001",
            "docs/source.md#Q-VIS-002",
            "docs/source.md#Q-VIS-001",
        ] {
            assert!(
                AnswerBinding::capture(question(), reference.into(), "a".repeat(64), "default")
                    .is_err()
            );
        }
        let mut oversized = question();
        oversized.text = "x".repeat(MAX_BINDING_BYTES + 1);
        assert!(oversized.fingerprint().is_err());
        let mut empty_default = question();
        empty_default.proposed_default.clear();
        assert!(
            AnswerBinding::capture(
                empty_default,
                "docs/interview/vision/round-01.md#Q-VIS-001".into(),
                "a".repeat(64),
                "default"
            )
            .is_err()
        );
    }
}
