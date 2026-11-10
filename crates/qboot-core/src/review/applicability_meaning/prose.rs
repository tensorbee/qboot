//! Detect obvious clipping, not general grammatical or semantic correctness.
pub(super) fn issue(text: &str) -> Option<&'static str> {
    let text = text.trim();
    let ending = text.trim_end_matches(['"', '\'', '”', '’', ')', ']', '`']);
    if !ending.ends_with(['.', '!', '?'])
        || ending.ends_with("...")
        || !text.matches('`').count().is_multiple_of(2)
    {
        Some(
            "Use one complete sentence with final punctuation and closed inline code; never clip a word, path or thought.",
        )
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::issue;
    #[test]
    fn actual_qwen_clipped_review_explanations_are_refused() {
        let data: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../qboot-testkit/fixtures/feature_tasks/guard-support-clipped-explanations.json"
        )))
        .unwrap();
        let examples = data["examples"].as_array().unwrap();
        assert_eq!(examples.len(), 2);
        for row in examples {
            assert!(
                issue(row["explanation"].as_str().unwrap()).is_some(),
                "{}",
                row["field"]
            );
        }
    }
    #[test]
    fn complete_review_sentences_keep_numbers_negation_quotes_and_paths() {
        for text in [
            "The selected clause names `src/lib.rs`.",
            "The source says “No execution proof.”",
            "The source gives 3 retries.",
            "The relevant directory is docs/.",
            "This rule does not authorize execution!",
            " The declared scope remains unknown. \n",
        ] {
            assert_eq!(issue(text), None, "{text}");
        }
    }
    #[test]
    fn obvious_unfinished_explanations_are_refused() {
        for text in [
            "",
            "Title only",
            "The selected/",
            "The source names `src/lib.rs.",
            "The rule states,",
            "The source says...",
            "The relevant path is docs/",
        ] {
            assert!(issue(text).is_some(), "{text}");
        }
    }
}
