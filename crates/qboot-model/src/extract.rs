//! Output extraction (spec/02 §4 steps 2–4).

use serde_json::Value;

use crate::error::ModelError;

/// The JSON text inside model output: a fenced block's body, else the first `{`
/// to its matching `}` (brace matching that respects JSON strings).
pub fn extract_json(text: &str) -> Result<&str, ModelError> {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("```") {
        // Skip the info string (```json) to the end of the line.
        let body_start = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let body = &rest[body_start..];
        let end = body.find("```").unwrap_or(body.len());
        return extract_json(&body[..end]).or(Err(ModelError::NoJson));
    }
    let start = t.find('{').ok_or(ModelError::NoJson)?;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in t[start..].char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(&t[start..start + i + 1]);
                }
            }
            _ => {}
        }
    }
    // Unbalanced: hand the rest to the parser so it reports where it broke.
    Ok(&t[start..])
}

pub fn parse_json(text: &str) -> Result<Value, ModelError> {
    let json = extract_json(text)?;
    serde_json::from_str(json).map_err(|e| ModelError::JsonParse {
        line: e.line(),
        column: e.column(),
        message: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fenced_block() {
        assert_eq!(
            extract_json("```json\n{\"a\": 1}\n```").ok(),
            Some("{\"a\": 1}")
        );
    }

    #[test]
    fn prose_around_json_and_braces_in_strings() {
        let text = "Here you go: {\"a\": \"}{\\\"\", \"b\": {\"c\": 2}} thanks";
        assert_eq!(
            extract_json(text).ok(),
            Some("{\"a\": \"}{\\\"\", \"b\": {\"c\": 2}}")
        );
    }

    #[test]
    fn errors() {
        assert!(matches!(
            extract_json("no json here"),
            Err(ModelError::NoJson)
        ));
        match parse_json("{\"a\": 1,,}") {
            Err(ModelError::JsonParse { line: 1, .. }) => {}
            other => panic!("unexpected {other:?}"),
        }
    }
}
