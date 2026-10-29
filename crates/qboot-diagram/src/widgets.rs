//! Wireframe widgets (spec/07 §4.5). A line splits into spans that cover every
//! character, in order.

use crate::geom::WidgetKind;

/// A run of one wireframe line: plain text or a widget (spec/07 §4.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: u16,
    pub text: String,
    pub widget: Option<WidgetKind>,
}

/// Split a line into spans covering every character in order (concatenating
/// `text` gives the line back; `start` is the char column).
pub fn parse_line(line: &str) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut spans: Vec<Span> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some((len, kind)) = match_widget(&chars[i..]) {
            let text: String = chars[i..i + len].iter().collect();
            spans.push(Span {
                start: col(i),
                text,
                widget: Some(kind),
            });
            i += len;
        } else {
            match spans.last_mut() {
                Some(span) if span.widget.is_none() => span.text.push(chars[i]),
                _ => spans.push(Span {
                    start: col(i),
                    text: chars[i].to_string(),
                    widget: None,
                }),
            }
            i += 1;
        }
    }
    spans
}

fn col(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}

fn match_widget(chars: &[char]) -> Option<(usize, WidgetKind)> {
    if let Some(n) = match_error(chars) {
        return Some((n, WidgetKind::Error));
    }
    if let Some(n) = match_empty(chars) {
        return Some((n, WidgetKind::Empty));
    }
    if let Some(n) = match_value(chars) {
        return Some((n, WidgetKind::Value));
    }
    if let Some(found) = match_radio(chars) {
        return Some(found);
    }
    if let Some(n) = match_table(chars) {
        return Some((n, WidgetKind::Table));
    }
    match_bracket(chars)
}

/// `!!` through the end of the line.
fn match_error(chars: &[char]) -> Option<usize> {
    (chars.len() >= 2 && chars[0] == '!' && chars[1] == '!').then_some(chars.len())
}

/// A `~~ … ~~` run with something between the markers.
fn match_empty(chars: &[char]) -> Option<usize> {
    if chars.len() < 5 || chars[0] != '~' || chars[1] != '~' {
        return None;
    }
    let mut i = 2;
    while i + 1 < chars.len() {
        if chars[i] == '~' && chars[i + 1] == '~' {
            return (i > 2).then_some(i + 2);
        }
        i += 1;
    }
    None
}

/// `{field}` with a non-empty word inside.
fn match_value(chars: &[char]) -> Option<usize> {
    if chars.first().copied() != Some('{') {
        return None;
    }
    let mut i = 1;
    if chars.get(i).is_none_or(|c| *c == '}' || c.is_whitespace()) {
        return None;
    }
    while chars
        .get(i)
        .is_some_and(|c| *c != '}' && !c.is_whitespace())
    {
        i += 1;
    }
    (chars.get(i).copied() == Some('}')).then_some(i + 1)
}

fn match_radio(chars: &[char]) -> Option<(usize, WidgetKind)> {
    if chars.len() >= 3 && chars[0] == '(' && chars[2] == ')' {
        return match chars[1] {
            ' ' => Some((3, WidgetKind::Radio)),
            'o' => Some((3, WidgetKind::RadioOn)),
            _ => None,
        };
    }
    None
}

/// `|cell|cell|…`: at least two cells, no spaces, starting and ending on `|`.
fn match_table(chars: &[char]) -> Option<usize> {
    if chars.first().copied() != Some('|') {
        return None;
    }
    let mut i = 0;
    let mut cells = 0;
    let mut end = 0;
    while chars.get(i).copied() == Some('|') {
        let mut j = i + 1;
        while chars.get(j).is_some_and(|c| *c != '|' && *c != ' ') {
            j += 1;
        }
        if j == i + 1 || chars.get(j).copied() != Some('|') {
            break;
        }
        cells += 1;
        end = j + 1;
        i = j;
    }
    (cells >= 2).then_some(end)
}

