//! IDs and trace tags (spec/03 §4, spec/04 §9): `[R-VIS-001]`,
//! `[R-VIS-001, A-VIS-004]`, `[ADR-0002]`.

/// Is `s` a qboot item ID?
pub fn is_id(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    let digits = |p: &str, n: usize| p.len() >= n && p.chars().all(|c| c.is_ascii_digit());
    let code = |p: &str| (3..=6).contains(&p.len()) && p.chars().all(|c| c.is_ascii_uppercase());
    match parts.as_slice() {
        [p, c, n] if matches!(*p, "Q" | "R" | "A") => {
            (code(c) && digits(n, 3))
                || (*c == "INTAKE" && n.starts_with('I') && digits(&n[1..], 1))
        }
        ["ADR", n] => digits(n, 4),
        ["STORY" | "TASK" | "E", n] => digits(n, 3),
        _ => false,
    }
}

/// Trace references also include story-local ACs and contract transitions.
/// These are not allocated IDs and do not affect the global high-water marks.
pub fn is_trace_id(s: &str) -> bool {
    is_id(s)
        || s.strip_prefix("AC")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        || s.strip_prefix("transition:").is_some_and(|s| {
            s.split_once('/').is_some_and(|(a, b)| {
                !a.is_empty() && !b.is_empty() && !s.contains(char::is_whitespace)
            })
        })
}

/// Every ID-shaped token in `text`, with its 1-based line (for impact lists).
pub fn id_references(text: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
        for token in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
            let token = token.trim_matches('-');
            if is_id(token) {
                out.push((token.to_string(), n));
            }
        }
    }
    out
}

/// A trace tag: `[ID, ID]` where every element is an ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceTag {
    pub ids: Vec<String>,
    /// Byte range of the whole tag, brackets included.
    pub start: usize,
    pub end: usize,
}

/// Trace tags in one run of inline text.
pub fn trace_tags(text: &str) -> Vec<TraceTag> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find('[').map(|i| i + from) {
        let Some(close) = text[open..].find(']').map(|i| i + open) else {
            break;
        };
        let inner = &text[open + 1..close];
        let ids: Vec<String> = inner.split(',').map(|s| s.trim().to_string()).collect();
        if !ids.is_empty() && ids.iter().all(|id| is_trace_id(id)) {
            out.push(TraceTag {
                ids,
                start: open,
                end: close + 1,
            });
        }
        from = open + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_ids() {
        for id in [
            "R-VIS-001",
            "A-ARC-120",
            "Q-STY-004",
            "ADR-0002",
            "STORY-012",
            "TASK-031",
            "E-003",
            "A-INTAKE-I6",
        ] {
            assert!(is_id(id), "{id}");
        }
        for not in [
            "R-VIS-1",
            "ADR-12",
            "X-VIS-001",
            "R-vis-001",
            "STORY12",
            "TASK-",
            "I6",
        ] {
            assert!(!is_id(not), "{not}");
        }
    }

    #[test]
    fn finds_trace_tags_and_skips_links() {
        let t = "Succeeds when users finish [R-VIS-001, A-VIS-004]. See [the docs](x) [ADR-0002]";
        let tags = trace_tags(t);
        assert_eq!(
            tags.iter().map(|t| t.ids.clone()).collect::<Vec<_>>(),
            vec![
                vec!["R-VIS-001".to_string(), "A-VIS-004".into()],
                vec!["ADR-0002".into()]
            ]
        );
        assert_eq!(&t[tags[0].start..tags[0].end], "[R-VIS-001, A-VIS-004]");
    }

    #[test]
    fn id_references_have_lines() {
        let refs = id_references("one R-VIS-001\n\ntwo (A-VIS-004) and STORY-012.\n");
        assert_eq!(
            refs,
            vec![
                ("R-VIS-001".to_string(), 1),
                ("A-VIS-004".into(), 3),
                ("STORY-012".into(), 3)
            ]
        );
    }
}
