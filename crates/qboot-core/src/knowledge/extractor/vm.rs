//! Local Qwen output accepted through qboot run 20261106102820-implementation-3787,
//! then independently reviewed; full failed/retried evidence is retained in handover.
pub fn parse_ps_vsz(output: &str) -> Option<u64> {
    if output.len() > 256 {
        return None;
    }
    let bytes = output.as_bytes();
    let trims = [0x09u8, 0x0A, 0x0B, 0x0C, 0x0D, 0x20];
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && trims.contains(&bytes[start]) {
        start += 1;
    }
    while end > start && trims.contains(&bytes[end - 1]) {
        end -= 1;
    }
    let trimmed = &bytes[start..end];
    if trimmed.is_empty() {
        return None;
    }
    let mut kib: u64 = 0;
    for &b in trimmed {
        if !b.is_ascii_digit() {
            return None;
        }
        kib = kib.checked_mul(10)?.checked_add((b - b'0') as u64)?;
    }
    if kib == 0 {
        return None;
    }
    kib.checked_add(1)?.checked_mul(1024)
}

#[cfg(test)]
mod tests {
    use super::parse_ps_vsz;

    #[test]
    fn independent_accepts_six_ascii_whitespace_bytes_and_leading_zeros() {
        for whitespace in ["\t", "\n", "\x0b", "\x0c", "\r", " "] {
            assert_eq!(
                parse_ps_vsz(&format!("{whitespace}1{whitespace}")),
                Some(2048)
            );
            assert_eq!(parse_ps_vsz(&format!("1{whitespace}2")), None);
        }
        assert_eq!(parse_ps_vsz("\t\n\x0b\x0c\r 1 \r\x0c\x0b\n\t"), Some(2048));
        assert_eq!(parse_ps_vsz("00001"), Some(2048));
        assert_eq!(parse_ps_vsz("000"), None);
    }

    #[test]
    fn independent_rejects_non_ascii_signs_and_inner_tokens() {
        for output in [
            "",
            " ",
            "0",
            "+1",
            "-1",
            "1 2",
            "1.0",
            "1e1",
            "0x1",
            "1\0",
            "١",
            "１",
            "\u{00a0}1",
            "1\u{00a0}",
            "\u{2003}1",
            "1\u{200b}",
        ] {
            assert_eq!(
                parse_ps_vsz(output),
                None,
                "accepted invalid protocol: {output:?}"
            );
        }
    }

    #[test]
    fn independent_enforces_raw_256_byte_admission_before_trim() {
        assert_eq!(parse_ps_vsz(&format!("{}1", " ".repeat(255))), Some(2048));
        assert_eq!(parse_ps_vsz(&format!("{}1", " ".repeat(256))), None);
        assert_eq!(parse_ps_vsz(&format!("{}1", "0".repeat(255))), Some(2048));
        assert_eq!(parse_ps_vsz(&format!("{}1", "0".repeat(256))), None);
    }

    #[test]
    fn independent_checks_decimal_add_and_rounding_overflow() {
        assert_eq!(
            parse_ps_vsz("18014398509481982"),
            Some(18_446_744_073_709_550_592)
        );
        for output in [
            "18014398509481983",
            "18446744073709551614",
            "18446744073709551615",
            "18446744073709551616",
            "999999999999999999999999999999",
        ] {
            assert_eq!(
                parse_ps_vsz(output),
                None,
                "accepted overflowing protocol: {output:?}"
            );
        }
    }
}
