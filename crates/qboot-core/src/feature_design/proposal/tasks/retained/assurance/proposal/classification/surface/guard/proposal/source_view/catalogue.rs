//! Engine-owned exact original spans; response IDs confer no source authority.
use super::{Value, invalid};
use serde_json::json;
use std::collections::BTreeSet;
#[derive(Default)]
pub(super) struct Catalogue {
    pub identities: Vec<Value>,
    pub parts: Vec<Part>,
}
pub(super) struct Part {
    pub document: usize,
    pub text: String,
}
impl Catalogue {
    pub fn add(&mut self, identity: Value, text: String) -> Result<Vec<usize>, String> {
        let document = self.identities.len();
        self.identities.push(identity);
        let mut ids = Vec::new();
        let paragraphs: Vec<_> = if text.is_empty() {
            vec![""]
        } else {
            text.split_inclusive("\n\n").collect()
        };
        for mut remaining in paragraphs {
            loop {
                let end = if let Some((limit, _)) = remaining.char_indices().nth(600) {
                    remaining[..limit]
                        .char_indices()
                        .rfind(|(_, c)| c.is_whitespace())
                        .map_or(limit, |(i, c)| i + c.len_utf8())
                } else {
                    remaining.len()
                };
                if self.parts.len() >= 4096 {
                    return Err(invalid("original source span population exceeds its bound"));
                }
                ids.push(self.parts.len());
                self.parts.push(Part {
                    document,
                    text: remaining[..end].to_owned(),
                });
                remaining = &remaining[end..];
                if remaining.is_empty() {
                    break;
                }
            }
        }
        Ok(ids)
    }
    pub fn resolve(&self, response: &Value) -> Result<Vec<Value>, String> {
        let refs: Vec<usize> = serde_json::from_value(
            response
                .get("source_refs")
                .cloned()
                .ok_or_else(|| invalid("select original source_refs only"))?,
        )
        .map_err(|e| invalid(&e.to_string()))?;
        let needs_refs = match (
            response["ruling"].as_str(),
            response["assessed_scope"].as_str(),
        ) {
            (Some("supported" | "unsupported"), None)
            | (None, Some("applicable" | "not_applicable")) => true,
            (Some("uncertain"), None) | (None, Some("uncertain")) => false,
            _ => {
                return Err(invalid(
                    "choose the fixed assessment type, never mixed verdicts",
                ));
            }
        };
        if refs.len() > 4
            || (refs.is_empty() && needs_refs)
            || refs.iter().collect::<BTreeSet<_>>().len() != refs.len()
        {
            return Err(invalid(
                "meaning assessment requires bounded original references",
            ));
        }
        refs.into_iter().map(|id| {
            let selected = self.parts.get(id).ok_or_else(|| invalid("source block ID is outside the original corpus"))?;
            let quote = &selected.text;
            if quote.trim().is_empty() || quote.chars().count() > 600 { return Err(invalid("choose a nonempty original source span of at most 600 characters")); }
            let identity = &self.identities[selected.document];
            if identity["path"].as_str().is_none_or(|path| path.chars().count() > 512) { return Err(invalid("selected source path exceeds the existing citation bound")); }
            Ok(json!({"path":identity["path"],"sha256":identity["sha256"],"basis":identity["basis"],"quote":quote}))
        }).collect()
    }
}
