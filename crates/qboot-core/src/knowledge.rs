//! Source-bound evidence for project knowledge (spec/17).
//!
//! This is the deterministic text/provenance boundary, not a model author or an
//! approval mechanism. Exact quotes establish reproducible evidence; reviewers
//! must still decide whether that evidence supports a proposed claim. Binary
//! document extraction and Engine/UI intake are separate integration steps.

#[cfg(unix)]
pub mod catalogue;
#[cfg(unix)]
pub mod extracted;
#[cfg(unix)]
pub mod extractor;
#[cfg(unix)]
pub mod generation;
mod information_id;
#[cfg(unix)]
pub mod input;
pub mod preview;
#[cfg(unix)]
pub mod scan;
#[cfg(unix)]
pub(crate) mod selection;
#[cfg(unix)]
pub mod store;
pub mod transcript;
pub use information_id::valid_information_id;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::error::ParseError;
use crate::formats::trace::is_id;
use crate::hash::sha256_hex;

/// Bound work before extraction and context assembly. Larger sources need a
/// separately bounded extractor/chunker, never silent truncation.
pub const MAX_TEXT_BYTES: usize = 1_048_576;
pub const MAX_TEXT_UNITS: usize = 32_768;
pub const MAX_CITATIONS_PER_CLAIM: usize = 32;
pub const MAX_QUOTE_BYTES: usize = 4096;
pub const MAX_CURRENT_SOURCES: usize = 4096;
const MAX_ORIGIN_BYTES: usize = 2048;
const EXTRACTOR: &str = "qboot-utf8-lines-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputOrigin {
    Document { path: String },
    Answer { question_id: String },
    Information { input_id: String },
}

impl InputOrigin {
    fn label(&self) -> &str {
        match self {
            Self::Document { path } => path,
            Self::Answer { question_id } => question_id,
            Self::Information { input_id } => input_id,
        }
    }

