//! Actual isolated scan invocation. This establishes authorship and exact raw
//! process evidence, not semantic guard review, applicability or promotion.
use super::*;
use crate::runner::isolation::{
    CheckFile, ConfinedCheck, DisposableCopy, IsolatedResult, LoopbackEndpoint,
    PinnedCheckLauncher, PythonRuntime,
};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
const MANIFEST_PATH: &str = ".qboot/guard-runtime/scan.json";

/// A completed protocol scan tied to its original borrowed source observation.
/// Private fields prevent replacing process data after invocation admission.
/// Positive/negative proof and plan approval are still separate requirements.
pub struct ExecutedScan<'observation, 'project> {
    manifest: ScanManifest<'observation, 'project>,
    admitted: AdmittedScan,
    result: IsolatedResult,
}
/// Rejected invocation evidence is retained for the caller's durable run ledger.
/// In particular a traceback or malformed JSON must not erase the real process
/// output merely because it cannot become an admitted scan.
#[derive(Debug)]
pub struct ScanInvocationFailure {
    error: CoreError,
    manifest: Vec<u8>,
    result: Option<Box<IsolatedResult>>,
}
impl std::fmt::Display for ScanInvocationFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}
impl std::error::Error for ScanInvocationFailure {}
impl From<CoreError> for ScanInvocationFailure {
    fn from(error: CoreError) -> Self {
        Self {
            error,
            manifest: vec![],
            result: None,
        }
    }
}
impl ScanInvocationFailure {
    pub fn error(&self) -> &CoreError {
        &self.error
    }
    pub fn manifest_bytes(&self) -> &[u8] {
        &self.manifest
    }
    pub fn invocation(&self) -> Option<&IsolatedResult> {
        self.result.as_deref()
    }
}
impl ExecutedScan<'_, '_> {
    pub fn admitted(&self) -> &AdmittedScan {
        &self.admitted
    }
    pub fn raw(&self) -> &crate::runner::process::RawStepResult {
        &self.result.raw
    }
    pub fn isolation(&self) -> &crate::runner::isolation::IsolationEvidence {
        &self.result.evidence
    }
    pub fn manifest_bytes(&self) -> &[u8] {
        self.manifest.bytes()
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.manifest.observation.require_current()?;
        self.result.evidence.require_runtime_current()
    }
}
impl<'observation, 'project> ScanManifest<'observation, 'project> {
    /// Only standalone installed-Python guards are supported on macOS.
    /// Subprocess creation is denied, including background/daemon children.
    /// Other declared runtimes stop; there is no raw-runner fallback.
    pub fn run_isolated_python(
        self,
        runtime: &PythonRuntime,
        launcher: &PinnedCheckLauncher,
        local_services: &[LoopbackEndpoint],
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<ExecutedScan<'observation, 'project>, ScanInvocationFailure> {
        self.observation.require_current()?;
        let guard = self
            .observation
            .guards
            .iter()
            .find(|g| g.definition.id == self.input.guard_id)
            .ok_or_else(|| refused("guard registration disappeared"))?;
        if !matches!(
            guard.definition.command.first().map(String::as_str),
            Some("python" | "python3")
        ) {
            return Err(refused("this guard runtime has no qualified isolation adapter").into());
        }
        let mut files = BTreeMap::new();
        for (path, expected) in guard
            .checker_inputs
            .iter()
            .chain(&guard.trigger_inputs)
            .chain(&guard.subjects)
        {
            let file = confined::inspect(&self.observation.project.root, path, 32 * MIB)?
                .ok_or_else(|| refused("a scan input is missing"))?;
            if publication::metadata_token(&file) != *expected {
                return Err(refused("a scan input changed before isolation").into());
            }
            if let Some(prior) = files.insert(
                path.clone(),
                CheckFile {
                    bytes: file.bytes,
                    mode: file.mode,
                },
            ) {
                let current = &files[path];
                if prior.bytes != current.bytes || prior.mode != current.mode {
                    return Err(refused("conflicting scan input versions").into());
                }
            }
        }
        for (destination, fixture) in &self.overrides {
            let file = confined::inspect(&self.observation.project.root, fixture, 32 * MIB)?
                .ok_or_else(|| refused("proof fixture disappeared"))?;
            if self.observation.versions.get(fixture) != Some(&publication::metadata_token(&file)) {
                return Err(refused("proof fixture changed before isolation").into());
            }
            let target = files
                .get_mut(destination)
                .ok_or_else(|| refused("proof target disappeared"))?;
            target.bytes = file.bytes;
        }
        if files
            .insert(
                MANIFEST_PATH.into(),
                CheckFile {
                    bytes: self.bytes().to_vec(),
                    mode: 0o400,
                },
            )
            .is_some()
        {
            return Err(refused("a project input conflicts with the engine scan manifest").into());
        }
        let copy = DisposableCopy::from_files(&files)?;
        let check = ConfinedCheck::read_only_guard(&copy, runtime, launcher, local_services)?;
        let args = guard
            .definition
            .command
            .iter()
            .skip(1)
            .map(|a| {
                if a == "@subjects" {
                    MANIFEST_PATH.into()
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>();
        self.observation.require_current()?;
        let result = check.run(&args, timeout, cancel)?;
        let admitted = match copy
            .require_inputs_current()
            .and_then(|_| self.admit(&result.raw))
            .and_then(|admitted| {
                self.observation.require_current()?;
                Ok(admitted)
            }) {
            Ok(admitted) => admitted,
            Err(error) => {
                return Err(ScanInvocationFailure {
                    error,
                    manifest: self.bytes().to_vec(),
                    result: Some(Box::new(result)),
                });
            }
        };
        Ok(ExecutedScan {
            manifest: self,
            admitted,
            result,
        })
    }
}