fn match_bracket(chars: &[char]) -> Option<(usize, WidgetKind)> {
    if chars.first().copied() != Some('[') {
        return None;
    }
    if let Some(n) = match_input(chars) {
        return Some((n, WidgetKind::Input));
    }
    if let Some(n) = match_checkbox(chars) {
        return Some((n, WidgetKind::Checkbox));
    }
    if let Some(n) = match_select(chars) {
        return Some((n, WidgetKind::Select));
    }
    match_button(chars).map(|n| (n, WidgetKind::Button))
}

/// `[____]`: one or more underscores.
fn match_input(chars: &[char]) -> Option<usize> {
    if chars.first().copied() != Some('[') || chars.get(1).copied() != Some('_') {
        return None;
    }
    let mut i = 1;
    while chars.get(i).copied() == Some('_') {
        i += 1;
    }
    (chars.get(i).copied() == Some(']')).then_some(i + 1)
}

/// `[x]` or `[ ]`.
fn match_checkbox(chars: &[char]) -> Option<usize> {
    if chars.len() >= 3
        && chars[0] == '['
        && chars[2] == ']'
        && (chars[1] == 'x' || chars[1] == ' ')
    {
        Some(3)
    } else {
        None
    }
}

/// `[ Label ▼]`: a space before `▼`, none before `]`.
fn match_select(chars: &[char]) -> Option<usize> {
    if chars.first().copied() != Some('[') || chars.get(1).copied() != Some(' ') {
        return None;
    }
    let mut i = 2;
    while i + 2 < chars.len() {
        if chars[i] == ' ' && chars[i + 1] == '▼' && chars[i + 2] == ']' {
            // Label is everything between the opening space and the space before ▼.
            return (i > 2).then_some(i + 3);
        }
        i += 1;
    }
    None
}