    fn valid(&self) -> bool {
        if self.label().len() > MAX_ORIGIN_BYTES {
            return false;
        }
        match self {
            Self::Document { path } => {
                path.starts_with("docs/")
                    && !path.contains('\\')
                    && !path.chars().any(char::is_control)
                    && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
            }
            Self::Answer { question_id } => question_id.starts_with("Q-") && is_id(question_id),
            Self::Information { input_id } => valid_information_id(input_id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextUnit {
    /// One-based original line, including blank lines. No model-generated anchor.
    pub line: u32,
    pub text: String,
    pub anchor: UnitAnchor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum UnitAnchor {
    Lines {
        first: u32,
        last: u32,
    },
    Timestamp {
        start_ms: u64,
        end_ms: u64,
        line: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextSource {
    /// Stable across corrections to the same document, answer or information ID.
    pub source_id: String,
    /// Bound to the origin, original bytes and exact extracted units/tool version.
    pub version: String,
    pub origin: InputOrigin,
    pub received_at: String,
    pub original: String,
    pub original_sha256: String,
    pub extractor: String,
    pub units: Vec<TextUnit>,
    pub extraction_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    pub source_id: String,
    pub version: String,
    pub unit: u32,
    pub quote: String,
}

fn json_hash(value: &impl Serialize) -> Result<String, ParseError> {
    serde_json::to_vec(value)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|e| ParseError::new("knowledge.source.encoding", "knowledge", 1, e.to_string()))
}

impl TextSource {
    pub fn capture(origin: InputOrigin, text: &str, received_at: &str) -> Result<Self, ParseError> {
        let error = |code, message| ParseError::new(code, origin.label(), 1, message);
        if !origin.valid() {
            return Err(error("knowledge.source.origin", "invalid source origin"));
        }
        if text.len() > MAX_TEXT_BYTES {
            return Err(error(
                "knowledge.source.budget",
                "text exceeds the intake byte budget",
            ));
        }
        if text.trim().is_empty() || text.contains('\0') {
            return Err(error(
                "knowledge.source.empty",
                "source needs nonempty extracted text without NUL bytes",
            ));
        }
        if OffsetDateTime::parse(received_at, &Rfc3339).is_err() {
            return Err(error(
                "knowledge.source.time",
                "received_at must be an RFC 3339 timestamp",
            ));
        }
        let units: Vec<_> = text
            .lines()
            .take(MAX_TEXT_UNITS + 1)
            .enumerate()
            .map(|(i, line)| TextUnit {
                // At most MAX_TEXT_BYTES lines, so no conversion can overflow.
                line: u32::try_from(i + 1).unwrap_or(u32::MAX),
                text: line.into(),
                anchor: UnitAnchor::Lines {
                    first: u32::try_from(i + 1).unwrap_or(u32::MAX),
                    last: u32::try_from(i + 1).unwrap_or(u32::MAX),
                },
            })
            .collect();
        if units.len() > MAX_TEXT_UNITS {
            return Err(error(
                "knowledge.source.budget",
                "text exceeds the extraction unit budget",
            ));
        }
        let source_id = json_hash(&origin)?;
        let original_sha256 = sha256_hex(text.as_bytes());
        let extraction_sha256 = json_hash(&(EXTRACTOR, &units))?;
        let version = json_hash(&(&source_id, &original_sha256, &extraction_sha256))?;
        Ok(Self {
            source_id,
            version,
            origin,
            received_at: received_at.into(),
            original: text.into(),
            original_sha256,
            extractor: EXTRACTOR.into(),
            units,
            extraction_sha256,
        })
    }

    /// Recompute extraction and hashes, including for records loaded from disk.
    pub fn verify(&self) -> Result<(), ParseError> {
        let expected = match self.extractor.as_str() {
            EXTRACTOR => Self::capture(self.origin.clone(), &self.original, &self.received_at)?,
            transcript::SRT_EXTRACTOR => Self::capture_transcript(
                self.origin.clone(),
                &self.original,
                &self.received_at,
                transcript::Format::Srt,
            )?,
            transcript::VTT_EXTRACTOR => Self::capture_transcript(
                self.origin.clone(),
                &self.original,
                &self.received_at,
                transcript::Format::Vtt,
            )?,
            _ => {
                return Err(ParseError::new(
                    "knowledge.source.extractor",
                    self.origin.label(),
                    1,
                    "unknown source extractor version",
                ));
            }
        };
        if expected != *self {
            return Err(ParseError::new(
                "knowledge.source.integrity",
                self.origin.label(),
                1,
                "retained source, extraction or provenance hashes do not match",
            ));
        }
        Ok(())
    }

    pub fn capture_transcript(
        origin: InputOrigin,
        text: &str,
        received_at: &str,
        format: transcript::Format,
    ) -> Result<Self, ParseError> {
        // Capture enforces raw-text/line/time/origin budgets before cue parsing.
        let mut source = Self::capture(origin, text, received_at)?;
        transcript::attach_anchors(source.origin.label(), text, format, &mut source.units)?;
        source.extractor = match format {
            transcript::Format::Srt => transcript::SRT_EXTRACTOR,
            transcript::Format::Vtt => transcript::VTT_EXTRACTOR,
        }
        .into();
        source.extraction_sha256 = json_hash(&(&source.extractor, &source.units))?;
        source.version = json_hash(&(
            &source.source_id,
            &source.original_sha256,
            &source.extraction_sha256,
        ))?;
        Ok(source)
    }

    /// Resolve an exact version, including historical evidence. This does not
    /// assert that a historical version is current enough for a new proposal.
    pub fn resolve(&self, citation: &Citation) -> Result<&TextUnit, ParseError> {
        self.verify()?;
        self.resolve_verified(citation)
    }

    fn resolve_verified(&self, citation: &Citation) -> Result<&TextUnit, ParseError> {
        let error = |code, message| {
            ParseError::new(code, self.origin.label(), citation.unit.max(1), message)
        };
        if citation.source_id != self.source_id || citation.version != self.version {
            return Err(error(
                "knowledge.citation.version",
                "citation identifies a different source version",
            ));
        }
        let unit = citation
            .unit
            .checked_sub(1)
            .and_then(|i| self.units.get(i as usize));
        match unit {
            Some(unit)
                if citation.quote.len() <= MAX_QUOTE_BYTES
                    && !citation.quote.trim().is_empty()
                    && unit.text.contains(&citation.quote) =>
            {
                Ok(unit)
            }
            _ => Err(error(
                "knowledge.citation.quote",
                "quote does not exist at the cited extraction unit",
            )),
        }
    }
}

/// Validate the citations of one factual draft claim against the current source
/// inventory. Call once per claim: one cited sentence cannot cover uncited peers.
/// The engine supplies the inventory; model output cannot choose what is current.
pub fn check_draft_citations(citations: &[Citation], current: &[TextSource]) -> Vec<ParseError> {
    if citations.len() > MAX_CITATIONS_PER_CLAIM || current.len() > MAX_CURRENT_SOURCES {
        return vec![ParseError::new(
            "knowledge.citation.budget",
            "knowledge",
            1,
            "citation count or current source inventory exceeds the validation budget",
        )];
    }
    if citations.is_empty() {
        return vec![ParseError::new(
            "knowledge.citation.missing",
            "knowledge",
            1,
            "a factual draft claim needs at least one source citation",
        )];
    }
    let mut problems = Vec::new();
    let mut index: BTreeMap<&str, Vec<&TextSource>> = BTreeMap::new();
    for source in current {
        index.entry(&source.source_id).or_default().push(source);
    }
    let mut verified = BTreeSet::new();
    for citation in citations {
        if citation.source_id.len() != 64
            || citation.version.len() != 64
            || citation.quote.len() > MAX_QUOTE_BYTES
        {
            problems.push(ParseError::new(
                "knowledge.citation.budget",
                "knowledge",
                1,
                "invalid digest length or quote exceeds the validation budget",
            ));
            continue;
        }
        let sources = index
            .get(citation.source_id.as_str())
            .map_or(&[][..], |s| s.as_slice());
        let error = |code, message| ParseError::new(code, "knowledge", 1, message);
        match sources {
            [] => problems.push(error(
                "knowledge.citation.source",
                "cited source is absent from the current inventory",
            )),
            [source] if source.version != citation.version => problems.push(error(
                "knowledge.citation.stale",
                "a new draft cites a superseded source version",
            )),
            [source] => {
                if verified.insert(source.source_id.as_str())
                    && let Err(e) = source.verify()
                {
                    problems.push(e);
                }
                if let Err(e) = source.resolve_verified(citation) {
                    problems.push(e);
                }
            }
            _ => problems.push(error(
                "knowledge.source.ambiguous",
                "multiple current versions exist for the cited source",
            )),
        }
    }
    problems
}
