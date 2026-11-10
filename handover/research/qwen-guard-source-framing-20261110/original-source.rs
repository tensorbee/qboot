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
pub(super) fn encode(_packet_json: &str, _guard_json: &str, _sources: &[String]) -> String {
    String::new()
}
