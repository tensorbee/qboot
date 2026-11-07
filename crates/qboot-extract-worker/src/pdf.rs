//! Per-page extraction. Empty/unsupported pages retain explicit coverage gaps.
use qboot_core::{
    hash::sha256_hex,
    knowledge::{
        extracted::{
            BinaryAnchor, BinaryFormat, ExtractedUnit, ExtractionCoverage, ExtractionOutcome,
        },
        extractor::{ExtractionResult, Policy},
    },
};
const STREAM_BYTES: usize = 8 * 1024 * 1024;
pub fn extract(raw: &[u8], policy: &Policy) -> Result<ExtractionResult, String> {
    policy.validate().map_err(|e| e.to_string())?;
    if raw.is_empty() || raw.len() > policy.raw_bytes {
        return Err("PDF input is empty or exceeds its byte limit".into());
    }
    let doc = lopdf::Document::load_mem_with_options(
        raw,
        lopdf::LoadOptions {
            strict: true,
            max_decompressed_size: Some(STREAM_BYTES),
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err("Encrypted PDF content is not supported".into());
    }
    let pages = doc.get_pages();
    if pages.is_empty() || pages.len() > policy.pdf_pages as usize {
        return Err("PDF page population is empty or over its limit".into());
    }
    let mut units = Vec::new();
    let mut incomplete_pages = Vec::new();
    let mut notices = Vec::new();
    let mut text_bytes = 0usize;
    for (&page, &object) in &pages {
        let mut incomplete = graphics_present(&doc, object);
        if incomplete {
            note(
                &mut notices,
                format!(
                    "Page {page} contains graphics, forms or annotations whose content is not fully extracted."
                ),
            );
        }
        match doc.extract_text_with_limit(&[page], STREAM_BYTES) {
            Ok(text) if !text.trim().is_empty() && !text.contains('\0') => {
                text_bytes = text_bytes
                    .checked_add(text.len())
                    .ok_or("PDF text size overflow")?;
                if text_bytes > policy.text_bytes || units.len() >= policy.text_units {
                    return Err("PDF extracted text exceeds its admission limits".into());
                }
                if text.contains('\u{fffd}') {
                    incomplete = true;
                    note(
                        &mut notices,
                        format!("Page {page} contains undecoded replacement characters."),
                    );
                }
                units.push(ExtractedUnit {
                    number: units.len() as u32 + 1,
                    anchor: BinaryAnchor::PdfPage { page, segment: 1 },
                    text,
                });
            }
            Ok(_) => {
                incomplete = true;
                note(
                    &mut notices,
                    format!("Page {page} has no usable selectable text."),
                );
            }
            Err(error) => {
                incomplete = true;
                note(
                    &mut notices,
                    format!("Page {page} text extraction failed: {error}"),
                );
            }
        }
        if incomplete {
            incomplete_pages.push(page);
        }
    }
    let outcome = if units.is_empty() {
        ExtractionOutcome::ExtractionNeeded
    } else if incomplete_pages.is_empty() {
        ExtractionOutcome::Ready
    } else {
        ExtractionOutcome::Partial
    };
    Ok(ExtractionResult {
        raw_sha256: sha256_hex(raw),
        format: BinaryFormat::Pdf,
        outcome,
        notices,
        units,
        coverage: ExtractionCoverage::Pdf {
            pages: pages.len() as u32,
            incomplete_pages,
        },
    })
}
fn note(notes: &mut Vec<String>, text: String) {
    if notes.len() < 127 {
        notes.push(text.chars().take(2048).collect());
    } else if notes.len() == 127 {
        notes.push("Further limitations are recorded in the page coverage.".into());
    }
}
fn resolve<'a>(
    doc: &'a lopdf::Document,
    object: &'a lopdf::Object,
) -> lopdf::Result<&'a lopdf::Object> {
    match object {
        lopdf::Object::Reference(id) => doc.get_object(*id),
        other => Ok(other),
    }
}
fn graphics_present(doc: &lopdf::Document, page: lopdf::ObjectId) -> bool {
    // Inline images and painted paths do not need XObject resources. Inspect
    // bounded content operations rather than searching binary stream substrings.
    let Ok(content) = doc.get_page_content_with_limit(page, STREAM_BYTES) else {
        return true;
    };
    for operation in lopdf::content::Content::decode_iter(&content) {
        let Ok(operation) = operation else {
            return true;
        };
        if matches!(
            operation.operator.as_str(),
            "BI" | "Do"
                | "sh"
                | "S"
                | "s"
                | "f"
                | "F"
                | "f*"
                | "B"
                | "B*"
                | "b"
                | "b*"
                | "gs"
                | "BDC"
                | "BMC"
        ) {
            return true;
        }
        if operation.operator == "Tr"
            && operation.operands.as_slice() != [lopdf::Object::Integer(0)]
        {
            return true;
        }
    }
    if doc.catalog().is_ok_and(|catalog| catalog.has(b"AcroForm")) {
        return true;
    }
    let Ok(page_dict) = doc.get_dictionary(page) else {
        return true;
    };
    if let Ok(annotations) = page_dict.get(b"Annots") {
        match resolve(doc, annotations).and_then(lopdf::Object::as_array) {
            Ok(entries) if entries.is_empty() => {}
            _ => return true,
        }
    }
    let Ok((own, inherited)) = doc.get_page_resources(page) else {
        return true;
    };
    let mut resources = Vec::new();
    if let Some(own) = own {
        resources.push(own);
    }
    for id in inherited {
        match doc.get_dictionary(id) {
            Ok(dict) => resources.push(dict),
            Err(_) => return true,
        }
    }
    for dict in resources {
        if let Ok(objects) = dict.get(b"XObject") {
            let Ok(objects) = resolve(doc, objects).and_then(lopdf::Object::as_dict) else {
                return true;
            };
            // Text extraction does not establish the content of any XObject.
            if !objects.is_empty() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use qboot_core::knowledge::extracted::{BinaryAnchor, ExtractionCoverage, ExtractionOutcome};
    #[test]
    fn real_pdf_text_has_original_page_anchors_and_unicode() {
        let result = extract(
            include_bytes!("../tests/fixtures/two-page-unicode.pdf"),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(result.outcome, ExtractionOutcome::Ready);
        assert_eq!(
            result.coverage,
            ExtractionCoverage::Pdf {
                pages: 2,
                incomplete_pages: vec![]
            }
        );
        assert_eq!(result.units.len(), 2);
        assert!(result.units[0].text.contains("Café users have five steps."));
        assert!(result.units[1].text.contains("Review code: Ω-42."));
        assert_eq!(
            result.units[1].anchor,
            BinaryAnchor::PdfPage {
                page: 2,
                segment: 1
            }
        );
    }
    #[test]
    fn inline_images_without_xobjects_cannot_claim_complete_extraction() {
        let result = extract(
            include_bytes!("../tests/fixtures/text-inline-image.pdf"),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(result.outcome, ExtractionOutcome::Partial);
        assert!(result.units[0].text.contains("Selectable requirement."));
        assert!(!result.units[0].text.contains("Raster-only requirement."));
        assert_eq!(
            result.coverage,
            ExtractionCoverage::Pdf {
                pages: 1,
                incomplete_pages: vec![1]
            }
        );
    }
    #[test]
    fn image_only_and_mixed_pdf_pages_never_claim_complete_text() {
        let empty = extract(
            include_bytes!("../tests/fixtures/image-only.pdf"),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(empty.outcome, ExtractionOutcome::ExtractionNeeded);
        assert!(empty.units.is_empty());
        assert_eq!(
            empty.coverage,
            ExtractionCoverage::Pdf {
                pages: 1,
                incomplete_pages: vec![1]
            }
        );
        let mixed = extract(
            include_bytes!("../tests/fixtures/mixed-text-image.pdf"),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(mixed.outcome, ExtractionOutcome::Partial);
        assert_eq!(
            mixed.coverage,
            ExtractionCoverage::Pdf {
                pages: 2,
                incomplete_pages: vec![2]
            }
        );
        assert_eq!(mixed.units.len(), 1);
    }
}
