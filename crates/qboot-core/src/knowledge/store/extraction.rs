//! Binary extractions attach to actual earlier raw receipts in the same journal.
use super::*;
use crate::knowledge::extracted::{ExtractedSource, ExtractorIdentity};
impl Store {
    /// Resolve a current binary receipt back to its exact retained raw input.
    /// Historical receipt IDs cannot silently select today's source version.
    pub fn binary_input(&self, receipt_id: &str) -> Result<(Receipt, Vec<u8>), CoreError> {
        let current = self
            .current()
            .into_iter()
            .find(|r| r.id == receipt_id)
            .ok_or_else(|| error("binary extraction input is no longer current"))?;
        if !matches!(current.body.format, SourceFormat::Pdf | SourceFormat::Docx) {
            return Err(error("source is not a PDF or DOCX document"));
        }
        let raw = self.load_original(&current.body.original_sha256)?;
        let original = if let Some(reference) = &current.body.text {
            let source = self.load_extracted(&current.id, &reference.version)?;
            self.history
                .iter()
                .find(|r| r.id == source.raw.receipt_id)
                .ok_or_else(|| error("original binary receipt is missing"))?
        } else {
            current
        };
        self.check_receipt(original)?;
        Ok((original.clone(), raw))
    }
    pub fn capture_extracted(
        &mut self,
        source: &ExtractedSource,
        expected: &ExtractorIdentity,
    ) -> Result<Receipt, CoreError> {
        if self._writer.is_none() {
            return Err(CoreError::ReadOnly);
        }
        if &source.extractor != expected {
            return Err(error(
                "extractor identity differs from the authorised worker/policy",
            ));
        }
        let original = self
            .history
            .iter()
            .find(|r| r.id == source.raw.receipt_id)
            .ok_or_else(|| error("raw extraction receipt is absent from this journal"))?
            .clone();
        self.check_receipt(&original)?;
        let raw = self.load_original(&original.body.original_sha256)?;
        source.verify(&original, &raw)?;
        let current = self
            .history
            .iter()
            .rev()
            .find(|r| r.body.source_id == source.source_id)
            .ok_or_else(|| error("extraction source is not current"))?;
        if current.id != original.id {
            let reference = current
                .body
                .text
                .as_ref()
                .filter(|t| matches!(t.kind, ExtractionKind::Binary { .. }))
                .ok_or_else(|| error("raw source changed before extraction publication"))?;
            let previous = self.load_extracted(&current.id, &reference.version)?;
            if previous.raw.receipt_id != original.id {
                return Err(error("raw source changed before extraction publication"));
            }
        }
        let data = serde_json::to_vec(source).map_err(io)?;
        self.capture(
            source.origin.clone(),
            &raw,
            original.body.format,
            &source.received_at,
            Some((
                &data,
                &source.version,
                ExtractionKind::Binary {
                    outcome: source.outcome,
                },
            )),
            PrefixValidation::Full,
        )
    }
    pub fn load_extracted(
        &self,
        receipt: &str,
        version: &str,
    ) -> Result<ExtractedSource, CoreError> {
        let receipt = self
            .history
            .iter()
            .find(|r| r.id == receipt)
            .ok_or_else(|| error("expected binary extraction receipt is missing"))?;
        self.check_receipt(receipt)?;
        let reference = receipt
            .body
            .text
            .as_ref()
            .filter(|r| r.version == version && matches!(r.kind, ExtractionKind::Binary { .. }))
            .ok_or_else(|| error("expected binary extraction version is not attached"))?;
        self.extracted_for(
            receipt,
            &self.load_original(&reference.object_sha256)?,
            &self.load_original(&receipt.body.original_sha256)?,
        )
    }
    pub(super) fn extracted_for(
        &self,
        receipt: &Receipt,
        bytes: &[u8],
        raw: &[u8],
    ) -> Result<ExtractedSource, CoreError> {
        let source: ExtractedSource = serde_json::from_slice(bytes).map_err(io)?;
        let reference = receipt
            .body
            .text
            .as_ref()
            .ok_or_else(|| error("receipt has no binary extraction"))?;
        if reference.kind
            != (ExtractionKind::Binary {
                outcome: source.outcome,
            })
            || source.source_id != receipt.body.source_id
            || source.version != reference.version
            || source.origin != receipt.body.origin
            || source.received_at != receipt.body.received_at
            || source.raw.sha256 != receipt.body.original_sha256
        {
            return Err(error(
                "binary extraction envelope does not belong to this receipt",
            ));
        }
        let original = self
            .history
            .iter()
            .find(|r| r.id == source.raw.receipt_id && r.body.sequence < receipt.body.sequence)
            .ok_or_else(|| error("binary extraction references a missing or later raw receipt"))?;
        self.check_receipt(original)?;
        source.verify(original, raw)?;
        Ok(source)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::knowledge::extracted::{BinaryAnchor, ExtractedUnit, ExtractionOutcome};
    fn fixture_source(
        receipt: &Receipt,
        raw: &[u8],
        identity: ExtractorIdentity,
        outcome: ExtractionOutcome,
        notices: Vec<String>,
        units: Vec<ExtractedUnit>,
    ) -> Result<ExtractedSource, ParseError> {
        ExtractedSource::from_result(
            receipt,
            raw,
            identity,
            outcome,
            notices,
            units,
            crate::knowledge::extracted::ExtractionCoverage::Pdf {
                pages: 1,
                incomplete_pages: vec![],
            },
        )
    }
    #[test]
    fn replay_rejects_an_extraction_object_changed_between_verification_and_parsing() {
        for binary in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut store = Store::open_write(root.path()).unwrap();
            let attached = if binary {
                let raw = b"%PDF replay fixture";
                let receipt = store
                    .capture_document(
                        &SourceFile {
                            path: "docs/replay.pdf".into(),
                            format: SourceFormat::Pdf,
                            sha256: sha256_hex(raw),
                            original: raw.to_vec(),
                            managed_edit: false,
                        },
                        "2026-11-06T10:00:00Z",
                    )
                    .unwrap();
                let identity = ExtractorIdentity {
                    name: "synthetic-replay-fixture".into(),
                    version: "fixture-v1".into(),
                    policy_sha256: sha256_hex(b"policy"),
                    executable_sha256: sha256_hex(b"executable"),
                };
                let source = fixture_source(
                    &receipt,
                    raw,
                    identity.clone(),
                    ExtractionOutcome::Ready,
                    vec![],
                    vec![ExtractedUnit {
                        number: 1,
                        anchor: BinaryAnchor::PdfPage {
                            page: 1,
                            segment: 1,
                        },
                        text: "Fixture words.".into(),
                    }],
                )
                .unwrap();
                store.capture_extracted(&source, &identity).unwrap()
            } else {
                let source = TextSource::capture(
                    InputOrigin::Information {
                        input_id: "replay-fixture".into(),
                    },
                    "Fixture words.",
                    "2026-11-06T10:00:00Z",
                )
                .unwrap();
                store.capture_text(&source).unwrap()
            };
            let object = attached.body.text.unwrap().object_sha256;
            drop(store);
            let mut reopened = Store::open_read(root.path()).unwrap();
            reopened.history.clear();
            let mut changed = false;
            let result = reopened.replay_with(|hash| {
                if hash == object && !changed {
                    let path = root.path().join(".qboot/knowledge/objects").join(hash);
                    let mut bytes = std::fs::read(&path).unwrap();
                    bytes.push(b'\n'); // Same parsed JSON, different content-addressed bytes.
                    std::fs::write(path, bytes).unwrap();
                    changed = true;
                }
                Ok(())
            });
            assert!(changed);
            assert!(
                result.is_err(),
                "replay accepted an unverified parsing buffer (binary={binary})"
            );
        }
    }

