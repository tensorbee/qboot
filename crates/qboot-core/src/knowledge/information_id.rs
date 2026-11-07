//! Local Qwen output accepted through qboot run 20261106093854-implementation-a9ce,
//! then independently reviewed; provenance is retained in handover research.
pub fn valid_information_id(value: &str) -> bool {
    let len = value.len();
    if !(1..=128).contains(&len) {
        return false;
    }
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::valid_information_id;

    #[test]
    fn independent_checks_every_ascii_byte_class() {
        let allowed = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        for byte in 0_u8..=127 {
            let value = char::from(byte).to_string();
            assert_eq!(
                valid_information_id(&value),
                allowed.contains(&byte),
                "ASCII byte {byte}"
            );
        }
    }

    #[test]
    fn independent_checks_byte_length_boundaries() {
        assert!(!valid_information_id(""));
        assert!(valid_information_id("a"));
        assert!(valid_information_id(&"a".repeat(128)));
        assert!(!valid_information_id(&"a".repeat(129)));
        assert!(valid_information_id(&"_".repeat(128)));
        assert!(!valid_information_id(&"é".repeat(64)));
    }

    #[test]
    fn independent_rejects_unicode_whitespace_and_path_ids() {
        for value in [
            "é",
            "中",
            "ß",
            "１",
            "\u{00a0}",
            "\u{200b}",
            " hi",
            "hi ",
            "hi\t",
            "\nhi",
            "hi\n",
            "hi\r\n",
            "hi\0",
            "hi hi",
            "../thing",
            "docs/readme",
            "C:note",
            "a.b",
            "id#1",
            "dir\\name",
            "https:thing",
        ] {
            assert!(
                !valid_information_id(value),
                "accepted invalid ID: {value:?}"
            );
        }
    }

    #[test]
    fn independent_accepts_plausible_information_ids() {
        for value in ["info-001", "USER_42", "a", "-", "_", "__doc--1"] {
            assert!(valid_information_id(value), "rejected valid ID: {value:?}");
        }
    }
}
