//! Local Qwen output accepted through qboot run 20261106083409-implementation-70e9,
//! then independently reviewed; provenance is retained in handover research.
pub fn valid_sha256(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::valid_sha256;

    #[test]
    fn independent_accepts_lowercase_hex() {
        for hash in [
            "0".repeat(64),
            "f".repeat(64),
            "0123456789abcdef".repeat(4),
            "deadbeef".repeat(8),
        ] {
            assert!(valid_sha256(&hash), "rejected valid hash: {hash:?}");
        }
    }

    #[test]
    fn independent_rejects_wrong_lengths() {
        for hash in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "f".repeat(128),
        ] {
            assert!(!valid_sha256(&hash), "accepted wrong-length hash: {hash:?}");
        }
    }

    #[test]
    fn independent_rejects_noncanonical_characters() {
        for replacement in ["A", "F", "g", "G", " ", "\n", "\0", ":", "-", "_"] {
            let hash = format!("{}{}", "a".repeat(63), replacement);
            assert!(!valid_sha256(&hash), "accepted invalid byte: {hash:?}");
        }
        assert!(!valid_sha256(&"é".repeat(32)));
        assert!(!valid_sha256(&"Ａ".repeat(64)));
        assert!(!valid_sha256(&format!(" {}", "a".repeat(64))));
    }
}
