//! Operation-local approved story and bounded inputs for a feature LLD proposal.
//! This resolves no task cards, allocates no IDs, and grants no execution authority.
//! Packets additionally bind every upstream source they consume.
use std::collections::BTreeMap;

mod packet;
pub use packet::FeaturePacket;
mod proposal;
pub use proposal::{
    ApplicabilityPopulation, AssuranceClassificationProposal, GuardApplicabilityInputs,
    GuardApplicabilityProposal, GuardFocusInputs, RetainedClassifications,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};
pub use proposal::{
    AssuranceInputs, AssuranceProposal, FeatureProposal, FeatureTaskProposal, RetainedAssurance,
    RetainedDraft, RetainedTasks,
};

use crate::{
    Layer,
    error::CoreError,
    execution::{DesignInputs, StageInputs, publication},
    formats::stores,
    fsio::confined,
    planning::{self, StoryDoc},
    project::{self, Project},
    state::StateFile,
};

const PER_FILE: usize = 1024 * 1024;
fn fail(message: impl Into<String>) -> CoreError {
    CoreError::Refused(format!("feature story source: {}", message.into()))
}

/// Non-serializable, non-Clone, and tied to one loaded Project. Callers retain
/// the same witnesses, rather than resolving again to adopt an outside edit.
pub struct ApprovedStory<'project> {
    project: &'project Project,
    id: String,
    doc: StoryDoc,
    inputs: StageInputs,
    metadata: BTreeMap<String, String>,
}

impl<'project> ApprovedStory<'project> {
    pub fn resolve(project: &'project Project, id: &str) -> Result<Self, CoreError> {
        Self::resolve_with(project, id, || {}, || {})
    }

    fn resolve_with(
        project: &'project Project,
        id: &str,
        after_approval: impl FnOnce(),
        after_read: impl FnOnce(),
    ) -> Result<Self, CoreError> {
        if publication::pending(&project.root) {
            return Err(fail("recover the pending reviewed write first"));
        }
        if !project.problems.is_empty() {
            return Err(fail(
                "resolve project parse errors before proposing a design",
            ));
        }
        if !planning::numbered(id, "STORY-")
            || project
                .backlog
                .stories
                .iter()
                .filter(|s| s.id == id)
                .count()
                != 1
        {
            return Err(fail("choose exactly one canonical backlog member"));
        }
        let design = DesignInputs::capture(project)?;
        let path = planning::story_path(id);
        let record = project.state.get(Layer::Backlog);
        if record.artifacts.iter().filter(|p| *p == &path).count() != 1 {
            return Err(fail("the story is not an exact approved Backlog artifact"));
        }
        let approved_hash = record
            .artifact_hashes
            .get(&path)
            .ok_or_else(|| fail("the approved story has no recorded member hash"))?;
        after_approval();
        let mut source = Sources::new(project);
        let state_text = source.read(project::STATE)?;
        if StateFile::parse(project::STATE, &state_text)? != project.state {
            return Err(fail("loaded state does not match its inspected bytes"));
        }
        let backlog_text = source.read(planning::STORE)?;
        let backlog: planning::Backlog = stores::parse(planning::STORE, &backlog_text)?;
        if backlog != project.backlog {
            return Err(fail("loaded backlog does not match its inspected bytes"));
        }
        let config_text = source.read(project::CONFIG)?;
        let config: toml::Table = config_text
            .parse()
            .map_err(|e: toml::de::Error| fail(e.to_string()))?;
        let intake = config
            .get("intake")
            .and_then(toml::Value::as_table)
            .cloned()
            .unwrap_or_default();
        let name = intake
            .get("name")
            .and_then(toml::Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                project
                    .root
                    .file_name()
                    .map_or_else(|| "project".into(), |n| n.to_string_lossy().into_owned())
            });
        if intake != project.intake || name != project.name {
            return Err(fail(
                "loaded intake/name does not match the inspected configuration",
            ));
        }
        let text = source.read(&path)?;
        if crate::hash::sha256_hex(text.as_bytes()) != *approved_hash {
            return Err(fail("the story bytes differ from their approval"));
        }
        let doc = StoryDoc::parse(id, &text)
            .ok_or_else(|| fail("the approved story is malformed or identifies another story"))?;
        after_read();
        let inputs = StageInputs::capture(project)?;
        if inputs.design != design || inputs.files.get(&path) != source.workspace.get(&path) {
            return Err(fail("the workspace changed while resolving the story"));
        }
        let resolved = Self {
            project,
            id: id.into(),
            doc,
            inputs,
            metadata: source.metadata,
        };
        resolved.require_current()?;
        Ok(resolved)
    }

    pub fn story(&self) -> &StoryDoc {
        &self.doc
    }

    /// Build bounded literal inputs. This is data for a draft, not approval,
    /// source-relevance certification or evidence of implemented behavior.
    pub fn packet(&self, token_budget: u32) -> Result<FeaturePacket<'_, 'project>, CoreError> {
        FeaturePacket::build(self, token_budget)
    }
    /// Data for a proposal review, never permission to execute a feature.
    pub fn inputs(&self) -> &StageInputs {
        &self.inputs
    }
    pub fn metadata_inputs(&self) -> &BTreeMap<String, String> {
        &self.metadata
    }

    pub fn require_current(&self) -> Result<(), CoreError> {
        if publication::pending(&self.project.root) {
            return Err(fail("recover the pending reviewed write first"));
        }
        publication::require_metadata(&self.project.root, &self.metadata)?;
        if !self.inputs.matches_fresh(&self.project.root) {
            return Err(fail(
                "approved design or workspace changed; do not recapture this handle",
            ));
        }
        publication::require_metadata(&self.project.root, &self.metadata)
    }
}

