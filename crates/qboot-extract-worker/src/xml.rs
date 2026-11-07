//! Bounded namespace-aware XML; DTDs/custom entities are never evaluated.
use qboot_core::knowledge::extractor::Policy;
use quick_xml::{events::Event, name::ResolveResult, reader::NsReader};
use std::collections::{BTreeMap, BTreeSet};
pub const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const STRICT_WORD: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
pub const REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
pub const OFFICE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub const STRICT_REL: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
#[derive(Default)]
pub struct Budget {
    pub xml_bytes: usize,
    pub events: usize,
    pub text_bytes: usize,
    pub paragraphs: usize,
}
pub enum Token {
    Open {
        ns: String,
        name: String,
        attrs: BTreeMap<(String, String), String>,
    },
    Close {
        ns: String,
        name: String,
    },
    Text(String),
}
fn namespace(value: ResolveResult<'_>) -> Result<String, String> {
    match value {
        ResolveResult::Bound(ns) => Ok(ns.as_ref().into()),
        ResolveResult::Unbound => Ok(String::new()),
        ResolveResult::Unknown(_) => Err("Undeclared XML namespace prefix".into()),
    }
}
pub fn walk(
    bytes: &[u8],
    policy: &Policy,
    budget: &mut Budget,
    mut consume: impl FnMut(Token, &mut Budget) -> Result<(), String>,
) -> Result<(), String> {
    let mut reader = NsReader::from_reader(bytes);
    reader.config_mut().expand_empty_elements = true;
    let mut buffer = Vec::new();
    let mut depth = 0usize;
    let mut roots = 0usize;
    loop {
        budget.events = budget
            .events
            .checked_add(1)
            .ok_or("XML event count overflow")?;
        if budget.events > policy.xml_events {
            return Err("XML event limit exceeded".into());
        }
        let (resolved, event) = reader
            .read_resolved_event_into(&mut buffer)
            .map_err(|e| e.to_string())?;
        let ns = namespace(resolved)?;
        match event {
            Event::Start(ref e) => {
                if depth == 0 {
                    roots += 1;
                    if roots > 1 {
                        return Err("Multiple XML roots".into());
                    }
                }
                depth += 1;
                if depth > policy.xml_depth {
                    return Err("XML nesting limit exceeded".into());
                }
                let name = e.local_name().as_ref().to_string();
                if name.len() > 128 || ns.len() > 512 {
                    return Err("XML name limit exceeded".into());
                }
                let mut attrs = BTreeMap::new();
                for attribute in e.attributes() {
                    let attribute = attribute.map_err(|e| e.to_string())?;
                    if attrs.len() >= 64 {
                        return Err("XML attribute population exceeds its limit".into());
                    }
                    let (ans, local) = reader.resolver().resolve_attribute(attribute.key);
                    let ans = namespace(ans)?;
                    let value = attribute
                        .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                        .map_err(|e| e.to_string())?;
                    if ans.len() > 512 || local.as_ref().len() > 128 || value.len() > 2048 {
                        return Err("XML attribute limit exceeded".into());
                    }
                    if attrs
                        .insert((ans, local.as_ref().to_string()), value.into_owned())
                        .is_some()
                    {
                        return Err("Duplicate expanded XML attribute".into());
                    }
                }
                consume(Token::Open { ns, name, attrs }, budget)?;
            }
            Event::End(ref e) => {
                if depth == 0 {
                    return Err("Unbalanced XML".into());
                }
                consume(
                    Token::Close {
                        ns,
                        name: e.local_name().as_ref().to_string(),
                    },
                    budget,
                )?;
                depth -= 1;
            }
            Event::Text(e) => {
                let text = e.xml10_content().into_owned();
                if depth == 0 && !text.trim().is_empty() {
                    return Err("Text outside XML root".into());
                }
                consume(Token::Text(text), budget)?;
            }
            Event::CData(e) => consume(Token::Text(e.xml10_content().into_owned()), budget)?,
            Event::GeneralRef(e) => {
                let text = if let Some(c) = e.resolve_char_ref().map_err(|e| e.to_string())? {
                    c.to_string()
                } else {
                    match e.as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => return Err("Custom XML entities are unsupported".into()),
                    }
                    .into()
                };
                consume(Token::Text(text), budget)?;
            }
            Event::DocType(_) => return Err("XML DTDs are not allowed".into()),
            Event::PI(_) => return Err("XML processing instructions are unsupported".into()),
            Event::Decl(e) => {
                if e.version().map_err(|e| e.to_string())? != "1.0" {
                    return Err("Only XML 1.0 is supported".into());
                }
                if let Some(encoding) = e.encoding()
                    && !encoding
                        .map_err(|e| e.to_string())?
                        .eq_ignore_ascii_case("UTF-8")
                {
                    return Err("Only UTF-8 XML is supported; extraction is required".into());
                }
            }
            Event::Eof => {
                if depth != 0 || roots != 1 {
                    return Err("XML root is incomplete".into());
                }
                return Ok(());
            }
            Event::Comment(_) => {}
            Event::Empty(_) => return Err("Unexpected unexpanded XML element".into()),
        }
        buffer.clear();
    }
}
#[derive(Clone)]
pub struct Relationship {
    pub id: String,
    pub kind: String,
    pub target: String,
    pub external: bool,
}
pub fn relationships(
    bytes: &[u8],
    policy: &Policy,
    budget: &mut Budget,
) -> Result<Vec<Relationship>, String> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    let mut root = false;
    walk(bytes, policy, budget, |token, _| {
        if let Token::Open { ns, name, attrs } = token {
            if !root {
                if ns != REL || name != "Relationships" {
                    return Err("Invalid OPC relationships root".into());
                }
                root = true;
            } else if ns == REL && name == "Relationship" {
                let get = |key: &str| {
                    attrs
                        .get(&(String::new(), key.into()))
                        .cloned()
                        .ok_or_else(|| format!("Missing relationship {key}"))
                };
                let id = get("Id")?;
                if id.is_empty() || !seen.insert(id.clone()) {
                    return Err("Duplicate or empty relationship ID".into());
                }
                let mode = attrs
                    .get(&(String::new(), "TargetMode".into()))
                    .map(String::as_str)
                    .unwrap_or("Internal");
                if !matches!(mode, "Internal" | "External") {
                    return Err("Unknown relationship target mode".into());
                }
                result.push(Relationship {
                    id,
                    kind: get("Type")?,
                    target: get("Target")?,
                    external: mode == "External",
                });
            }
        }
        Ok(())
    })?;
    Ok(result)
}
fn word(ns: &str) -> bool {
    matches!(ns, WORD | STRICT_WORD)
}
pub struct Paragraph {
    pub ordinal: u32,
    pub text: String,
    pub note: Option<String>,
}
pub struct Story {
    pub root: String,
    pub note_ids: BTreeSet<String>,
    pub paragraphs: Vec<Paragraph>,
    pub count: u32,
    pub complete: bool,
    pub header_refs: BTreeSet<String>,
    pub footnotes: BTreeSet<String>,
    pub endnotes: BTreeSet<String>,
}
pub fn story(bytes: &[u8], policy: &Policy, budget: &mut Budget) -> Result<Story, String> {
    let mut result = Story {
        root: String::new(),
        note_ids: BTreeSet::new(),
        paragraphs: Vec::new(),
        count: 0,
        complete: true,
        header_refs: BTreeSet::new(),
        footnotes: BTreeSet::new(),
        endnotes: BTreeSet::new(),
    };
    let mut stack = Vec::<Paragraph>::new();
    let mut text_depth = 0usize;
    let mut note = None;
    let mut root = false;
    let mut element_depth = 0usize;
    let mut body_depth = None;
    let mut bodies = 0usize;
    walk(bytes, policy, budget, |token, budget| {
        match token {
            Token::Open { ns, name, attrs } => {
                element_depth += 1;
                if !root {
                    if !word(&ns)
                        || !matches!(
                            name.as_str(),
                            "document" | "hdr" | "ftr" | "footnotes" | "endnotes"
                        )
                    {
                        return Err("Unsupported WordprocessingML story root".into());
                    }
                    root = true;
                    result.root = name.clone();
                }
                if name == "AlternateContent" {
                    return Err("Alternate XML content needs explicit extraction".into());
                }
                if !word(&ns) {
                    result.complete = false;
                    return Ok(());
                }
                if name.starts_with("move") {
                    return Err("Moved revisions need explicit extraction".into());
                }
                match name.as_str() {
                    "body" => {
                        if result.root != "document" || element_depth != 2 || bodies != 0 {
                            return Err("Unsupported or repeated Word document body".into());
                        }
                        bodies += 1;
                        body_depth = Some(element_depth);
                    }
                    "ins" | "del" | "delText" | "moveFrom" | "moveTo" | "altChunk"
                    | "contentPart" => {
                        return Err(
                            "Revisions or alternative document content need explicit extraction"
                                .into(),
                        );
                    }
                    "tbl" | "drawing" | "pict" | "object" | "txbxContent" | "fldChar"
                    | "instrText" | "commentReference" | "vanish" | "webHidden" | "sdt"
                    | "dataBinding" | "fldSimple" => result.complete = false,
                    "footnote" | "endnote" => {
                        if !matches!(result.root.as_str(), "footnotes" | "endnotes") {
                            return Err("Note definition is outside its note story".into());
                        }
                        if note.is_some() {
                            return Err("Nested note containers are unsupported".into());
                        }
                        let id = attrs
                            .iter()
                            .find(|((ns, key), _)| word(ns) && key == "id")
                            .map(|(_, value)| value)
                            .ok_or("Missing note definition ID")?;
                        let id = id
                            .parse::<i32>()
                            .map_err(|_| "Invalid note definition ID")?
                            .to_string();
                        if !result.note_ids.insert(id.clone()) {
                            return Err("Duplicate note definition ID".into());
                        }
                        note = Some(id);
                    }
                    "p" => {
                        if result.root == "document" && body_depth.is_none() {
                            return Err("Main document paragraph is outside its body".into());
                        }
                        budget.paragraphs += 1;
                        if budget.paragraphs > policy.text_units {
                            return Err("Word paragraph population exceeds its limit".into());
                        }
                        result.count = result
                            .count
                            .checked_add(1)
                            .ok_or("Word paragraph counter overflow")?;
                        stack.push(Paragraph {
                            ordinal: result.count,
                            text: String::new(),
                            note: note.clone(),
                        });
                    }
                    "t" => {
                        if stack.is_empty() {
                            return Err("Word text has no paragraph anchor".into());
                        }
                        text_depth += 1;
                    }
                    "tab" => append(&mut stack, "\t", budget, policy)?,
                    "br" | "cr" => append(&mut stack, "\n", budget, policy)?,
                    "noBreakHyphen" => append(&mut stack, "\u{2011}", budget, policy)?,
                    "softHyphen" => append(&mut stack, "\u{00ad}", budget, policy)?,
                    "headerReference" | "footerReference" => {
                        if let Some(id) = attrs
                            .iter()
                            .find(|((ns, key), _)| {
                                matches!(ns.as_str(), OFFICE_REL | STRICT_REL) && key == "id"
                            })
                            .map(|(_, v)| v.clone())
                        {
                            result.header_refs.insert(id);
                        } else {
                            return Err("Missing header/footer relationship ID".into());
                        }
                    }
                    "footnoteReference" | "endnoteReference" => {
                        let id = attrs
                            .iter()
                            .find(|((ns, key), _)| word(ns) && key == "id")
                            .map(|(_, v)| v.clone())
                            .ok_or("Missing note ID")?;
                        let number = id.parse::<i32>().map_err(|_| "Invalid note reference ID")?;
                        if number <= 0 {
                            return Err("Note references must identify a non-separator note".into());
                        }
                        let id = number.to_string();
                        if name == "footnoteReference" {
                            result.footnotes.insert(id);
                        } else {
                            result.endnotes.insert(id);
                        }
                    }
                    "document"
                    | "hdr"
                    | "ftr"
                    | "footnotes"
                    | "endnotes"
                    | "r"
                    | "rPr"
                    | "pPr"
                    | "sectPr"
                    | "rFonts"
                    | "b"
                    | "bCs"
                    | "i"
                    | "iCs"
                    | "u"
                    | "strike"
                    | "dstrike"
                    | "sz"
                    | "szCs"
                    | "color"
                    | "highlight"
                    | "lang"
                    | "spacing"
                    | "jc"
                    | "ind"
                    | "keepNext"
                    | "keepLines"
                    | "pageBreakBefore"
                    | "outlineLvl"
                    | "pgSz"
                    | "pgMar"
                    | "cols"
                    | "docGrid"
                    | "titlePg"
                    | "type"
                    | "textDirection"
                    | "pStyle"
                    | "rStyle"
                    | "proofErr"
                    | "bookmarkStart"
                    | "bookmarkEnd"
                    | "separator"
                    | "continuationSeparator" => {}
                    _ => result.complete = false,
                }
            }
            Token::Close { ns, name } => {
                if word(&ns) {
                    match name.as_str() {
                        "t" => {
                            text_depth = text_depth.checked_sub(1).ok_or("Unbalanced Word text")?;
                        }
                        "p" => {
                            let paragraph = stack.pop().ok_or("Unbalanced Word paragraph")?;
                            if !paragraph.text.trim().is_empty() {
                                result.paragraphs.push(paragraph);
                            }
                        }
                        "footnote" | "endnote" => note = None,
                        "body" => body_depth = None,
                        _ => {}
                    }
                }
                element_depth = element_depth
                    .checked_sub(1)
                    .ok_or("Unbalanced Word structure")?;
            }
            Token::Text(text) if text_depth > 0 => append(&mut stack, &text, budget, policy)?,
            _ => {}
        }
        Ok(())
    })?;
    if result.root == "document" && bodies != 1 {
        return Err("Main document has no unique body".into());
    }
    if result.root != "document"
        && (!result.header_refs.is_empty()
            || !result.footnotes.is_empty()
            || !result.endnotes.is_empty())
    {
        result.complete = false; // Nested story references are not followed.
    }
    result.paragraphs.sort_by_key(|p| p.ordinal);
    Ok(result)
}
fn append(
    stack: &mut [Paragraph],
    text: &str,
    budget: &mut Budget,
    policy: &Policy,
) -> Result<(), String> {
    if let Some(paragraph) = stack.last_mut() {
        budget.text_bytes = budget
            .text_bytes
            .checked_add(text.len())
            .ok_or("Word text size overflow")?;
        if budget.text_bytes > policy.text_bytes || text.contains('\0') {
            return Err("Word text exceeds its limit or contains NUL".into());
        }
        paragraph.text.push_str(text);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn declared_legacy_encodings_cannot_silently_change_source_meaning() {
        let xml = format!(
            r#"<?xml version="1.0" encoding="ISO-8859-1"?><w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:t>Café</w:t></w:r></w:p></w:body></w:document>"#
        );
        assert!(story(xml.as_bytes(), &Policy::default(), &mut Budget::default()).is_err());
        let utf8 = xml.replace("ISO-8859-1", "UTF-8");
        assert_eq!(
            story(utf8.as_bytes(), &Policy::default(), &mut Budget::default())
                .unwrap()
                .paragraphs[0]
                .text,
            "Café"
        );
    }
    #[test]
    fn unsupported_word_content_and_invalid_main_structure_cannot_claim_complete() {
        let unknown = format!(
            r#"<w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:t>Known text.</w:t><w:sym w:font="Symbol" w:char="0041"/></w:r></w:p></w:body></w:document>"#
        );
        assert!(
            !story(
                unknown.as_bytes(),
                &Policy::default(),
                &mut Budget::default()
            )
            .unwrap()
            .complete
        );
        for content in [
            "<w:p><w:r><w:t>Outside body.</w:t></w:r></w:p>",
            "<w:body/><w:body/>",
        ] {
            let xml = format!(r#"<w:document xmlns:w="{WORD}">{content}</w:document>"#);
            assert!(story(xml.as_bytes(), &Policy::default(), &mut Budget::default()).is_err());
        }
    }
    #[test]
    fn entity_processing_and_xml_resource_limits_fail_closed() {
        for xml in [
            format!(
                r#"<!DOCTYPE document [<!ENTITY secret SYSTEM "file:///etc/passwd">]><w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:t>&secret;</w:t></w:r></w:p></w:body></w:document>"#
            ),
            format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:t>&custom;</w:t></w:r></w:p></w:body></w:document>"#
            ),
            format!(r#"<?process instruction?><w:document xmlns:w="{WORD}"/>"#),
        ] {
            assert!(story(xml.as_bytes(), &Policy::default(), &mut Budget::default()).is_err());
        }
        let xml = format!(
            r#"<w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:t>Too much.</w:t></w:r></w:p></w:body></w:document>"#
        );
        for policy in [
            Policy {
                xml_depth: 2,
                ..Policy::default()
            },
            Policy {
                xml_events: 2,
                ..Policy::default()
            },
            Policy {
                text_bytes: 2,
                ..Policy::default()
            },
        ] {
            assert!(story(xml.as_bytes(), &policy, &mut Budget::default()).is_err());
        }
    }
    #[test]
    fn hidden_and_dynamic_content_is_explicitly_incomplete() {
        for tag in ["vanish", "webHidden", "sdt", "dataBinding", "fldSimple"] {
            let xml = format!(
                r#"<w:document xmlns:w="{WORD}"><w:body><w:p><w:r><w:rPr><w:{tag}/></w:rPr><w:t>Potentially hidden or dynamic.</w:t></w:r></w:p></w:body></w:document>"#
            );
            assert!(
                !story(xml.as_bytes(), &Policy::default(), &mut Budget::default())
                    .unwrap()
                    .complete,
                "{tag} falsely claimed complete coverage"
            );
        }
    }
}
