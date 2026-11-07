//! Binary extraction is bound to a retained raw receipt. Verification hashes
//! bounded data; it never runs a PDF/DOCX parser in the application process.
use super::*;
use crate::knowledge::catalogue::valid_sha256;

pub const MAX_BINARY_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_PDF_PAGES: u32 = 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BinaryFormat {
    Pdf,
    Docx,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BinaryAnchor {
    PdfPage { page: u32, segment: u32 },
    DocxParagraph { part: String, paragraph: u32 },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractedUnit {
    pub number: u32,
    pub anchor: BinaryAnchor,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionOutcome {
    Ready,
    Partial,
    ExtractionNeeded,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocxPartCoverage {
    pub part: String,
    pub paragraphs: u32,
    pub complete: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtractionCoverage {
    Unknown,
    Pdf {
        pages: u32,
        incomplete_pages: Vec<u32>,
    },
    Docx {
        main_part: String,
        parts: Vec<DocxPartCoverage>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawReference {
    pub receipt_id: String,
    pub sha256: String,
    pub bytes: u64,
    pub format: BinaryFormat,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractorIdentity {
    pub name: String,
    pub version: String,
    pub policy_sha256: String,
    pub executable_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractedSource {
    pub schema_version: u32,
    pub source_id: String,
    pub version: String,
    pub origin: InputOrigin,
    pub received_at: String,
    pub raw: RawReference,
    pub extractor: ExtractorIdentity,
    pub outcome: ExtractionOutcome,
    pub notices: Vec<String>,
    pub coverage: ExtractionCoverage,
    pub units: Vec<ExtractedUnit>,
    pub extraction_sha256: String,
}
fn error(message: &str) -> ParseError {
    ParseError::new("knowledge.extraction.integrity", "knowledge", 1, message)
}
impl ExtractedSource {
    fn hashes(&self) -> Result<(String, String), ParseError> {
        let extraction = json_hash(&(
            &self.raw.sha256,
            self.raw.bytes,
            self.raw.format,
            &self.extractor,
            self.outcome,
            &self.notices,
            &self.coverage,
            &self.units,
        ))?;
        let version = json_hash(&(&self.source_id, &self.raw.sha256, &extraction))?;
        Ok((extraction, version))
    }
    /// Admit an extractor result against an already verified raw-only receipt.
    /// This constructs data, not a trusted journal entry or an approved claim.
    pub fn from_result(
        receipt: &store::Receipt,
        raw: &[u8],
        extractor: ExtractorIdentity,
        outcome: ExtractionOutcome,
        notices: Vec<String>,
        units: Vec<ExtractedUnit>,
        coverage: ExtractionCoverage,
    ) -> Result<Self, ParseError> {
        let format = match receipt.body.format {
            scan::SourceFormat::Pdf => BinaryFormat::Pdf,
            scan::SourceFormat::Docx => BinaryFormat::Docx,
            _ => return Err(error("binary extraction needs a PDF or DOCX raw receipt")),
        };
        let mut source = Self {
            schema_version: 1,
            source_id: receipt.body.source_id.clone(),
            version: String::new(),
            origin: receipt.body.origin.clone(),
            received_at: receipt.body.received_at.clone(),
            raw: RawReference {
                receipt_id: receipt.id.clone(),
                sha256: receipt.body.original_sha256.clone(),
                bytes: raw.len() as u64,
                format,
            },
            extractor,
            outcome,
            notices,
            coverage,
            units,
            extraction_sha256: String::new(),
        };
        source.validate_data()?;
        (source.extraction_sha256, source.version) = source.hashes()?;
        source.verify(receipt, raw)?;
        Ok(source)
    }
    pub fn verify(&self, receipt: &store::Receipt, raw: &[u8]) -> Result<(), ParseError> {
        receipt
            .verify()
            .map_err(|_| error("raw receipt integrity failed"))?;
        let format = match receipt.body.format {
            scan::SourceFormat::Pdf => BinaryFormat::Pdf,
            scan::SourceFormat::Docx => BinaryFormat::Docx,
            _ => return Err(error("binary extraction is attached to a nonbinary source")),
        };
        if self.schema_version != 1
            || !matches!(self.origin, InputOrigin::Document { .. })
            || !self.origin.valid()
            || receipt.body.text.is_some()
            || self.source_id != receipt.body.source_id
            || self.source_id != json_hash(&self.origin)?
            || self.origin != receipt.body.origin
            || self.received_at != receipt.body.received_at
            || self.raw.receipt_id != receipt.id
            || self.raw.sha256 != receipt.body.original_sha256
            || self.raw.format != format
            || self.raw.bytes != raw.len() as u64
            || (raw.is_empty() && self.outcome != ExtractionOutcome::ExtractionNeeded)
            || self.raw.bytes > MAX_BINARY_BYTES
            || sha256_hex(raw) != self.raw.sha256
        {
            return Err(error(
                "extraction does not identify the exact retained raw source",
            ));
        }
        self.validate_data()?;
        if self.hashes()? != (self.extraction_sha256.clone(), self.version.clone()) {
            return Err(error("extracted units or provenance hashes changed"));
        }
        Ok(())
    }
    fn validate_coverage(&self) -> Result<(), ParseError> {
        match (&self.coverage, self.raw.format) {
            (ExtractionCoverage::Unknown, _)
                if self.outcome == ExtractionOutcome::ExtractionNeeded =>
            {
                Ok(())
            }
            (
                ExtractionCoverage::Pdf {
                    pages,
                    incomplete_pages,
                },
                BinaryFormat::Pdf,
            ) => {
                if *pages == 0
                    || *pages > MAX_PDF_PAGES
                    || incomplete_pages.len() > *pages as usize
                    || incomplete_pages.iter().any(|p| *p == 0 || p > pages)
                    || incomplete_pages.windows(2).any(|pair| pair[0] >= pair[1])
                {
                    return Err(error("PDF coverage population is invalid"));
                }
                let mut present = BTreeSet::new();
                for unit in &self.units {
                    let BinaryAnchor::PdfPage { page, .. } = unit.anchor else {
                        return Err(error("PDF coverage has a non-PDF unit"));
                    };
                    if page > *pages {
                        return Err(error("PDF anchor exceeds its declared page count"));
                    }
                    present.insert(page);
                }
                if (1..=*pages)
                    .any(|p| !present.contains(&p) && incomplete_pages.binary_search(&p).is_err())
                    || (self.outcome == ExtractionOutcome::Ready && !incomplete_pages.is_empty())
                    || (self.outcome == ExtractionOutcome::Partial && incomplete_pages.is_empty())
                {
                    return Err(error("PDF coverage omits pages or mislabels completeness"));
                }
                Ok(())
            }
            (ExtractionCoverage::Docx { main_part, parts }, BinaryFormat::Docx) => {
                if !xml_part(main_part)
                    || parts.is_empty()
                    || parts.len() > 2048
                    || parts.windows(2).any(|pair| pair[0].part >= pair[1].part)
                    || !parts.iter().any(|part| &part.part == main_part)
                    || parts.iter().any(|part| {
                        !xml_part(&part.part) || part.paragraphs as usize > MAX_TEXT_UNITS
                    })
                    || parts
                        .iter()
                        .map(|part| u64::from(part.paragraphs))
                        .sum::<u64>()
                        > MAX_TEXT_UNITS as u64
                    || parts.iter().map(|part| part.part.len()).sum::<usize>() > 4 * 1024 * 1024
                {
                    return Err(error("DOCX coverage population is invalid"));
                }
                for unit in &self.units {
                    let BinaryAnchor::DocxParagraph { part, paragraph } = &unit.anchor else {
                        return Err(error("DOCX coverage has a non-DOCX unit"));
                    };
                    if !parts
                        .iter()
                        .any(|p| &p.part == part && *paragraph <= p.paragraphs)
                    {
                        return Err(error(
                            "DOCX anchor is outside its declared part/paragraph population",
                        ));
                    }
                }
                let incomplete = parts.iter().any(|part| !part.complete);
                if (self.outcome == ExtractionOutcome::Ready && incomplete)
                    || (self.outcome == ExtractionOutcome::Partial && !incomplete)
                {
                    return Err(error("DOCX coverage mislabels completeness"));
                }
                Ok(())
            }
            _ => Err(error(
                "extraction coverage does not match its outcome/format",
            )),
        }
    }
    fn validate_data(&self) -> Result<(), ParseError> {
        if self.extractor.name.is_empty()
            || self.extractor.name.len() > 128
            || self.extractor.version.is_empty()
            || self.extractor.version.len() > 128
            || self
                .extractor
                .name
                .chars()
                .chain(self.extractor.version.chars())
                .any(char::is_control)
            || !valid_sha256(&self.extractor.policy_sha256)
            || !valid_sha256(&self.extractor.executable_sha256)
            || self.units.len() > MAX_TEXT_UNITS
            || self.notices.len() > 128
            || self
                .notices
                .iter()
                .any(|n| n.is_empty() || n.len() > 2048 || n.contains('\0'))
            || (self.outcome != ExtractionOutcome::Ready && self.notices.is_empty())
            || (self.outcome == ExtractionOutcome::ExtractionNeeded && !self.units.is_empty())
            || (self.outcome != ExtractionOutcome::ExtractionNeeded && self.units.is_empty())
        {
            return Err(error(
                "extraction outcome, identity or population is invalid",
            ));
        }
        let mut total = 0usize;
        let mut anchor_bytes = 0usize;
        let mut anchors = BTreeSet::new();
        for (index, unit) in self.units.iter().enumerate() {
            total = total
                .checked_add(unit.text.len())
                .ok_or_else(|| error("extraction text budget overflow"))?;
            if total > MAX_TEXT_BYTES
                || unit.number as usize != index + 1
                || unit.text.contains('\0')
                || unit.text.trim().is_empty()
            {
                return Err(error(
                    "extraction units are invalid, repeated or over budget",
                ));
            }
            match (&unit.anchor, self.raw.format) {
                (BinaryAnchor::PdfPage { page, segment }, BinaryFormat::Pdf)
                    if *page > 0 && *page <= MAX_PDF_PAGES && *segment > 0 => {}
                (BinaryAnchor::DocxParagraph { part, paragraph }, BinaryFormat::Docx)
                    if *paragraph > 0 && xml_part(part) => {}
                _ => return Err(error("unit anchor does not match its raw format")),
            }
            if let BinaryAnchor::DocxParagraph { part, .. } = &unit.anchor {
                anchor_bytes = anchor_bytes.saturating_add(part.len());
                if anchor_bytes > 4 * 1024 * 1024 {
                    return Err(error("extraction anchor metadata exceeds its budget"));
                }
            }
            if !anchors.insert(json_hash(&unit.anchor)?) {
                return Err(error("extraction repeats an anchor"));
            }
        }
        self.validate_coverage()
    }
    /// Resolve only after Store has verified this envelope against its raw
    /// receipt/object and the Engine has authorised this exact packet unit.
    pub fn resolve(
        &self,
        receipt: &store::Receipt,
        raw: &[u8],
        citation: &Citation,
    ) -> Result<&ExtractedUnit, ParseError> {
        self.verify(receipt, raw)?;
        self.resolve_verified(citation)
    }
    pub(crate) fn resolve_verified(
        &self,
        citation: &Citation,
    ) -> Result<&ExtractedUnit, ParseError> {
        if citation.source_id != self.source_id || citation.version != self.version {
            return Err(error("citation names a different extracted source version"));
        }
        let unit = citation
            .unit
            .checked_sub(1)
            .and_then(|n| self.units.get(n as usize));
        match unit {
            Some(unit)
                if !citation.quote.trim().is_empty()
                    && citation.quote.len() <= MAX_QUOTE_BYTES
                    && unit.text.contains(&citation.quote) =>
            {
                Ok(unit)
            }
            _ => Err(error("quote is absent from the cited extracted unit")),
        }
    }
}
fn xml_part(part: &str) -> bool {
    part.len() <= 2048
        && part.ends_with(".xml")
        && crate::knowledge::catalogue::valid_physical_path(part)
}