/// `[ Label ]`: spaces inside the brackets, label non-empty and not ending in `▼`.
fn match_button(chars: &[char]) -> Option<usize> {
    if chars.first().copied() != Some('[') || chars.get(1).copied() != Some(' ') {
        return None;
    }
    let mut i = 2;
    while i + 1 < chars.len() {
        if chars[i] == ' ' && chars[i + 1] == ']' {
            let ends_mark = chars.get(i - 1).copied() == Some('▼');
            return (i > 2 && !ends_mark).then_some(i + 2);
        }
        i += 1;
    }
    None
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn plain(start: u16, text: &str) -> Span {
        Span {
            start,
            text: text.to_string(),
            widget: None,
        }
    }

    fn widget(start: u16, text: &str, kind: WidgetKind) -> Span {
        Span {
            start,
            text: text.to_string(),
            widget: Some(kind),
        }
    }

    fn assert_covers(line: &str, spans: &[Span]) {
        let back: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(back, line, "spans must rebuild the line");
        let mut at = 0u16;
        for span in spans {
            assert_eq!(span.start, at, "start column of {:?}", span.text);
            at += u16::try_from(span.text.chars().count()).unwrap();
        }
        assert_eq!(usize::from(at), line.chars().count());
    }

    #[test]
    fn each_widget_is_one_span() {
        let cases = [
            ("[ Go ]", WidgetKind::Button),
            ("[ Sign in ]", WidgetKind::Button),
            ("[____]", WidgetKind::Input),
            ("[_]", WidgetKind::Input),
            ("[____________]", WidgetKind::Input),
            ("[x]", WidgetKind::Checkbox),
            ("[ ]", WidgetKind::Checkbox),
            ("( )", WidgetKind::Radio),
            ("(o)", WidgetKind::RadioOn),
            ("[ Go ▼]", WidgetKind::Select),
            ("[ Pick one ▼]", WidgetKind::Select),
            ("|a|b|", WidgetKind::Table),
            ("|name|status|", WidgetKind::Table),
            ("|name|status|role|", WidgetKind::Table),
            ("{value}", WidgetKind::Value),
            ("{status}", WidgetKind::Value),
            ("!! message", WidgetKind::Error),
            ("!!", WidgetKind::Error),
            ("~~ empty ~~", WidgetKind::Empty),
            ("~~ none yet ~~", WidgetKind::Empty),
        ];
        for (line, kind) in cases {
            let spans = parse_line(line);
            assert_eq!(spans, vec![widget(0, line, kind)], "{line}");
            assert_covers(line, &spans);
        }
    }

    #[test]
    fn mixed_lines_split_exactly() {
        let line = "Name [____] [ Save ] (o) {id}";
        let spans = parse_line(line);
        assert_eq!(
            spans,
            vec![
                plain(0, "Name "),
                widget(5, "[____]", WidgetKind::Input),
                plain(11, " "),
                widget(12, "[ Save ]", WidgetKind::Button),
                plain(20, " "),
                widget(21, "(o)", WidgetKind::RadioOn),
                plain(24, " "),
                widget(25, "{id}", WidgetKind::Value),
            ]
        );
        assert_covers(line, &spans);

        let line = "A [x] ( ) [ Pick ▼] |n|s| ~~ empty ~~ !! boom";
        let spans = parse_line(line);
        assert_eq!(
            spans,
            vec![
                plain(0, "A "),
                widget(2, "[x]", WidgetKind::Checkbox),
                plain(5, " "),
                widget(6, "( )", WidgetKind::Radio),
                plain(9, " "),
                widget(10, "[ Pick ▼]", WidgetKind::Select),
                plain(19, " "),
                widget(20, "|n|s|", WidgetKind::Table),
                plain(25, " "),
                widget(26, "~~ empty ~~", WidgetKind::Empty),
                plain(37, " "),
                widget(38, "!! boom", WidgetKind::Error),
            ]
        );
        assert_covers(line, &spans);
    }

    #[test]
    fn plain_text_merges_and_near_misses_stay_plain() {
        for line in [
            "",
            "hello world",
            "[nope]",
            "[not a widget]",
            "[  ]",
            "(x)",
            "( ) extra",
            "{ }",
            "{}",
            "|only|",
            "|a|b",
            "~~~~",
            "~~",
            "!",
            "[ ▼ ]",
            "[Select ▼]",
            "名前",
        ] {
            let spans = parse_line(line);
            if line.is_empty() {
                assert!(spans.is_empty());
            } else if line == "( ) extra" {
                assert_eq!(
                    spans,
                    vec![widget(0, "( )", WidgetKind::Radio), plain(3, " extra")]
                );
            } else {
                assert_eq!(spans, vec![plain(0, line)], "{line:?} -> {spans:?}");
            }
            assert_covers(line, &spans);
        }
    }

    #[test]
    fn columns_count_chars_and_error_takes_the_rest() {
        let line = "名前 [ 次 ]";
        assert_eq!(
            parse_line(line),
            vec![plain(0, "名前 "), widget(3, "[ 次 ]", WidgetKind::Button)]
        );
        let line = "before !! required [x]";
        assert_eq!(
            parse_line(line),
            vec![
                plain(0, "before "),
                widget(7, "!! required [x]", WidgetKind::Error)
            ]
        );
        // A table stops at the last closed cell; the tail is plain.
        let line = "cols |name|status| end";
        assert_eq!(
            parse_line(line),
            vec![
                plain(0, "cols "),
                widget(5, "|name|status|", WidgetKind::Table),
                plain(18, " end"),
            ]
        );
        // Checkbox is exactly `[x]` / `[ ]`; spaces make a button.
        assert_eq!(
            parse_line("[ x ]"),
            vec![widget(0, "[ x ]", WidgetKind::Button)]
        );
        // Select needs `▼]` with no space before the bracket.
        assert_eq!(parse_line("[ Go ▼ ]"), vec![plain(0, "[ Go ▼ ]")]);
    }
}
