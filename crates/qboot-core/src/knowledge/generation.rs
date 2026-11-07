//! Retained question/context pairing data. Shape validity and an object hash do
//! not prove framework generation; canonical use also needs publication evidence.
use super::{
    catalogue::valid_sha256,
    input::{AnswerBinding, QuestionContext},
};
use crate::{error::ParseError, formats::markers::Marked, hash::sha256_hex};
use serde::{Deserialize, Serialize};
mod fragment;
pub use fragment::question_block_fragment;

pub const MAX_QUESTION_BLOCK_BYTES: usize = 128 * 1024;
pub const MAX_QUESTION_PAIR_BYTES: usize = 96 * 1024;
const DOMAIN: &str = "qboot-question-generation-pair-v1";
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PairBody {
    domain: String,
    question: QuestionContext,
    question_sha256: String,
    answer_ref: String,
    block_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionPairEvidence {
    body: PairBody,
    id: String,
    block: String,
}
fn invalid(message: impl Into<String>) -> ParseError {
    ParseError::new("knowledge.question_pair", "knowledge", 1, message)
}
impl QuestionPairEvidence {
    /// Retain an exact fragment from a valid, correctly located round. The
    /// producing write still needs separate provenance before canonical use.
    pub fn from_round(
        question: QuestionContext,
        answer_ref: &str,
        round_text: &str,
    ) -> Result<Self, ParseError> {
        if round_text.len() > super::MAX_TEXT_BYTES || round_text.contains('\0') {
            return Err(invalid(
                "generation round contains NUL or exceeds its byte budget",
            ));
        }
        question.fingerprint()?;
        let fragment =
            question_block_fragment(round_text, &question.question_id).ok_or_else(|| {
                invalid("round is malformed, oversized or has no unique matching question")
            })?;
        let pair = Self::from_fragment(question, answer_ref, &fragment)?;
        let round = crate::formats::round::RoundFile::parse("question-pair", round_text)?;
        let path = answer_ref
            .split_once('#')
            .ok_or_else(|| invalid("missing answer reference"))?
            .0;
        let leaf = path
            .rsplit('/')
            .next()
            .ok_or_else(|| invalid("missing round name"))?;
        let number = if leaf == "adhoc.md" {
            0
        } else {
            leaf.strip_prefix("round-")
                .and_then(|s| s.strip_suffix(".md"))
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or_else(|| invalid("invalid round name"))?
        };
        if round.layer != pair.question().scope || round.number != number {
            return Err(invalid(
                "generation round header differs from the bound canonical reference",
            ));
        }
        Ok(pair)
    }
    pub fn from_fragment(
        question: QuestionContext,
        answer_ref: &str,
        block: &str,
    ) -> Result<Self, ParseError> {
        if block.is_empty() || block.len() > MAX_QUESTION_BLOCK_BYTES || block.contains('\0') {
            return Err(invalid(
                "question block is empty, contains NUL or exceeds its byte budget",
            ));
        }
        let question_sha256 = question.fingerprint()?;
        let marked = Marked::parse("question-pair", block)?;
        let selected = marked
            .blocks()
            .next()
            .ok_or_else(|| invalid("question block is missing"))?;
        if marked.segments.len() != 1
            || selected.kind != "question"
            || selected.attr("id") != Some(question.question_id.as_str())
            || selected.attr("category") != Some(question.category.as_str())
            || marked.write() != block
        {
            return Err(invalid(
                "pair must retain one exact matching question block",
            ));
        }
        let block_sha256 = sha256_hex(block.as_bytes());
        AnswerBinding::capture(
            question.clone(),
            answer_ref.into(),
            block_sha256.clone(),
            "",
        )?;
        let body = PairBody {
            domain: DOMAIN.into(),
            question,
            question_sha256,
            answer_ref: answer_ref.into(),
            block_sha256,
        };
        let metadata = serde_json::to_vec(&body).map_err(|e| invalid(e.to_string()))?;
        if metadata.len() > MAX_QUESTION_PAIR_BYTES {
            return Err(invalid("question pair metadata exceeds its byte budget"));
        }
        Ok(Self {
            id: sha256_hex(&metadata),
            body,
            block: block.into(),
        })
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn question(&self) -> &QuestionContext {
        &self.body.question
    }
    pub fn question_sha256(&self) -> &str {
        &self.body.question_sha256
    }
    pub fn answer_ref(&self) -> &str {
        &self.body.answer_ref
    }
    pub fn block(&self) -> &str {
        &self.block
    }
    pub fn block_sha256(&self) -> &str {
        &self.body.block_sha256
    }
    pub(crate) fn metadata(&self) -> Result<Vec<u8>, ParseError> {
        let bytes = serde_json::to_vec(&self.body).map_err(|e| invalid(e.to_string()))?;
        if bytes.len() > MAX_QUESTION_PAIR_BYTES || sha256_hex(&bytes) != self.id {
            return Err(invalid(
                "question pair metadata changed or exceeds its byte budget",
            ));
        }
        Ok(bytes)
    }
    fn body(id: &str, metadata: &[u8]) -> Result<PairBody, ParseError> {
        if !valid_sha256(id)
            || metadata.len() > MAX_QUESTION_PAIR_BYTES
            || sha256_hex(metadata) != id
        {
            return Err(invalid(
                "question pair object hash or metadata budget is invalid",
            ));
        }
        let body: PairBody =
            serde_json::from_slice(metadata).map_err(|e| invalid(e.to_string()))?;
        if body.domain != DOMAIN
            || !valid_sha256(&body.block_sha256)
            || body.question.fingerprint()? != body.question_sha256
            || serde_json::to_vec(&body).map_err(|e| invalid(e.to_string()))? != metadata
        {
            return Err(invalid(
                "question pair metadata is noncanonical or inconsistent",
            ));
        }
        AnswerBinding::capture(
            body.question.clone(),
            body.answer_ref.clone(),
            body.block_sha256.clone(),
            "",
        )?;
        Ok(body)
    }
    pub(crate) fn block_reference(id: &str, metadata: &[u8]) -> Result<String, ParseError> {
        Ok(Self::body(id, metadata)?.block_sha256)
    }
    pub(crate) fn decode(id: &str, metadata: &[u8], block: &[u8]) -> Result<Self, ParseError> {
        let body = Self::body(id, metadata)?;
        if block.len() > MAX_QUESTION_BLOCK_BYTES || sha256_hex(block) != body.block_sha256 {
            return Err(invalid("question block changed or exceeds its byte budget"));
        }
        let block =
            std::str::from_utf8(block).map_err(|_| invalid("question block is not UTF-8"))?;
        let result = Self::from_fragment(body.question.clone(), &body.answer_ref, block)?;
        if result.body != body || result.id != id {
            return Err(invalid(
                "question/context pairing differs from its retained metadata",
            ));
        }
        Ok(result)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn context() -> QuestionContext {
        QuestionContext {
            question_id: "Q-VIS-007".into(),
            scope: "vision".into(),
            category: "contradictions".into(),
            text: "Which source wins?".into(),
            why: "The sources disagree".into(),
            options: vec!["A".into(), "B".into()],
            proposed_default: "A".into(),
            blocks: vec!["R-CON-001".into()],
            mandatory: true,
        }
    }
    fn block() -> &'static str {
        "<!-- qboot:question id=Q-VIS-007 category=contradictions priority=1 -->\n**Which source wins?**\n\nWhy: The sources disagree (R-VIS-001, R-CON-002)\n<!-- /qboot:question -->\n"
    }
    const REFERENCE: &str = "docs/interview/vision/adhoc.md#Q-VIS-007";
    #[test]
    fn whole_round_capture_binds_header_location_and_preserves_the_actual_fragment() {
        let raw = format!("<!-- qboot:round layer=vision number=0 -->\n{}", block());
        let pair = QuestionPairEvidence::from_round(context(), REFERENCE, &raw).unwrap();
        assert_eq!(pair.block(), block());
        assert_eq!(
            pair.id(),
            QuestionPairEvidence::from_fragment(context(), REFERENCE, block())
                .unwrap()
                .id()
        );
        for bad in [
            raw.replace("layer=vision", "layer=contracts"),
            raw.replace("number=0", "number=1"),
            format!("{raw}{}", block()),
            format!("\0{raw}"),
            "x".repeat(super::super::MAX_TEXT_BYTES + 1),
        ] {
            assert!(QuestionPairEvidence::from_round(context(), REFERENCE, &bad).is_err());
        }
        let numbered = raw.replace("number=0", "number=1");
        assert!(
            QuestionPairEvidence::from_round(
                context(),
                "docs/interview/vision/round-01.md#Q-VIS-007",
                &numbered
            )
            .is_ok()
        );
    }
    #[test]
    fn exact_decorated_block_and_semantic_context_round_trip_without_reconstruction() {
        let pair = QuestionPairEvidence::from_fragment(context(), REFERENCE, block()).unwrap();
        assert_eq!(pair.block(), block());
        assert_eq!(pair.question().why, "The sources disagree");
        assert_ne!(
            pair.question().why,
            "The sources disagree (R-VIS-001, R-CON-002)"
        );
        assert_eq!(pair.question_sha256(), context().fingerprint().unwrap());
        assert_eq!(pair.id(), sha256_hex(&pair.metadata().unwrap()));
        assert_eq!(
            QuestionPairEvidence::decode(pair.id(), &pair.metadata().unwrap(), block().as_bytes())
                .unwrap(),
            pair
        );
        assert_eq!(
            QuestionPairEvidence::from_fragment(context(), REFERENCE, block())
                .unwrap()
                .id(),
            pair.id()
        );
        let crlf = block().replace('\n', "\r\n");
        let changed = QuestionPairEvidence::from_fragment(context(), REFERENCE, &crlf).unwrap();
        assert_eq!(changed.block(), crlf);
        assert_eq!(changed.question_sha256(), pair.question_sha256());
        assert_ne!(changed.id(), pair.id());
        assert_ne!(changed.block_sha256(), pair.block_sha256());
    }
    #[test]
    fn malformed_mismatched_and_over_budget_pairs_cannot_be_retained_as_valid_data() {
        for raw in [
            String::new(),
            format!("outside\n{}", block()),
            format!("{}\noutside", block()),
            format!("{}{}", block(), block()),
            block().replace("id=Q-VIS-007", "id=Q-VIS-008"),
            block().replace("category=contradictions", "category=actors"),
            block().replace("Which source", "Which\0source"),
            "x".repeat(MAX_QUESTION_BLOCK_BYTES + 1),
        ] {
            assert!(QuestionPairEvidence::from_fragment(context(), REFERENCE, &raw).is_err());
        }
        for reference in [
            "docs/interview/contracts/adhoc.md#Q-VIS-007",
            "docs/interview/vision/../adhoc.md#Q-VIS-007",
            "docs/interview/vision/round-1.md#Q-VIS-007",
            "docs/interview/vision/adhoc.md#Q-VIS-008",
        ] {
            assert!(QuestionPairEvidence::from_fragment(context(), reference, block()).is_err());
        }
        let mut q = context();
        q.proposed_default = "x".repeat(16 * 1024 + 1);
        assert!(QuestionPairEvidence::from_fragment(q, REFERENCE, block()).is_err());
        let pair = QuestionPairEvidence::from_fragment(context(), REFERENCE, block()).unwrap();
        let bytes = pair.metadata().unwrap();
        assert!(QuestionPairEvidence::decode(&"f".repeat(64), &bytes, block().as_bytes()).is_err());
        assert!(QuestionPairEvidence::decode(pair.id(), &bytes, b"changed").is_err());
        let mut data: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        data["question_sha256"] = serde_json::Value::String("a".repeat(64));
        let changed = serde_json::to_vec(&data).unwrap();
        assert!(
            QuestionPairEvidence::decode(&sha256_hex(&changed), &changed, block().as_bytes())
                .is_err()
        );
        for (field, value) in [
            ("domain", "another-domain"),
            ("answer_ref", "docs/interview/contracts/adhoc.md#Q-VIS-007"),
            ("block_sha256", "invalid"),
        ] {
            let mut data: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            data[field] = value.into();
            let changed = serde_json::to_vec(&data).unwrap();
            assert!(
                QuestionPairEvidence::decode(&sha256_hex(&changed), &changed, block().as_bytes())
                    .is_err()
            );
        }
        let pretty = serde_json::to_vec_pretty(&pair.body).unwrap();
        assert!(
            QuestionPairEvidence::decode(&sha256_hex(&pretty), &pretty, block().as_bytes())
                .is_err()
        );
    }
}
