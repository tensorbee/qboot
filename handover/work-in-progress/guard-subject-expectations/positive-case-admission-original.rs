//! Source-bound self-test and production-shaped fixture trials. These are
//! observations, never independent semantic review or promotion authority.
use super::*;
use crate::runner::isolation::{
    CheckFile, ConfinedCheck, DisposableCopy, IsolatedResult, LoopbackEndpoint,
    PinnedCheckLauncher, PythonRuntime,
};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// A proposed independent fixture case. Review and acceptance of its expected
/// classification belong to the assurance proposal, not this executable trial.
#[derive(Debug, Serialize)]
pub struct GuardProofCase {
    pub id: String,
    pub expected: GuardVerdict,
    /// Production subject path -> already observed fixture path.
    pub subjects: BTreeMap<String, String>,
}
pub struct GuardProofTrial<'observation, 'project> {
    pub(super) observation: &'observation ObservedAssurance<'project>,
    guard_id: String,
    cases: Vec<GuardProofCase>,
    self_test: Result<IsolatedResult, String>,
    scans: Vec<Result<ExecutedScan<'observation, 'project>, ScanInvocationFailure>>,
    stopped: Option<String>,
}
fn matches_case(guard: &ObservedGuard, case: &GuardProofCase, scan: &ExecutedScan<'_, '_>) -> bool {
    let actual = scan.admitted();
    actual.outcome == case.expected
        && actual.subject_outcomes().len() == case.subjects.len()
        && case.subjects.iter().all(|(subject, fixture)| {
            let expected = if guard.positive_inputs.contains_key(fixture) {
                GuardVerdict::Pass
            } else if guard.negative_inputs.contains_key(fixture) {
                GuardVerdict::Fail
            } else {
                return false;
            };
            actual.subject_outcomes().get(subject) == Some(&expected)
        })
}
impl GuardProofTrial<'_, '_> {
    pub fn guard_id(&self) -> &str {
        &self.guard_id
    }
    pub fn cases(&self) -> &[GuardProofCase] {
        &self.cases
    }
    pub fn self_test(&self) -> Result<&IsolatedResult, &str> {
        self.self_test.as_ref().map_err(String::as_str)
    }
    pub fn scans(&self) -> &[Result<ExecutedScan<'_, '_>, ScanInvocationFailure>] {
        &self.scans
    }
    pub fn stopped_reason(&self) -> Option<&str> {
        self.stopped.as_deref()
    }
    /// Passing these finite examples is necessary evidence only. It does not
    /// establish applicability, fixture correctness or authority to promote.
    pub fn proofs_satisfied(&self) -> Result<bool, CoreError> {
        self.observation.require_current()?;
        let guard = self
            .observation
            .guards
            .iter()
            .find(|g| g.definition.id == self.guard_id)
            .ok_or_else(|| refused("the trial's original guard registration disappeared"))?;
        if let Ok(result) = &self.self_test {
            result.evidence.require_runtime_current()?;
        }
        for scan in self.scans.iter().flatten() {
            scan.require_current()?;
        }
        Ok(self.stopped.is_none()
            && self.self_test.as_ref().is_ok_and(|r| r.raw.passed())
            && self.scans.len() == self.cases.len()
            && self
                .scans
                .iter()
                .zip(&self.cases)
                .all(|(r, c)| r.as_ref().is_ok_and(|r| matches_case(guard, c, r))))
    }
}
/// The trusted application's runtime/launcher/service setup, supplied separately
/// from proposed guard documents. It is not deserializable project authority.
pub struct GuardTrialRuntime<'a> {
    pub python: &'a PythonRuntime,
    pub launcher: &'a PinnedCheckLauncher,
    pub services: &'a [LoopbackEndpoint],
}
impl<'project> ObservedAssurance<'project> {
    pub fn trial_python_guard<'observation>(
        &'observation self,
        id: &str,
        cases: Vec<GuardProofCase>,
        runtime: GuardTrialRuntime<'_>,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<GuardProofTrial<'observation, 'project>, CoreError> {
        self.require_current()?;
        let guard = self
            .guards
            .iter()
            .find(|g| g.definition.id == id)
            .ok_or_else(|| refused("unknown guard trial"))?;
        if cases.len() < 2
            || cases.len() > 16
            || timeout.is_zero()
            || timeout > Duration::from_secs(300)
        {
            return Err(refused(
                "a trial needs bounded positive and negative cases and deadline",
            ));
        }
        if !matches!(
            guard.definition.self_test.first().map(String::as_str),
            Some("python" | "python3")
        ) {
            return Err(refused(
                "self-test runtime has no qualified isolation adapter",
            ));
        }
        let mut ids = BTreeSet::new();
        let mut positive = BTreeSet::new();
        let mut negative = BTreeSet::new();
        for case in &cases {
            if !slug(&case.id)
                || !ids.insert(case.id.clone())
                || case.subjects.keys().ne(guard.subjects.keys())
            {
                return Err(refused(
                    "proof cases need unique IDs and complete original subject mappings",
                ));
            }
            let mut contains_negative = false;
            for fixture in case.subjects.values() {
                if guard.positive_inputs.contains_key(fixture) {
                    if case.expected == GuardVerdict::Pass {
                        positive.insert(fixture.clone());
                    }
                } else if guard.negative_inputs.contains_key(fixture) {
                    negative.insert(fixture.clone());
                    contains_negative = true;
                } else {
                    return Err(refused("proof cases can use only observed fixtures"));
                }
            }
            if (case.expected == GuardVerdict::Fail) != contains_negative {
                return Err(refused(
                    "positive cases use positive fixtures; negative cases need a registered negative input",
                ));
            }
            // Validate overlay safety before running any checker.
            self.fixture_manifest(id, &case.subjects)?;
        }
        if positive.iter().ne(guard.positive_inputs.keys())
            || negative.iter().ne(guard.negative_inputs.keys())
            || !cases.iter().any(|c| c.expected == GuardVerdict::Pass)
            || !cases.iter().any(|c| c.expected == GuardVerdict::Fail)
        {
            return Err(refused(
                "every positive fixture needs a passing case; every negative fixture and both classifications must be exercised",
            ));
        }
        let started = Instant::now();
        let self_test = (|| {
            let mut files = BTreeMap::new();
            for (path, token) in guard
                .checker_inputs
                .iter()
                .chain(&guard.trigger_inputs)
                .chain(&guard.subjects)
                .chain(&guard.positive_inputs)
                .chain(&guard.negative_inputs)
            {
                let file = confined::inspect(&self.project.root, path, 32 * MIB)?
                    .ok_or_else(|| refused("self-test input missing"))?;
                if publication::metadata_token(&file) != *token {
                    return Err(refused("self-test source changed"));
                }
                files.insert(
                    path.clone(),
                    CheckFile {
                        bytes: file.bytes,
                        mode: file.mode,
                    },
                );
            }
            let copy = DisposableCopy::from_files(&files)?;
            let check = ConfinedCheck::read_only_guard(
                &copy,
                runtime.python,
                runtime.launcher,
                runtime.services,
            )?;
            self.require_current()?;
            check.run(&guard.definition.self_test[1..], timeout, cancel)
        })()
        .map_err(|e: CoreError| e.to_string());
        let mut trial = GuardProofTrial {
            observation: self,
            guard_id: id.into(),
            cases,
            self_test,
            scans: vec![],
            stopped: None,
        };
        if !trial.self_test.as_ref().is_ok_and(|r| r.raw.passed()) {
            trial.stopped =
                Some("self-test failed or was not run; fixture scans were not run".into());
            return Ok(trial);
        }
        for case in &trial.cases {
            let Some(remaining) = timeout
                .checked_sub(started.elapsed())
                .filter(|t| !t.is_zero())
            else {
                trial.stopped =
                    Some("guard proof deadline exhausted; remaining cases were not run".into());
                break;
            };
            let manifest = match self.fixture_manifest(id, &case.subjects) {
                Ok(m) => m,
                Err(error) => {
                    trial.stopped = Some(error.to_string());
                    break;
                }
            };
            let result = manifest.run_isolated_python(
                runtime.python,
                runtime.launcher,
                runtime.services,
                remaining,
                cancel,
            );
            let matched = result.as_ref().is_ok_and(|r| matches_case(guard, case, r));
            trial.scans.push(result);
            if !matched {
                trial.stopped = Some(format!(
                    "case {} failed its required subject classifications; remaining cases were not run",
                    case.id
                ));
                break;
            }
        }
        // Even a stale final observation retains the raw completed attempts.
        if let Err(error) = self.require_current() {
            trial.stopped = Some(error.to_string());
        }
        Ok(trial)
    }
}