    #[test]
    fn binary_replay_admission_charges_repeated_raw_verification_before_publication() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open_write(root.path()).unwrap();
        let raw = vec![b'x'; 1024 * 1024];
        let receipt = store
            .capture_document(
                &SourceFile {
                    path: "docs/large.pdf".into(),
                    format: SourceFormat::Pdf,
                    sha256: sha256_hex(&raw),
                    original: raw.clone(),
                    managed_edit: false,
                },
                "2026-11-06T10:00:00Z",
            )
            .unwrap();
        let identity = ExtractorIdentity {
            name: "synthetic-budget-fixture".into(),
            version: "fixture-v1".into(),
            policy_sha256: sha256_hex(b"policy"),
            executable_sha256: sha256_hex(b"executable"),
        };
        let source = fixture_source(
            &receipt,
            &raw,
            identity.clone(),
            ExtractionOutcome::Ready,
            vec![],
            vec![ExtractedUnit {
                number: 1,
                anchor: BinaryAnchor::PdfPage {
                    page: 1,
                    segment: 1,
                },
                text: "Fixture words.".into(),
            }],
        )
        .unwrap();
        store.replay_limit = store.replay_bytes + 64 * 1024;
        assert!(store.capture_extracted(&source, &identity).is_err());
        assert_eq!(store.history.len(), 1);
        assert_eq!(store.receipts.names().unwrap().len(), 1);
        store.replay_limit = MAX_REPLAY_BYTES;
        let attached = store.capture_extracted(&source, &identity).unwrap();
        let projected = store.replay_bytes;
        drop(store);
        let reopened = Store::open_read(root.path()).unwrap();
        assert_eq!(reopened.replay_bytes, projected);
        assert_eq!(
            reopened
                .load_extracted(&attached.id, &source.version)
                .unwrap(),
            source
        );
    }
}
