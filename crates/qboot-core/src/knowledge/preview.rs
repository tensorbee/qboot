//! Parent-authored display helper after the eighth Qwen fixture stopped.
//! This truncates an explicitly labelled preview, never normative model context.
pub fn utf8_prefix(text: &str, max_bytes: usize) -> (&str, bool) {
    let end = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .take_while(|&index| index <= max_bytes)
        .last()
        .unwrap_or(0);
    (&text[..end], end < text.len())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::utf8_prefix;

    #[test]
    fn independent_fixed_multibyte_boundaries_and_maximum_limit() {
        let raw = String::from("Aé中🦀Z");
        let cases = [
            (0, "", true),
            (1, "A", true),
            (2, "A", true),
            (3, "Aé", true),
            (4, "Aé", true),
            (5, "Aé", true),
            (6, "Aé中", true),
            (7, "Aé中", true),
            (8, "Aé中", true),
            (9, "Aé中", true),
            (10, "Aé中🦀", true),
            (11, "Aé中🦀Z", false),
            (12, "Aé中🦀Z", false),
            (usize::MAX, "Aé中🦀Z", false),
        ];
        for (limit, expected, truncated) in cases {
            let (prefix, cut) = utf8_prefix(&raw, limit);
            assert_eq!((prefix, cut), (expected, truncated), "limit {limit}");
            if !prefix.is_empty() {
                assert_eq!(prefix.as_ptr(), raw.as_ptr(), "must borrow original bytes");
            }
        }
    }

    #[test]
    fn independent_empty_zero_whitespace_nul_bom_and_crlf_are_exact() {
        for limit in [0, 1, 2, usize::MAX] {
            assert_eq!(utf8_prefix("", limit), ("", false));
        }
        assert_eq!(utf8_prefix("not empty", 0), ("", true));
        assert_eq!(utf8_prefix("  x\r\n", 4), ("  x\r", true));
        assert_eq!(utf8_prefix("  x\r\n", 5), ("  x\r\n", false));
        assert_eq!(utf8_prefix("\0\tZ ", 2), ("\0\t", true));
        assert_eq!(utf8_prefix("\0\tZ ", usize::MAX), ("\0\tZ ", false));
        assert_eq!(utf8_prefix("\u{feff}Café\n", 2), ("", true));
        assert_eq!(utf8_prefix("\u{feff}Café\n", 3), ("\u{feff}", true));
        assert_eq!(utf8_prefix("\u{feff}Café\n", 7), ("\u{feff}Caf", true));
        assert_eq!(utf8_prefix("\u{feff}Café\n", 8), ("\u{feff}Café", true));
        assert_eq!(utf8_prefix("\u{feff}Café\n", 9), ("\u{feff}Café\n", false));
    }

    #[test]
    fn independent_character_boundaries_do_not_expand_to_graphemes() {
        assert_eq!(utf8_prefix("e\u{301}", 1), ("e", true));
        assert_eq!(utf8_prefix("e\u{301}", 2), ("e", true));
        assert_eq!(utf8_prefix("e\u{301}", 3), ("e\u{301}", false));
        assert_eq!(utf8_prefix("👩\u{200d}💻", 3), ("", true));
        assert_eq!(utf8_prefix("👩\u{200d}💻", 4), ("👩", true));
        assert_eq!(utf8_prefix("👩\u{200d}💻", 6), ("👩", true));
        assert_eq!(utf8_prefix("👩\u{200d}💻", 7), ("👩\u{200d}", true));
        assert_eq!(utf8_prefix("👩\u{200d}💻", 10), ("👩\u{200d}", true));
        assert_eq!(utf8_prefix("👩\u{200d}💻", 11), ("👩\u{200d}💻", false));
    }

    #[test]
    fn independent_scalar_boundary_oracle_for_every_short_input_limit() {
        let inputs = [
            "",
            "ASCII\r\n\0 ",
            "ø中🦀",
            "e\u{301}👩\u{200d}💻",
            "\u{feff} café ",
        ];
        for literal in inputs {
            let text = literal.to_owned();
            let boundaries: Vec<usize> = text
                .char_indices()
                .map(|(index, _)| index)
                .chain(std::iter::once(text.len()))
                .collect();
            for limit in (0..=text.len() + 4).chain(std::iter::once(usize::MAX)) {
                let end = *boundaries
                    .iter()
                    .filter(|&&n| n <= limit)
                    .max()
                    .expect("zero boundary");
                let (prefix, truncated) = utf8_prefix(&text, limit);
                assert_eq!(
                    prefix.as_bytes(),
                    &text.as_bytes()[..end],
                    "{literal:?}, {limit}"
                );
                assert_eq!(truncated, end != text.len(), "{literal:?}, {limit}");
                assert!(prefix.len() <= limit);
                if !prefix.is_empty() {
                    assert_eq!(prefix.as_ptr(), text.as_ptr());
                }
            }
        }
    }

    #[test]
    fn the_disputed_five_byte_example_preserves_the_accent() {
        assert_eq!(utf8_prefix("héllo", 5), ("héll", true));
    }
}
