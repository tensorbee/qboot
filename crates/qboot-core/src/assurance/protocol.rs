//! Admit a guard's machine response against one original nonempty scan manifest.
//! This does not assert that a caller ran the program, tested the checker against
//! independent fixtures, classified applicability or approved a plan.
use super::*;
use crate::runner::process::{Ending, RawStepResult};

const RULE: &str = "qboot-guard-scan-v1";
const OUTPUT_BYTES: usize = 256 * 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardVerdict {
    Pass,
    Fail,
}
#[derive(Serialize)]
struct Subject {
    path: String,
    sha256: String,
    mode: u32,
}
#[derive(Serialize)]
pub(super) struct Input {
    protocol: &'static str,
    version: u32,
    pub(super) guard_id: String,
    nonce: String,
    definition_sha256: String,
    source_context_sha256: String,
    admission_source_sha256: String,
    capture_source_sha256: String,
    invocation_source_sha256: String,
    requirement_ids: Vec<String>,
    checker_inputs: BTreeMap<String, String>,
    trigger_inputs: BTreeMap<String, String>,
    subjects: Vec<Subject>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    version: u32,
    guard_id: String,
    nonce: String,
    manifest_sha256: String,
    outcome: GuardVerdict,
    subjects: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    path: String,
    sha256: String,
    checks: u32,
    outcome: Classification,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Classification {
    Pass,
    Fail,
    Unclassified,
}

pub struct ScanManifest<'observation, 'project> {
    pub(super) observation: &'observation ObservedAssurance<'project>,
    pub(super) input: Input,
    bytes: Vec<u8>,
    sha256: String,
    pub(super) overrides: BTreeMap<String, String>,
}
/// Protocol-admitted data only. Keep the actual process/output/environment and
/// independently reviewed checker proof when constructing durable run evidence.
pub struct AdmittedScan {
    pub guard_id: String,
    pub nonce: String,
    pub manifest_sha256: String,
    pub outcome: GuardVerdict,
    pub checked_subjects: usize,
    pub passed_subjects: usize,
    pub failed_subjects: usize,
    pub stdout_sha256: String,
    pub stderr_sha256: String,
    subject_outcomes: BTreeMap<String, GuardVerdict>,
}
impl AdmittedScan {
    /// Exact admitted classifications, keyed by the original production paths.
    /// Totals or the overall verdict cannot substitute for these observations.
    pub fn subject_outcomes(&self) -> &BTreeMap<String, GuardVerdict> {
        &self.subject_outcomes
    }
}

impl<'project> ObservedAssurance<'project> {
    pub fn scan_manifest<'observation>(
        &'observation self,
        id: &str,
    ) -> Result<ScanManifest<'observation, 'project>, CoreError> {
        self.require_current()?;
        let guard = self
            .guards
            .iter()
            .find(|g| g.definition.id == id)
            .ok_or_else(|| refused("choose an exact observed guard registration"))?;
        if guard.subjects.is_empty() {
            return Err(refused(
                "a scan needs a nonempty original subject population",
            ));
        }
        let subjects = guard
            .subjects
            .iter()
            .map(|(path, token)| {
                let (sha256, mode) = token
                    .split_once(':')
                    .ok_or_else(|| refused("a scan input has no exact source fingerprint"))?;
                if !crate::knowledge::catalogue::valid_sha256(sha256) {
                    return Err(refused("a scan input hash is malformed"));
                }
                let mode = u32::from_str_radix(mode, 8).map_err(|e| refused(e.to_string()))?;
                Ok(Subject {
                    path: path.clone(),
                    sha256: sha256.into(),
                    mode,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        let input = Input {
            protocol: RULE,
            version: 1,
            guard_id: id.into(),
            nonce: qboot_model::CallId::new().0,
            definition_sha256: sha256_hex(
                &serde_json::to_vec(&guard.definition).map_err(|e| refused(e.to_string()))?,
            ),
            source_context_sha256: sha256_hex(
                &serde_json::to_vec(&self.versions).map_err(|e| refused(e.to_string()))?,
            ),
            admission_source_sha256: sha256_hex(include_str!("protocol.rs").as_bytes()),
            capture_source_sha256: sha256_hex(include_str!("../runner/process.rs").as_bytes()),
            invocation_source_sha256: sha256_hex(include_str!("invocation.rs").as_bytes()),
            requirement_ids: guard.definition.traces.clone(),
            checker_inputs: guard.checker_inputs.clone(),
            trigger_inputs: guard.trigger_inputs.clone(),
            subjects,
        };
        let bytes = serde_json::to_vec(&input).map_err(|e| refused(e.to_string()))?;
        if bytes.len() > OUTPUT_BYTES {
            return Err(refused(
                "the complete guard manifest exceeds its byte budget",
            ));
        }
        let sha256 = sha256_hex(&bytes);
        self.require_current()?;
        Ok(ScanManifest {
            observation: self,
            input,
            bytes,
            sha256,
            overrides: BTreeMap::new(),
        })
    }
}
impl<'project> ObservedAssurance<'project> {
    pub(super) fn fixture_manifest<'observation>(
        &'observation self,
        id: &str,
        mapping: &BTreeMap<String, String>,
    ) -> Result<ScanManifest<'observation, 'project>, CoreError> {
        let mut manifest = self.scan_manifest(id)?;
        let guard = self
            .guards
            .iter()
            .find(|g| g.definition.id == id)
            .ok_or_else(|| refused("unknown guard"))?;
        if mapping.keys().ne(guard.subjects.keys()) {
            return Err(refused(
                "a fixture case must map every production subject exactly once",
            ));
        }
        for subject in &mut manifest.input.subjects {
            if guard.checker_inputs.contains_key(&subject.path)
                || guard.trigger_inputs.contains_key(&subject.path)
            {
                return Err(refused(
                    "a proof cannot replace the checker or its trigger inputs",
                ));
            }
            let fixture = &mapping[&subject.path];
            let token = guard
                .positive_inputs
                .get(fixture)
                .or_else(|| guard.negative_inputs.get(fixture))
                .ok_or_else(|| refused("unregistered proof fixture"))?;
            subject.sha256 = token
                .split_once(':')
                .ok_or_else(|| refused("fixture fingerprint missing"))?
                .0
                .into();
            // Preserve the actual production path and mode. Fixture filenames,
            // role labels and expected outcomes never enter the checker packet.
        }
        manifest.overrides = mapping.clone();
        manifest.bytes = serde_json::to_vec(&manifest.input).map_err(|e| refused(e.to_string()))?;
        if manifest.bytes.len() > OUTPUT_BYTES {
            return Err(refused("fixture manifest exceeds byte budget"));
        }
        manifest.sha256 = sha256_hex(&manifest.bytes);
        self.require_current()?;
        Ok(manifest)
    }
}
impl ScanManifest<'_, '_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
    pub fn admit(&self, result: &RawStepResult) -> Result<AdmittedScan, CoreError> {
        self.observation.require_current()?;
        if result.ending != Ending::Exited
            || result.truncated
            || !matches!(result.exit_code, Some(0 | 1))
            || result.stdout.len() > OUTPUT_BYTES
        {
            return Err(refused(
                "a missing, cancelled, timed-out, truncated or errored checker is not a completed scan",
            ));
        }
        let response: Response = serde_json::from_slice(&result.stdout)
            .map_err(|e| refused(format!("the complete checker response is invalid: {e}")))?;
        if response.version != 1
            || response.guard_id != self.input.guard_id
            || response.nonce != self.input.nonce
            || response.manifest_sha256 != self.sha256
            || response.subjects.len() != self.input.subjects.len()
        {
            return Err(refused(
                "the checker response does not match this exact scan and its complete population",
            ));
        }
        let expected = self
            .input
            .subjects
            .iter()
            .map(|s| (s.path.as_str(), s.sha256.as_str()))
            .collect::<BTreeMap<_, _>>();
        let mut seen = BTreeSet::new();
        let mut passed = 0usize;
        let mut failed = 0usize;
        let mut subject_outcomes = BTreeMap::new();
        for row in response.subjects {
            if !seen.insert(row.path.clone())
                || expected.get(row.path.as_str()).copied() != Some(row.sha256.as_str())
                || row.checks == 0
            {
                return Err(refused(
                    "a checker omitted, repeated, changed or did not check a required subject",
                ));
            }
            let outcome = match row.outcome {
                Classification::Pass => {
                    passed += 1;
                    GuardVerdict::Pass
                }
                Classification::Fail => {
                    failed += 1;
                    GuardVerdict::Fail
                }
                Classification::Unclassified => {
                    return Err(refused("the checker could not classify a required input"));
                }
            };
            subject_outcomes.insert(row.path, outcome);
        }
        let outcome = if failed == 0 {
            GuardVerdict::Pass
        } else {
            GuardVerdict::Fail
        };
        let expected_exit = if outcome == GuardVerdict::Pass { 0 } else { 1 };
        if outcome != response.outcome || result.exit_code != Some(expected_exit) {
            return Err(refused(
                "the checker verdict or exit status disagrees with its actual subject classifications",
            ));
        }
        self.observation.require_current()?;
        Ok(AdmittedScan {
            guard_id: self.input.guard_id.clone(),
            nonce: self.input.nonce.clone(),
            manifest_sha256: self.sha256.clone(),
            outcome,
            checked_subjects: seen.len(),
            passed_subjects: passed,
            failed_subjects: failed,
            stdout_sha256: sha256_hex(&result.stdout),
            stderr_sha256: sha256_hex(&result.stderr),
            subject_outcomes,
        })
    }
}
