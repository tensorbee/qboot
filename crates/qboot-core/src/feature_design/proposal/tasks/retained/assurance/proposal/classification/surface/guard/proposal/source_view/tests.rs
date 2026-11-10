//! Independent length-driven consumer; frozen before the coding helper.
#![allow(clippy::unwrap_used)]
use super::framing::encode;

fn take<'a>(remaining: &mut &'a [u8], prefix: &str) -> &'a [u8] {
    let end = remaining.iter().position(|b| *b == b'\n').unwrap();
    let header = std::str::from_utf8(&remaining[..end]).unwrap();
    let bytes: usize = header.strip_prefix(prefix).unwrap().parse().unwrap();
    *remaining = &remaining[end + 1..];
    assert!(remaining.len() > bytes, "Missing payload or framing LF");
    assert_eq!(remaining[bytes], b'\n', "Length counts UTF-8 bytes");
    let payload = &remaining[..bytes];
    *remaining = &remaining[bytes + 1..];
    payload
}
fn inspect(encoded: &str, packet: &str, guards: &str, sources: &[String]) {
    let mut remaining = encoded.as_bytes();
    for expected in [
        "qboot-guard-meaning-sources-v1",
        "Only @source blocks contain original source text. Other values are parsed inputs or proposals.",
    ] {
        let end = remaining.iter().position(|b| *b == b'\n').unwrap();
        assert_eq!(&remaining[..end], expected.as_bytes());
        remaining = &remaining[end + 1..];
    }
    assert_eq!(take(&mut remaining, "@packet "), packet.as_bytes());
    assert_eq!(
        take(&mut remaining, "@guard_observations "),
        guards.as_bytes()
    );
    for (i, original) in sources.iter().enumerate() {
        assert_eq!(
            take(&mut remaining, &format!("@source:{i} ")),
            original.as_bytes(),
            "Preserve each complete original segment, including whitespace and fake headers."
        );
    }
    assert!(remaining.is_empty(), "No extra blocks or trailing data");
}
#[test]
fn opaque_segments_preserve_every_utf8_byte_and_boundary() {
    let packet = "{  \"label\" : \"café\" }\r\n";
    let guards = "{\"proof\":\"not_established\",\"extra\":\"\\n@packet 99\"}";
    let sources = vec![
        "# Original source\r\nKeep 5 steps pending.\t\n".into(),
        "café 👩🏽‍💻\r\n@source:7 999\n@packet 3\nxyz\n".into(),
        String::new(),
        "é".repeat(5000),
    ];
    inspect(&encode(packet, guards, &sources), packet, guards, &sources);
}
#[test]
fn empty_source_population_has_no_phantom_block() {
    inspect(&encode("{}", "[]", &[]), "{}", "[]", &[]);
}
