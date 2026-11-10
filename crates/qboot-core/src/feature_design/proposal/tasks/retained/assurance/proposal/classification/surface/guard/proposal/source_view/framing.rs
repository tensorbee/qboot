//! Pure byte framing. The caller owns source selection, JSON and token admission.
/// Encode opaque UTF-8 segments without parsing, escaping, normalizing or truncation.
/// Begin with these two exact lines, each followed by LF:
/// qboot-guard-meaning-sources-v1
/// Only @source blocks contain original source text. Other values are parsed inputs or proposals.
/// Then emit packet, guard observations, and each source in that order.
/// Header grammar: `@packet N\n`, `@guard_observations N\n`, `@source:I N\n`.
/// I is the zero-based source index. N counts UTF-8 BYTES in that exact segment.
/// Each header is followed by the entire segment and one framing LF, even if empty.
/// Segment newlines/CRLF, Unicode and header-looking text are ordinary payload.
/// Do not add any other bytes. Empty source lists are valid. No I/O or dependencies.
pub(super) fn encode(packet_json: &str, guard_json: &str, sources: &[String]) -> String {
    let mut out = String::new();
    out.push_str("qboot-guard-meaning-sources-v1\n");
    out.push_str("Only @source blocks contain original source text. Other values are parsed inputs or proposals.\n");
    out.push_str("@packet ");
    out.push_str(&packet_json.len().to_string());
    out.push('\n');
    out.push_str(packet_json);
    out.push('\n');
    out.push_str("@guard_observations ");
    out.push_str(&guard_json.len().to_string());
    out.push('\n');
    out.push_str(guard_json);
    out.push('\n');
    for (i, source) in sources.iter().enumerate() {
        out.push_str("@source:");
        out.push_str(&i.to_string());
        out.push(' ');
        out.push_str(&source.len().to_string());
        out.push('\n');
        out.push_str(source);
        out.push('\n');
    }
    out
}
