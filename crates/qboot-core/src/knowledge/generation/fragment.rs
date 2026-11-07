//! Parent implementation after the bounded Qwen planning run stopped.
pub fn question_block_fragment(round_text: &str, qid: &str) -> Option<String> {
    use crate::formats::{
        markers::{Marked, Segment},
        round::RoundFile,
    };
    if round_text.len() > 1_048_576 || qid.is_empty() {
        return None;
    }
    let round = RoundFile::parse("question-generation", round_text).ok()?;
    if round.questions.iter().filter(|q| q.id == qid).count() != 1 {
        return None;
    }
    let marked = Marked::parse("question-generation", round_text).ok()?;
    let mut matching = marked.segments.into_iter().filter(|segment| {
        matches!(segment, Segment::Block(block) if block.kind == "question" && block.attr("id") == Some(qid))
    });
    let only = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    Some(
        Marked {
            segments: vec![only],
        }
        .write(),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::question_block_fragment;
    use crate::formats::round::{NewQuestion, RoundFile, render};

    const HEADER: &str = "<!-- qboot:round layer=vision number=1 -->\n";
    const SIMPLE: &str =
        "<!-- qboot:question id=Q-VIS-007 category=actors -->\nWho?\n<!-- /qboot:question -->\n";

    fn question(id: &str, body: &str) -> String {
        format!(
            "<!-- qboot:question id=\"{id}\" category=actors -->\n{body}\n<!-- /qboot:question -->\n"
        )
    }

    #[test]
    fn independent_preserves_real_generated_contradiction_and_review_bodies() {
        let cases = [
            (
                NewQuestion {
                    id: "Q-VIS-007".into(),
                    category: "contradictions".into(),
                    priority: 1,
                    text: "Which source wins?".into(),
                    why: "The sources disagree (R-VIS-001, R-CON-002)".into(),
                    default: String::new(),
                    options: vec![],
                    blocks: vec![],
                    answer: "skip".into(),
                },
                "<!-- qboot:question id=Q-VIS-007 category=contradictions priority=1 -->\n**Which source wins?**\n\nWhy: The sources disagree (R-VIS-001, R-CON-002)\n<!-- /qboot:question -->\n",
            ),
            (
                NewQuestion {
                    id: "Q-VIS-008".into(),
                    category: "edge_cases".into(),
                    priority: 1,
                    text: "How should this be settled?".into(),
                    why: "Retain the review claim: café.".into(),
                    default: "Keep exact bytes".into(),
                    options: vec!["A".into(), "B".into()],
                    blocks: vec!["R-CON-001".into()],
                    answer: "default".into(),
                },
                "<!-- qboot:question id=Q-VIS-008 category=edge_cases priority=1 -->\n**How should this be settled?**\n\nWhy: Retain the review claim: café.\nProposed default: Keep exact bytes\nOptions: A · B\nBlocks: R-CON-001\n<!-- /qboot:question -->\n",
            ),
        ];
        for (q, expected) in cases {
            let id = q.id.clone();
            let raw = render("Vision", "vision", 0, "2026-11-06T00:00:00Z", &[q]);
            assert!(
                raw.contains(expected),
                "independent literal must match the real writer"
            );
            assert!(RoundFile::parse("oracle", &raw).is_ok());
            assert_eq!(
                question_block_fragment(&raw, &id).as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn independent_preserves_crlf_indentation_attributes_and_eof_without_outside_text() {
        let exact = " \t<!-- qboot:question priority=9 id=\"Q-VIS-007\" category=\"top risks\" custom=\"raw value\" --> \t\r\n  **Café?**  \r\n\r\nWhy: keep\tspacing.\r\n\r\n\t<!-- /qboot:question -->  \r\n";
        let before = "Personal preface\r\n<!-- ordinary comment -->\r\n<!-- qboot:round number=1 layer=vision -->\r\n";
        let raw = format!("{before}{exact}Personal trailing note\r\n");
        assert!(RoundFile::parse("oracle", &raw).is_ok());
        assert_eq!(
            question_block_fragment(&raw, "Q-VIS-007").as_deref(),
            Some(exact)
        );

        let eof = exact.strip_suffix("\r\n").expect("known literal suffix");
        let raw = format!("{before}{eof}");
        assert!(RoundFile::parse("oracle", &raw).is_ok());
        assert_eq!(
            question_block_fragment(&raw, "Q-VIS-007").as_deref(),
            Some(eof)
        );
    }

    #[test]
    fn independent_selects_exact_question_only_and_does_not_invent_id_policy() {
        let answer = "<!-- qboot:answer id=Q-VIS-007 -->\nAnswer resembles question body\n<!-- /qboot:answer -->\n";
        let other = question("OTHER", "Unrelated");
        let raw = format!("{HEADER}{other}{SIMPLE}{answer}{other}");
        assert!(
            RoundFile::parse("oracle", &raw).is_ok(),
            "nonmatching duplicate question IDs are allowed"
        );
        assert_eq!(
            question_block_fragment(&raw, "Q-VIS-007").as_deref(),
            Some(SIMPLE)
        );
        for absent in ["", "Q-VIS-999", "q-vis-007", " Q-VIS-007", "Q-VIS-007 "] {
            assert!(
                question_block_fragment(&raw, absent).is_none(),
                "{absent:?}"
            );
        }

        let arbitrary = question("custom id:/7", "No canonical-authority claim");
        let raw = format!("{HEADER}{arbitrary}");
        assert!(RoundFile::parse("oracle", &raw).is_ok());
        assert_eq!(
            question_block_fragment(&raw, "custom id:/7").as_deref(),
            Some(arbitrary.as_str())
        );
        assert!(question_block_fragment(&raw, "custom id:/7 ").is_none());

        let empty_id = format!(
            "{HEADER}{}",
            question("", "Parser accepts an empty attribute")
        );
        assert!(RoundFile::parse("oracle", &empty_id).is_ok());
        assert!(
            question_block_fragment(&empty_id, "").is_none(),
            "empty query is explicitly forbidden"
        );
    }

    #[test]
    fn independent_rejects_duplicate_matching_questions_and_whole_round_parse_failures() {
        let duplicate = format!(
            "{HEADER}{SIMPLE}{}",
            question("Q-VIS-007", "Second premise")
        );
        assert!(
            RoundFile::parse("oracle", &duplicate).is_ok(),
            "RoundFile itself permits repeated question IDs"
        );
        assert!(question_block_fragment(&duplicate, "Q-VIS-007").is_none());

        let malformed = [
            String::new(),
            SIMPLE.to_string(),
            format!("<!-- qboot:round number=1 -->\n{SIMPLE}"),
            format!("<!-- qboot:round layer=vision number=not-a-number -->\n{SIMPLE}"),
            format!("{HEADER}{SIMPLE}<!-- qboot:round layer=vision number=2 -->\n"),
            format!("{HEADER}{SIMPLE}<!-- qboot:unknown -->\n"),
            format!("{HEADER}{SIMPLE}<!-- /qboot:answer -->\n"),
            format!("{HEADER}{SIMPLE}<!-- qboot:question id=Q-VIS-008 -->\nUnclosed"),
            format!(
                "{HEADER}{SIMPLE}<!-- qboot:question id=Q-VIS-008 -->\n<!-- /qboot:answer -->\n"
            ),
            format!(
                "{HEADER}{SIMPLE}<!-- qboot:question category=actors -->\nMissing ID\n<!-- /qboot:question -->\n"
            ),
            format!("{HEADER}{SIMPLE}prefix <!-- qboot:question id=Q-VIS-008 -->\n"),
            format!(
                "{HEADER}{SIMPLE}<!-- qboot:answer id=Q-VIS-999 -->\nOrphan\n<!-- /qboot:answer -->\n"
            ),
            format!(
                "{HEADER}{SIMPLE}<!-- qboot:answer id=Q-VIS-007 -->\na\n<!-- /qboot:answer -->\n<!-- qboot:answer id=Q-VIS-007 -->\nb\n<!-- /qboot:answer -->\n"
            ),
            format!(
                "{HEADER}<!-- qboot:question id=Q-VIS-007 id=Q-VIS-008 -->\nDouble attribute\n<!-- /qboot:question -->\n"
            ),
        ];
        for raw in malformed {
            assert!(
                RoundFile::parse("oracle", &raw).is_err(),
                "fixture must fail actual round validation: {raw:?}"
            );
            assert!(
                question_block_fragment(&raw, "Q-VIS-007").is_none(),
                "cannot accept a valid-looking fragment from an invalid whole round"
            );
        }
    }

    #[test]
    fn independent_admits_exact_raw_byte_boundary_and_rejects_one_byte_more() {
        const LIMIT: usize = 1_048_576;
        let base = format!("{HEADER}{SIMPLE}");
        let padding_bytes = LIMIT - base.len() - 1;
        let mut prefix = "é".repeat(padding_bytes / 2);
        if !padding_bytes.is_multiple_of(2) {
            prefix.push('x');
        }
        prefix.push('\n');
        let exact = format!("{prefix}{base}");
        assert_eq!(exact.len(), LIMIT);
        assert!(RoundFile::parse("oracle", &exact).is_ok());
        assert_eq!(
            question_block_fragment(&exact, "Q-VIS-007").as_deref(),
            Some(SIMPLE)
        );
        let over = format!("{exact}x");
        assert_eq!(over.len(), LIMIT + 1);
        assert!(
            over.chars().count() < LIMIT,
            "byte limit must not become a character limit"
        );
        assert!(RoundFile::parse("oracle", &over).is_ok());
        assert!(question_block_fragment(&over, "Q-VIS-007").is_none());
    }
}
