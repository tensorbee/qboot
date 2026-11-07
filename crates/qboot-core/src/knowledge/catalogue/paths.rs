//! Local Qwen output accepted through qboot run 20261106082234-implementation-049c,
//! then independently reviewed; provenance is retained in handover research.
pub fn valid_physical_path(path: &str) -> bool {
    let bytes = path.as_bytes();

    if bytes.is_empty() || bytes.len() > 2048 {
        return false;
    }

    if bytes[0] == b'/' {
        return false;
    }

    for &b in bytes {
        if b == b'\\' || b == b'#' {
            return false;
        }
    }

    for c in path.chars() {
        if c.is_control() {
            return false;
        }
    }

    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }

    for component in path.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return false;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::valid_physical_path;

    #[test]
    fn independent_accepts_lexically_safe_paths() {
        for path in [
            "a",
            "docs/contracts/api.md",
            "safe name.md",
            " ",
            "目录/café.md",
            ".hidden/file",
            "a/.../b",
            "dir/a:b",
            "1:ok",
            "é:ok",
            "$HOME/data",
        ] {
            assert!(valid_physical_path(path), "rejected safe path: {path:?}");
        }
    }

    #[test]
    fn independent_rejects_invalid_paths() {
        for path in [
            "",
            "/absolute",
            "//host/share",
            "a//b",
            "a/",
            ".",
            "..",
            "a/./b",
            "a/../b",
            "a\\b",
            "C:",
            "C:relative",
            "z:/file",
            "file#VIS",
            "\0",
            "a\n",
            "a\u{007f}",
            "a\u{0085}",
        ] {
            assert!(!valid_physical_path(path), "accepted unsafe path: {path:?}");
        }
    }

    #[test]
    fn independent_enforces_utf8_byte_boundaries() {
        assert!(valid_physical_path(&"a".repeat(2048)));
        assert!(!valid_physical_path(&"a".repeat(2049)));
        assert!(valid_physical_path(&"é".repeat(1024)));
        assert!(!valid_physical_path(&"é".repeat(1025)));
    }
}
