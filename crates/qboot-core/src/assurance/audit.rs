//! Immutable observational trial archives. Reading one never reconstructs a live
//! proof capability, establishes guard review or authorizes feature execution.
use super::*;
use crate::runner::{isolation::IsolatedResult, process::RawStepResult};
use serde_json::Value;
const LIMIT: usize = 128 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawAudit {
    pub ending: crate::runner::process::Ending,
    pub exit_code: Option<i32>,
    pub stdout_hex: String,
    pub stderr_hex: String,
    pub truncated: bool,
    pub elapsed_micros: u64,
}
impl RawAudit {
    fn capture(raw: &RawStepResult) -> Result<Self, CoreError> {
        Ok(Self {
            ending: raw.ending,
            exit_code: raw.exit_code,
            stdout_hex: hex::encode(&raw.stdout),
            stderr_hex: hex::encode(&raw.stderr),
            truncated: raw.truncated,
            elapsed_micros: u64::try_from(raw.elapsed.as_micros())
                .map_err(|_| refused("guard duration exceeds archive range"))?,
        })
    }
    /// Exact bytes for an audit viewer, not a classified result or run authority.
    pub fn stdout(&self) -> Result<Vec<u8>, CoreError> {
        decode(&self.stdout_hex)
    }
    pub fn stderr(&self) -> Result<Vec<u8>, CoreError> {
        decode(&self.stderr_hex)
    }
    fn validate(&self) -> Result<(), CoreError> {
        self.stdout()?;
        self.stderr()?;
        Ok(())
    }
}
fn decode(text: &str) -> Result<Vec<u8>, CoreError> {
    if text.len() > 2 * crate::runner::process::OUTPUT_CAP {
        return Err(refused("archived output exceeds process capture limit"));
    }
    let bytes = hex::decode(text).map_err(|_| refused("invalid archived process bytes"))?;
    if hex::encode(&bytes) != text {
        return Err(refused("noncanonical archived process bytes"));
    }
    Ok(bytes)
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvocationAudit {
    pub raw: RawAudit,
    /// Data only. This is deliberately not deserialized into runtime/service
    /// grants or an IsolatedResult. A replay verifier must validate each field.
    pub boundary: Value,
}
impl InvocationAudit {
    fn capture(result: &IsolatedResult) -> Result<Self, CoreError> {
        Ok(Self {
            raw: RawAudit::capture(&result.raw)?,
            boundary: serde_json::to_value(&result.evidence).map_err(|e| refused(e.to_string()))?,
        })
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseAudit {
    pub id: String,
    pub expected: GuardVerdict,
    pub subjects: BTreeMap<String, String>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SelfTestAudit {
    Attempted { invocation: Box<InvocationAudit> },
    Unavailable { reason: String },
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScanAudit {
    ProtocolAdmitted {
        manifest_hex: String,
        invocation: Box<InvocationAudit>,
        outcome: GuardVerdict,
    },
    Rejected {
        manifest_hex: String,
        invocation: Option<Box<InvocationAudit>>,
        reason: String,
    },
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardTrialAudit {
    pub version: u32,
    pub id: String,
    pub saved_at: String,
    pub guard_id: String,
    pub observed_inputs: BTreeMap<String, String>,
    pub cases: Vec<CaseAudit>,
    pub self_test: SelfTestAudit,
    pub scans: Vec<ScanAudit>,
    pub not_run_cases: Vec<String>,
    pub stopped_reason: Option<String>,
    /// An observation made while saving, never a cached approval/status flag.
    pub source_error_at_save: Option<String>,
    pub archive_source_sha256: String,
}
/// A locator/hash for one immutable archive, not a reviewed proof or approval.
pub struct SavedGuardAudit {
    id: String,
    path: String,
    sha256: String,
}
impl SavedGuardAudit {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}
/// Unverified history data. This type deliberately has no proofs_satisfied,
/// execution, promotion or approval conversion method.
pub struct GuardAuditView {
    record: GuardTrialAudit,
    path: String,
    sha256: String,
}
impl GuardAuditView {
    pub fn record(&self) -> &GuardTrialAudit {
        &self.record
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
    /// File witnesses only. Review, process authorship, runtime and fixture
    /// semantics remain unverified by this observational archive reader.
    pub fn require_sources_current(&self, project: &Project) -> Result<(), CoreError> {
        publication::require_metadata(&project.root, &self.record.observed_inputs)
    }
}
fn path(id: &str) -> Result<String, CoreError> {
    if id.len() != 26
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b.is_ascii_uppercase() && !b"ILOU".contains(&b)))
    {
        return Err(refused("choose an exact guard audit identity"));
    }
    Ok(format!(".qboot/guards/trial-audits/{id}.json"))
}
impl GuardProofTrial<'_, '_> {
    /// Archive both successful and failed observations without promoting them.
    /// Borrowing keeps the original in-memory evidence available after I/O or
    /// capacity failure, so a retry need not repeat the checks.
    pub fn persist_audit(&self) -> Result<SavedGuardAudit, CoreError> {
        let id = qboot_model::CallId::new().0;
        let path = path(&id)?;
        let self_test = match self.self_test() {
            Ok(result) => SelfTestAudit::Attempted {
                invocation: Box::new(InvocationAudit::capture(result)?),
            },
            Err(reason) => SelfTestAudit::Unavailable {
                reason: reason.into(),
            },
        };
        let mut scans = vec![];
        for scan in self.scans() {
            scans.push(match scan {
                Ok(scan) => ScanAudit::ProtocolAdmitted {
                    manifest_hex: hex::encode(scan.manifest_bytes()),
                    invocation: Box::new(InvocationAudit {
                        raw: RawAudit::capture(scan.raw())?,
                        boundary: serde_json::to_value(scan.isolation())
                            .map_err(|e| refused(e.to_string()))?,
                    }),
                    outcome: scan.admitted().outcome,
                },
                Err(failure) => ScanAudit::Rejected {
                    manifest_hex: hex::encode(failure.manifest_bytes()),
                    invocation: failure
                        .invocation()
                        .map(InvocationAudit::capture)
                        .transpose()?
                        .map(Box::new),
                    reason: failure.to_string(),
                },
            });
        }
        let record = GuardTrialAudit {
            version: 1,
            id: id.clone(),
            saved_at: time::OffsetDateTime::now_utc()
                .format(&time::format_description::well_known::Rfc3339)
                .map_err(|e| refused(e.to_string()))?,
            guard_id: self.guard_id().into(),
            observed_inputs: self.observation.versions.clone(),
            cases: self
                .cases()
                .iter()
                .map(|c| CaseAudit {
                    id: c.id.clone(),
                    expected: c.expected,
                    subjects: c.subjects.clone(),
                })
                .collect(),
            self_test,
            not_run_cases: self
                .cases()
                .iter()
                .skip(scans.len())
                .map(|c| c.id.clone())
                .collect(),
            scans,
            stopped_reason: self.stopped_reason().map(str::to_owned),
            source_error_at_save: self
                .observation
                .require_current()
                .err()
                .map(|e| e.to_string()),
            archive_source_sha256: sha256_hex(include_str!("audit.rs").as_bytes()),
        };
        let bytes = serde_json::to_vec_pretty(&record).map_err(|e| refused(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(refused(
                "complete guard archive exceeds 128 MiB; in-memory evidence retained",
            ));
        }
        validate(&record)?;
        let sha256 = sha256_hex(&bytes);
        confined::write_new(
            &self.observation.project.root,
            &path,
            &bytes,
            0o600,
            Some(0o600),
        )?;
        let actual = confined::inspect(&self.observation.project.root, &path, LIMIT)?
            .ok_or_else(|| refused("saved audit disappeared"))?;
        if actual.mode != 0o600 || actual.bytes != bytes {
            return Err(refused("saved audit bytes or private permissions changed"));
        }
        Ok(SavedGuardAudit { id, path, sha256 })
    }
}
/// Read only unverified history. A caller cannot make this a live guard proof by
/// supplying a new hash, a fabricated outcome or a canonical-looking filename.
pub fn read_guard_audit(
    project: &Project,
    id: &str,
    expected_sha256: &str,
) -> Result<GuardAuditView, CoreError> {
    if !crate::knowledge::catalogue::valid_sha256(expected_sha256) {
        return Err(refused("choose an exact guard archive version"));
    }
    let path = path(id)?;
    let file = confined::inspect(&project.root, &path, LIMIT)?
        .ok_or_else(|| refused("guard archive is missing"))?;
    if file.mode & 0o177 != 0
        || file.mode & 0o400 == 0
        || sha256_hex(&file.bytes) != expected_sha256
    {
        return Err(refused("guard archive bytes or private permissions differ"));
    }
    let record: GuardTrialAudit = serde_json::from_slice(&file.bytes)
        .map_err(|e| refused(format!("invalid guard archive: {e}")))?;
    if record.id != id
        || serde_json::to_vec_pretty(&record).map_err(|e| refused(e.to_string()))? != file.bytes
    {
        return Err(refused(
            "guard archive identity or canonical encoding differs",
        ));
    }
    validate(&record)?;
    Ok(GuardAuditView {
        record,
        path,
        sha256: expected_sha256.into(),
    })
}
fn validate(record: &GuardTrialAudit) -> Result<(), CoreError> {
    if record.version != 1
        || !slug(&record.guard_id)
        || record.cases.len() < 2
        || record.cases.len() > 16
        || record.scans.len() > record.cases.len()
        || record.observed_inputs.len() > 8192
        || !crate::knowledge::catalogue::valid_sha256(&record.archive_source_sha256)
    {
        return Err(refused("invalid guard archive shape or population"));
    }
    path(&record.id)?;
    let mut ids = BTreeSet::new();
    for case in &record.cases {
        if !slug(&case.id)
            || !ids.insert(&case.id)
            || case.subjects.is_empty()
            || case.subjects.len() > 512
        {
            return Err(refused("invalid archived fixture case"));
        }
        for (target, source) in &case.subjects {
            confined::validate_relative_path(target)?;
            confined::validate_relative_path(source)?;
        }
    }
    if record.not_run_cases
        != record
            .cases
            .iter()
            .skip(record.scans.len())
            .map(|c| c.id.clone())
            .collect::<Vec<_>>()
    {
        return Err(refused("archived unrun case population differs"));
    }
    if let SelfTestAudit::Attempted { invocation } = &record.self_test {
        invocation.raw.validate()?;
    }
    for scan in &record.scans {
        let (manifest, invocation) = match scan {
            ScanAudit::ProtocolAdmitted {
                manifest_hex,
                invocation,
                ..
            } => (manifest_hex, Some(invocation)),
            ScanAudit::Rejected {
                manifest_hex,
                invocation,
                ..
            } => (manifest_hex, invocation.as_ref()),
        };
        if manifest.len() > 512 * 1024 {
            return Err(refused("archived manifest exceeds protocol limit"));
        }
        decode(manifest)?;
        if let Some(invocation) = invocation {
            invocation.raw.validate()?;
        }
    }
    Ok(())
}
