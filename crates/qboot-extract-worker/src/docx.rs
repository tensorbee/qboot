//! Read selected package XML in memory; never unpack archive entries.
use crate::xml::{self, Budget, Token};
use qboot_core::{
    hash::sha256_hex,
    knowledge::{
        catalogue::valid_physical_path,
        extracted::{
            BinaryAnchor, BinaryFormat, DocxPartCoverage, ExtractedUnit, ExtractionCoverage,
            ExtractionOutcome,
        },
        extractor::{ExtractionResult, Policy},
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
};
use zip::{CompressionMethod, ZipArchive, read::ZipReadOptions};
fn part_target(base: &str, target: &str) -> Result<String, String> {
    if target.is_empty()
        || target.len() > 2048
        || target.contains(['\\', '#', '?'])
        || target.starts_with("//")
        || target.contains(':')
    {
        return Err("Invalid internal package target".into());
    }
    let mut decoded = Vec::new();
    let bytes = target.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Invalid escaped package target".into());
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|e| e.to_string())?;
            decoded.push(u8::from_str_radix(hex, 16).map_err(|e| e.to_string())?);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let target = String::from_utf8(decoded).map_err(|e| e.to_string())?;
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        base.rsplit_once('/')
            .map_or(Vec::new(), |(parent, _)| parent.split('/').collect())
    };
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err("Package target escapes its root".into());
                }
            }
            other => parts.push(other),
        }
    }
    let result = parts.join("/");
    if !valid_physical_path(&result) || !result.ends_with(".xml") {
        return Err("Package target is not an XML part".into());
    }
    Ok(result)
}
fn rels_path(part: &str) -> String {
    part.rsplit_once('/').map_or_else(
        || format!("_rels/{part}.rels"),
        |(parent, name)| format!("{parent}/_rels/{name}.rels"),
    )
}
fn relationship_kind(kind: &str) -> Option<&str> {
    kind.strip_prefix(&format!("{}/", xml::OFFICE_REL))
        .or_else(|| kind.strip_prefix(&format!("{}/", xml::STRICT_REL)))
}
fn read_part(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    policy: &Policy,
    budget: &mut Budget,
) -> Result<Vec<u8>, String> {
    let entry = archive
        .by_name_with_options(name, ZipReadOptions::new().enforce_header_consistency(true))
        .map_err(|e| e.to_string())?;
    let limit = policy
        .xml_part_bytes
        .min(policy.xml_total_bytes.saturating_sub(budget.xml_bytes));
    if entry.size() > limit as u64 {
        return Err("XML part exceeds a decompression limit".into());
    }
    let mut bytes = Vec::new();
    entry
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("Actual decompressed XML exceeds its limit".into());
    }
    budget.xml_bytes += bytes.len();
    Ok(bytes)
}
pub fn extract(raw: &[u8], policy: &Policy) -> Result<ExtractionResult, String> {
    policy.validate().map_err(|e| e.to_string())?;
    if raw.is_empty() || raw.len() > policy.raw_bytes {
        return Err("DOCX input is empty or over its byte limit".into());
    }
    let mut archive = ZipArchive::new(Cursor::new(raw)).map_err(|e| e.to_string())?;
    if archive.is_empty() || archive.len() > policy.zip_entries || archive.has_duplicate_names() {
        return Err("ZIP member population is empty, duplicated or over its limit".into());
    }
    let mut names = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index_with_options(
                index,
                ZipReadOptions::new().enforce_header_consistency(true),
            )
            .map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?;
        let path = if entry.is_dir() {
            name.trim_end_matches('/')
        } else {
            name.as_ref()
        };
        if !valid_physical_path(path) || !folded.insert(path.to_ascii_lowercase()) {
            return Err("ZIP member path is unsafe or ambiguous".into());
        }
        if entry.encrypted()
            || !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err("Encrypted or unsupported ZIP compression".into());
        }
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & 0o170000;
            if !matches!(kind, 0 | 0o040000 | 0o100000) {
                return Err("ZIP links and special entries are not allowed".into());
            }
        }
        names.insert(name.to_string());
    }
    archive
        .validate_header_consistency()
        .map_err(|e| e.to_string())?;
    let mut budget = Budget::default();
    let types = read_part(&mut archive, "[Content_Types].xml", policy, &mut budget)?;
    let mut main_types = BTreeMap::new();
    let mut types_root = false;
    xml::walk(&types, policy, &mut budget, |token, _| {
        if let Token::Open { ns, name, attrs } = token {
            if !types_root {
                if ns != "http://schemas.openxmlformats.org/package/2006/content-types"
                    || name != "Types"
                {
                    return Err("Invalid package content-types root".into());
                }
                types_root = true;
            } else if ns == "http://schemas.openxmlformats.org/package/2006/content-types"
                && name == "Override"
            {
                let path = attrs
                    .get(&(String::new(), "PartName".into()))
                    .ok_or("Missing content-type part name")?;
                let kind = attrs
                    .get(&(String::new(), "ContentType".into()))
                    .ok_or("Missing part content type")?;
                if path.ends_with(".xml") {
                    let path = part_target("", path)?;
                    if main_types.insert(path, kind.clone()).is_some() {
                        return Err("Duplicate part content type".into());
                    }
                }
            }
        }
        Ok(())
    })?;
    let root_rels = read_part(&mut archive, "_rels/.rels", policy, &mut budget)?;
    let relations = xml::relationships(&root_rels, policy, &mut budget)?;
    let mains: Vec<_> = relations
        .iter()
        .filter(|r| relationship_kind(&r.kind) == Some("officeDocument"))
        .collect();
    if mains.len() != 1 || mains[0].external {
        return Err("Package has no unique internal main document".into());
    }
    let main = part_target("", &mains[0].target)?;
    if main_types.get(&main).map(String::as_str)
        != Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml")
    {
        return Err("Unsupported or missing main document content type".into());
    }
    let main_bytes = read_part(&mut archive, &main, policy, &mut budget)?;
    let main_story = xml::story(&main_bytes, policy, &mut budget)?;
    if main_story.root != "document" {
        return Err("Main part is not a Word document".into());
    }
    let mut found_headers = BTreeSet::new();
    let header_refs = main_story.header_refs.clone();
    let footnotes = main_story.footnotes.clone();
    let endnotes = main_story.endnotes.clone();
    let mut selected = BTreeMap::from([(main.clone(), ("document".to_string(), main_story))]);
    let mut notices = Vec::new();
    let rel_path = rels_path(&main);
    if names.contains(&rel_path) {
        let data = read_part(&mut archive, &rel_path, policy, &mut budget)?;
        for relation in xml::relationships(&data, policy, &mut budget)? {
            let Some(kind) = relationship_kind(&relation.kind) else {
                continue;
            };
            let wanted = match kind {
                "header" | "footer" => header_refs.contains(&relation.id),
                "footnotes" => !footnotes.is_empty(),
                "endnotes" => !endnotes.is_empty(),
                _ => false,
            };
            if wanted {
                if relation.external {
                    return Err("External document stories are not fetched".into());
                }
                let part = part_target(&main, &relation.target)?;
                if matches!(kind, "header" | "footer") {
                    found_headers.insert(relation.id.clone());
                }
                if let Some((prior, _)) = selected.get(&part) {
                    if prior == kind {
                        continue;
                    }
                    return Err("A document story has ambiguous roles".into());
                }
                let bytes = read_part(&mut archive, &part, policy, &mut budget)?;
                let story = xml::story(&bytes, policy, &mut budget)?;
                let expected = match kind {
                    "header" => "hdr",
                    "footer" => "ftr",
                    other => other,
                };
                if story.root != expected {
                    return Err("Related story has the wrong XML root".into());
                }
                if kind == "footnotes" && !footnotes.is_subset(&story.note_ids) {
                    return Err("Referenced footnote ID is missing".into());
                }
                if kind == "endnotes" && !endnotes.is_subset(&story.note_ids) {
                    return Err("Referenced endnote ID is missing".into());
                }
                selected.insert(part, (kind.into(), story));
            } else if relation.external || matches!(kind, "comments" | "styles" | "numbering") {
                if let Some((_, story)) = selected.get_mut(&main) {
                    story.complete = false;
                }
                note(&mut notices,"External targets, comments, style effects or automatic numbering are not fully represented in extracted paragraphs.".into());
            }
        }
    }
    if !header_refs.is_subset(&found_headers) {
        return Err("Referenced header/footer story is missing".into());
    }
    if (!footnotes.is_empty() && !selected.values().any(|(kind, _)| kind == "footnotes"))
        || (!endnotes.is_empty() && !selected.values().any(|(kind, _)| kind == "endnotes"))
    {
        return Err("Referenced note story is missing".into());
    }
    let mut units = Vec::new();
    let mut parts = Vec::new();
    let mut order = vec![main.clone()];
    order.extend(selected.keys().filter(|p| **p != main).cloned());
    for part in order {
        let (kind, story) = selected.remove(&part).ok_or("Selected story disappeared")?;
        if !story.complete {
            note(
                &mut notices,
                format!(
                    "Part {part} contains layout, fields or other content not fully represented by paragraphs."
                ),
            );
        }
        for paragraph in story.paragraphs {
            if kind == "footnotes"
                && !paragraph
                    .note
                    .as_ref()
                    .is_some_and(|id| footnotes.contains(id))
            {
                continue;
            }
            if kind == "endnotes"
                && !paragraph
                    .note
                    .as_ref()
                    .is_some_and(|id| endnotes.contains(id))
            {
                continue;
            }
            if units.len() >= policy.text_units {
                return Err("Extracted Word unit population exceeds its limit".into());
            }
            units.push(ExtractedUnit {
                number: units.len() as u32 + 1,
                anchor: BinaryAnchor::DocxParagraph {
                    part: part.clone(),
                    paragraph: paragraph.ordinal,
                },
                text: paragraph.text,
            });
        }
        parts.push(DocxPartCoverage {
            part,
            paragraphs: story.count,
            complete: story.complete,
        });
    }
    parts.sort_by(|a, b| a.part.cmp(&b.part));
    let outcome = if units.is_empty() {
        note(
            &mut notices,
            "The document has no usable extracted text.".into(),
        );
        ExtractionOutcome::ExtractionNeeded
    } else if parts.iter().any(|p| !p.complete) {
        ExtractionOutcome::Partial
    } else {
        ExtractionOutcome::Ready
    };
    Ok(ExtractionResult {
        raw_sha256: sha256_hex(raw),
        format: BinaryFormat::Docx,
        outcome,
        notices,
        units,
        coverage: ExtractionCoverage::Docx {
            main_part: main,
            parts,
        },
    })
}
fn note(notes: &mut Vec<String>, text: String) {
    if notes.len() < 127 {
        notes.push(text.chars().take(2048).collect());
    } else if notes.len() == 127 {
        notes.push("Further part limitations are recorded in coverage.".into());
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use qboot_core::knowledge::extracted::{BinaryAnchor, ExtractionOutcome};
    #[test]
    fn missing_referenced_stories_and_invalid_main_parts_cannot_claim_complete_extraction() {
        for raw in [
            include_bytes!("../tests/fixtures/missing-header.docx").as_slice(),
            include_bytes!("../tests/fixtures/missing-note.docx").as_slice(),
            include_bytes!("../tests/fixtures/wrong-main-root.docx").as_slice(),
            include_bytes!("../tests/fixtures/wrong-main-type.docx").as_slice(),
        ] {
            assert!(
                extract(raw, &Policy::default()).is_err(),
                "accepted an incomplete or invalid document package"
            );
        }
    }
    #[test]
    fn archive_population_and_actual_xml_decompression_are_bounded() {
        let raw = include_bytes!("../tests/fixtures/simple.docx");
        for policy in [
            Policy {
                zip_entries: 1,
                ..Policy::default()
            },
            Policy {
                xml_part_bytes: 10,
                ..Policy::default()
            },
            Policy {
                xml_total_bytes: 10,
                ..Policy::default()
            },
        ] {
            assert!(extract(raw, &policy).is_err());
        }
        // Repeated content compresses well but admission uses decompressed bytes.
        use std::io::Write;
        let mut archive = zip::ZipArchive::new(Cursor::new(raw)).unwrap();
        let mut rebuilt = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            if name == "word/document.xml" {
                let text = String::from_utf8(bytes).unwrap();
                bytes = text.replace("Café", &"A".repeat(8192)).into_bytes();
            }
            rebuilt
                .start_file(
                    name,
                    zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .unwrap();
            rebuilt.write_all(&bytes).unwrap();
        }
        let compressed = rebuilt.finish().unwrap().into_inner();
        let policy = Policy {
            xml_part_bytes: 4096,
            ..Policy::default()
        };
        assert!(extract(&compressed, &policy).is_err());
        assert!(extract(&compressed, &Policy::default()).is_ok());
    }
    #[test]
    fn namespaced_body_headers_and_footnotes_retain_exact_paragraph_anchors() {
        let result = extract(
            include_bytes!("../tests/fixtures/simple.docx"),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(result.outcome, ExtractionOutcome::Ready);
        assert!(result.units.iter().any(|u| u.text == "Café & five steps. "
            && u.anchor
                == BinaryAnchor::DocxParagraph {
                    part: "word/document.xml".into(),
                    paragraph: 2
                }));
        assert!(result.units.iter().any(|u| u.text == "Header context."));
        assert!(
            result
                .units
                .iter()
                .any(|u| u.text == "Footnote requirement."
                    && u.anchor
                        == BinaryAnchor::DocxParagraph {
                            part: "word/footnotes.xml".into(),
                            paragraph: 2
                        })
        );
    }
    #[test]
    fn tables_are_explicitly_partial_and_revisions_or_unsafe_members_are_not_accepted() {
        let table = extract(
            include_bytes!("../tests/fixtures/table.docx"),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(table.outcome, ExtractionOutcome::Partial);
        assert!(table.units.iter().any(|u| u.text == "Pending"));
        assert!(
            extract(
                include_bytes!("../tests/fixtures/revision.docx"),
                &Policy::default()
            )
            .is_err()
        );
        assert!(
            extract(
                include_bytes!("../tests/fixtures/traversal.docx"),
                &Policy::default()
            )
            .is_err()
        );
    }
}