/// Budget for this exact-buffer phase. Legacy G11/workspace capture has its own
/// checks/budgets; this is not a claim of one quota spanning those separate APIs.
struct Sources<'p> {
    project: &'p Project,
    files: usize,
    remaining: usize,
    metadata: BTreeMap<String, String>,
    workspace: BTreeMap<String, String>,
}
impl<'p> Sources<'p> {
    fn new(project: &'p Project) -> Self {
        Self {
            project,
            files: 4,
            remaining: 4 * PER_FILE,
            metadata: BTreeMap::new(),
            workspace: BTreeMap::new(),
        }
    }
    fn read(&mut self, path: &str) -> Result<String, CoreError> {
        if self.files == 0 || self.remaining == 0 {
            return Err(fail("source read budget exhausted"));
        }
        self.files -= 1;
        let result = (|| {
            let expected = self
                .project
                .hashes
                .get(path)
                .ok_or_else(|| fail(format!("{path} has no loaded source hash")))?;
            let file = confined::inspect(&self.project.root, path, self.remaining.min(PER_FILE))?
                .ok_or_else(|| fail(format!("{path} is missing")))?;
            self.remaining = self.remaining.saturating_sub(file.bytes.len());
            let hash = crate::hash::sha256_hex(&file.bytes);
            if &hash != expected {
                return Err(fail(format!("{path} changed after project loading")));
            }
            self.metadata
                .insert(path.into(), publication::metadata_token(&file));
            self.workspace
                .insert(path.into(), format!("{hash}:{:o}", file.mode & 0o111));
            String::from_utf8(file.bytes).map_err(|_| fail(format!("{path} is not UTF-8")))
        })();
        if result.is_err() {
            self.remaining = 0;
            self.files = 0;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::fs;

    #[test]
    fn changes_after_approval_or_exact_reads_are_never_recaptured() {
        for after_read in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            qboot_testkit::sprint0::write_project(dir.path()).unwrap();
            let project = Project::load(dir.path()).unwrap();
            let edit = || {
                let path = dir.path().join(if after_read {
                    project::CONFIG
                } else {
                    "backlog/stories/STORY-001.md"
                });
                let text = fs::read_to_string(&path).unwrap();
                fs::write(path, format!("{text}\n# outside interleaved edit\n")).unwrap();
            };
            let result = if after_read {
                ApprovedStory::resolve_with(&project, "STORY-001", || {}, edit)
            } else {
                ApprovedStory::resolve_with(&project, "STORY-001", edit, || {})
            };
            assert!(result.is_err());
        }
    }

    #[test]
    fn a_failed_lookup_burns_the_shared_buffer_phase_budget() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let project = Project::load(dir.path()).unwrap();
        let mut sources = Sources::new(&project);
        assert!(sources.read("docs/missing-story.md").is_err());
        assert_eq!(sources.remaining, 0);
        assert_eq!(sources.files, 0);
        let err = sources.read(project::CONFIG).unwrap_err();
        assert!(err.to_string().contains("budget exhausted"));
    }

    #[test]
    fn no_budget_refuses_before_a_source_lookup_and_oversized_reads_burn_it() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let mut project = Project::load(dir.path()).unwrap();
        let mut sources = Sources::new(&project);
        sources.remaining = 0;
        assert!(
            sources
                .read("docs/not-loaded.md")
                .unwrap_err()
                .to_string()
                .contains("budget exhausted")
        );
        let path = "docs/oversized-feature.txt";
        let bytes = vec![b'x'; PER_FILE + 1];
        fs::write(dir.path().join(path), &bytes).unwrap();
        project
            .hashes
            .insert(path.into(), crate::hash::sha256_hex(&bytes));
        let mut sources = Sources::new(&project);
        assert!(sources.read(path).is_err());
        assert_eq!(sources.remaining, 0);
    }
}
