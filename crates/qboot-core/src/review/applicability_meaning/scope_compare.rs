//! Deterministic comparison: an assessment is not an actual model verdict.
pub(super) fn compare(proposed: &str, assessed: &str) -> Result<&'static str, String> {
    let valid = |value: &str| matches!(value, "applicable" | "not_applicable" | "uncertain");
    if !valid(proposed) || !valid(assessed) {
        return Err("Compare only the fixed applicability enums.".into());
    }
    Ok(if proposed == assessed {
        "supported"
    } else if assessed == "uncertain" {
        "uncertain"
    } else {
        "unsupported"
    })
}
#[cfg(test)]
mod tests {
    use super::compare;
    #[test]
    fn all_nine_scope_pairs_have_explicit_rulings() {
        for (proposed, assessed, expected) in [
            ("applicable", "applicable", "supported"),
            ("not_applicable", "applicable", "unsupported"),
            ("uncertain", "applicable", "unsupported"),
            ("applicable", "not_applicable", "unsupported"),
            ("not_applicable", "not_applicable", "supported"),
            ("uncertain", "not_applicable", "unsupported"),
            ("applicable", "uncertain", "uncertain"),
            ("not_applicable", "uncertain", "uncertain"),
            ("uncertain", "uncertain", "supported"),
        ] {
            assert_eq!(
                compare(proposed, assessed).unwrap(),
                expected,
                "{proposed}/{assessed}"
            );
        }
    }
    #[test]
    fn invalid_scope_values_cannot_choose_a_verdict() {
        for bad in [
            "",
            "supported",
            "not applicable",
            "APPlicABLE",
            "/applicability",
        ] {
            assert!(compare(bad, "applicable").is_err());
            assert!(compare("applicable", bad).is_err());
        }
    }
}
