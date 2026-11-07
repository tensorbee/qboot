//! Admission and length-prefixed protocol for a bounded local extraction worker.
//! An installed-limit acknowledgement must precede document bytes.
mod process;
mod vm;
use super::{
    catalogue::valid_sha256,
    extracted::{
        BinaryFormat, ExtractedSource, ExtractedUnit, ExtractionCoverage, ExtractionOutcome,
        ExtractorIdentity,
    },
    store::Receipt,
};
use crate::{error::CoreError, hash::sha256_hex};
pub use process::PinnedWorker;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
pub use vm::parse_ps_vsz;
pub const PROTOCOL: u32 = 1;
pub const BUILD: &str = "qboot-extractor-v1/lopdf-0.47.0/zip-9.3.0/quick-xml-0.42.0";
pub const CONTROL_BYTES: usize = 4096;
pub const RESULT_BYTES: usize = 8 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub raw_bytes: usize,
    pub text_bytes: usize,
    pub text_units: usize,
    pub pdf_pages: u32,
    pub zip_entries: usize,
    pub xml_part_bytes: usize,
    pub xml_total_bytes: usize,
    pub xml_depth: usize,
    pub xml_events: usize,
    pub vm_headroom: u64,
    pub cpu_soft: u64,
    pub cpu_hard: u64,
    pub wall_ms: u64,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            raw_bytes: 32 * 1024 * 1024,
            text_bytes: super::MAX_TEXT_BYTES,
            text_units: super::MAX_TEXT_UNITS,
            pdf_pages: 1024,
            zip_entries: 2048,
            xml_part_bytes: 4 * 1024 * 1024,
            xml_total_bytes: 16 * 1024 * 1024,
            xml_depth: 128,
            xml_events: 1_000_000,
            vm_headroom: 256 * 1024 * 1024,
            cpu_soft: 5,
            cpu_hard: 6,
            wall_ms: 10_000,
        }
    }
}
impl Policy {
    pub fn validate(&self) -> io::Result<()> {
        let max = Self::default();
        if [
            self.raw_bytes,
            self.text_bytes,
            self.text_units,
            self.zip_entries,
            self.xml_part_bytes,
            self.xml_total_bytes,
            self.xml_depth,
            self.xml_events,
        ]
        .contains(&0)
            || self.raw_bytes > max.raw_bytes
            || self.text_bytes > max.text_bytes
            || self.text_units > max.text_units
            || self.pdf_pages == 0
            || self.pdf_pages > max.pdf_pages
            || self.zip_entries > max.zip_entries
            || self.xml_part_bytes > max.xml_part_bytes
            || self.xml_total_bytes > max.xml_total_bytes
            || self.xml_depth > max.xml_depth
            || self.xml_events > max.xml_events
            || self.vm_headroom == 0
            || self.vm_headroom > max.vm_headroom
            || self.cpu_soft == 0
            || self.cpu_soft >= self.cpu_hard
            || self.cpu_hard > max.cpu_hard
            || self.wall_ms == 0
            || self.wall_ms > max.wall_ms
        {
            return Err(invalid("extraction policy exceeds a mandatory bound"));
        }
        Ok(())
    }
    pub fn sha256(&self) -> io::Result<String> {
        self.validate()?;
        serde_json::to_vec(&(PROTOCOL, BUILD, self))
            .map(|bytes| sha256_hex(&bytes))
            .map_err(invalid)
    }
    pub fn identity(
        &self,
        format: BinaryFormat,
        executable_sha256: String,
    ) -> io::Result<ExtractorIdentity> {
        if !valid_sha256(&executable_sha256) {
            return Err(invalid("invalid worker executable digest"));
        }
        Ok(ExtractorIdentity {
            name: match format {
                BinaryFormat::Pdf => "qboot-local-pdf",
                BinaryFormat::Docx => "qboot-local-docx",
            }
            .into(),
            version: BUILD.into(),
            policy_sha256: self.sha256()?,
            executable_sha256,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractionResult {
    pub raw_sha256: String,
    pub format: BinaryFormat,
    pub outcome: ExtractionOutcome,
    pub notices: Vec<String>,
    pub units: Vec<ExtractedUnit>,
    pub coverage: ExtractionCoverage,
}
impl ExtractionResult {
    pub fn require_policy(&self, policy: &Policy) -> Result<(), CoreError> {
        policy
            .validate()
            .map_err(|e| CoreError::Refused(e.to_string()))?;
        let text_bytes = self
            .units
            .iter()
            .try_fold(0usize, |sum, unit| sum.checked_add(unit.text.len()));
        let population_over = match &self.coverage {
            ExtractionCoverage::Pdf { pages, .. } => *pages > policy.pdf_pages,
            ExtractionCoverage::Docx { parts, .. } => {
                parts.len() > policy.zip_entries
                    || parts
                        .iter()
                        .try_fold(0usize, |sum, part| {
                            sum.checked_add(part.paragraphs as usize)
                        })
                        .is_none_or(|count| count > policy.text_units)
            }
            ExtractionCoverage::Unknown => false,
        };
        if self.units.len() > policy.text_units
            || text_bytes.is_none_or(|count| count > policy.text_bytes)
            || population_over
        {
            return Err(CoreError::Refused(
                "worker result exceeds its acknowledged policy".into(),
            ));
        }
        Ok(())
    }
    pub fn bind(
        self,
        receipt: &Receipt,
        raw: &[u8],
        identity: ExtractorIdentity,
    ) -> Result<ExtractedSource, CoreError> {
        let format = match receipt.body.format {
            super::scan::SourceFormat::Pdf => BinaryFormat::Pdf,
            super::scan::SourceFormat::Docx => BinaryFormat::Docx,
            _ => {
                return Err(CoreError::Refused(
                    "worker result requires a binary receipt".into(),
                ));
            }
        };
        if self.format != format
            || self.raw_sha256 != receipt.body.original_sha256
            || self.raw_sha256 != sha256_hex(raw)
        {
            return Err(CoreError::Refused(
                "worker result does not identify its input bytes/format".into(),
            ));
        }
        Ok(ExtractedSource::from_result(
            receipt,
            raw,
            identity,
            self.outcome,
            self.notices,
            self.units,
            self.coverage,
        )?)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Frame {
    Hello {
        protocol: u32,
        pid: u32,
        build: String,
    },
    Configure {
        protocol: u32,
        nonce: String,
        address_space: u64,
        policy: Policy,
    },
    Ready {
        protocol: u32,
        nonce: String,
        pid: u32,
        as_soft: u64,
        as_hard: u64,
        cpu_soft: u64,
        cpu_hard: u64,
        core_soft: u64,
        core_hard: u64,
        policy_sha256: String,
    },
    Document {
        protocol: u32,
        nonce: String,
        format: BinaryFormat,
        raw_sha256: String,
        bytes: u32,
    },
    Result {
        protocol: u32,
        nonce: String,
        result: ExtractionResult,
    },
}
fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
struct BoundedVec {
    bytes: Vec<u8>,
    limit: usize,
}
impl Write for BoundedVec {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(invalid(
                "extraction protocol output exceeds its frame budget",
            ));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub fn encode_frame(frame: &Frame, limit: usize) -> io::Result<Vec<u8>> {
    let mut output = BoundedVec {
        bytes: Vec::new(),
        limit: limit.min(RESULT_BYTES),
    };
    serde_json::to_writer(&mut output, frame).map_err(invalid)?;
    Ok(output.bytes)
}
pub fn write_frame(mut writer: impl Write, frame: &Frame, limit: usize) -> io::Result<()> {
    let bytes = encode_frame(frame, limit)?;
    let length = u32::try_from(bytes.len()).map_err(invalid)?;
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&bytes)?;
    writer.flush()
}
pub fn read_frame(mut reader: impl Read, limit: usize) -> io::Result<Frame> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix)?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > limit.min(RESULT_BYTES) {
        return Err(invalid(
            "extraction protocol input exceeds its frame budget",
        ));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(invalid)
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn control_frames_are_bounded_before_publication_or_input_allocation() {
        let frame = Frame::Hello {
            protocol: PROTOCOL,
            pid: 42,
            build: BUILD.into(),
        };
        let mut wire = Vec::new();
        write_frame(&mut wire, &frame, CONTROL_BYTES).unwrap();
        assert!(matches!(
            read_frame(wire.as_slice(), CONTROL_BYTES).unwrap(),
            Frame::Hello { pid: 42, .. }
        ));
        assert!(encode_frame(&frame, 1).is_err());
        assert!(
            read_frame(
                (CONTROL_BYTES as u32 + 1).to_be_bytes().as_slice(),
                CONTROL_BYTES
            )
            .is_err()
        );
        assert!(read_frame(0u32.to_be_bytes().as_slice(), CONTROL_BYTES).is_err());
    }
    #[test]
    fn returned_content_must_obey_the_acknowledged_reduced_policy() {
        let result = ExtractionResult {
            raw_sha256: "a".repeat(64),
            format: BinaryFormat::Pdf,
            outcome: ExtractionOutcome::Ready,
            notices: vec![],
            units: vec![ExtractedUnit {
                number: 1,
                text: "Café".into(),
                anchor: super::super::extracted::BinaryAnchor::PdfPage {
                    page: 1,
                    segment: 1,
                },
            }],
            coverage: ExtractionCoverage::Pdf {
                pages: 2,
                incomplete_pages: vec![],
            },
        };
        assert!(result.require_policy(&Policy::default()).is_ok());
        let tiny_text = Policy {
            text_bytes: 4,
            ..Policy::default()
        };
        assert!(
            result.require_policy(&tiny_text).is_err(),
            "UTF-8 byte limit was ignored"
        );
        let tiny_pages = Policy {
            pdf_pages: 1,
            ..Policy::default()
        };
        assert!(
            result.require_policy(&tiny_pages).is_err(),
            "page population limit was ignored"
        );
    }
    #[test]
    fn limits_and_policy_identity_cannot_silently_expand() {
        let policy = Policy::default();
        assert!(policy.validate().is_ok());
        let mut raised = policy.clone();
        raised.vm_headroom += 1;
        assert!(raised.validate().is_err());
        let mut disabled = policy.clone();
        disabled.cpu_hard = 0;
        assert!(disabled.sha256().is_err());
        let mut smaller = policy.clone();
        smaller.cpu_soft = 1;
        smaller.cpu_hard = 2;
        assert_ne!(policy.sha256().unwrap(), smaller.sha256().unwrap());
    }
}
