//! The exact inputs of the backlog readiness postlude, frozen before saving.
//! Recovery evaluates the same gate over these originals and the frozen outputs;
//! it never treats the partially published workspace as a fresh gate baseline.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    code_loop::CodeFile,
    error::CoreError,
    execution::publication::{batch::ReadBudget, metadata_token},
    formats::stores,
    hash::{ASSUMPTIONS, REQUIREMENTS, sha256_hex},
    project::{CONFIG, Project, QUESTIONS},
};

fn refused(message: &str) -> CoreError {
    CoreError::Refused(message.into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Readiness {
    files: BTreeMap<String, Option<String>>,
}

fn paths(project: &Project, threshold: u32) -> BTreeSet<String> {
    let mut paths: BTreeSet<String> = [CONFIG, REQUIREMENTS, ASSUMPTIONS, QUESTIONS, super::STORE]
        .into_iter()
        .map(str::to_string)
        .collect();
    for story in project
        .backlog
        .stories
        .iter()
        .filter(|s| s.priority <= threshold || s.walking_skeleton)
    {
        paths.insert(super::story_path(&story.id));
        paths.extend(story.screens.iter().map(|screen| {
            format!(
                "{}/{}-{screen}.json",
                super::wireframe_dir(&story.id),
                story.id.to_lowercase()
            )
        }));
    }
    paths
}

impl Readiness {
    pub(crate) fn capture(
        project: &Project,
        budget: &mut ReadBudget,
    ) -> Result<(Self, BTreeMap<String, String>), CoreError> {
        let mut files = BTreeMap::new();
        let mut metadata = BTreeMap::new();
        for path in paths(project, project.config_u32("planning", "ready_priority", 2)) {
            let file = budget.inspect(&project.root, &path)?;
            let token = file
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into());
            let text = file
                .map(|f| {
                    String::from_utf8(f.bytes).map_err(|_| refused("readiness input is not UTF-8"))
                })
                .transpose()?;
            metadata.insert(path.clone(), token);
            files.insert(path, text);
        }
        let snapshot = Self { files };
        snapshot.validate(&metadata)?;
        Ok((snapshot, metadata))
    }

    fn text(&self, path: &str) -> Result<&str, CoreError> {
        self.files
            .get(path)
            .and_then(Option::as_deref)
            .ok_or_else(|| refused("required backlog readiness input is missing"))
    }

    fn project(&self) -> Result<(Project, u32), CoreError> {
        let config: toml::Table = self
            .text(CONFIG)?
            .parse()
            .map_err(|_| refused("backlog readiness configuration is invalid"))?;
        let threshold = config
            .get("planning")
            .and_then(|t| t.get("ready_priority"))
            .and_then(toml::Value::as_integer)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .unwrap_or(2);
        let project = Project {
            requirements: stores::parse(REQUIREMENTS, self.text(REQUIREMENTS)?)?,
            assumptions: stores::parse(ASSUMPTIONS, self.text(ASSUMPTIONS)?)?,
            questions: stores::parse(QUESTIONS, self.text(QUESTIONS)?)?,
            backlog: stores::parse(super::STORE, self.text(super::STORE)?)?,
            ..Project::default()
        };
        Ok((project, threshold))
    }

    pub(crate) fn validate(&self, metadata: &BTreeMap<String, String>) -> Result<(), CoreError> {
        if self.files.len() > 4096
            || self
                .files
                .values()
                .flatten()
                .map(String::len)
                .sum::<usize>()
                > 32 * 1024 * 1024
        {
            return Err(refused("backlog readiness inputs exceed their budget"));
        }
        let (project, threshold) = self.project()?;
        if paths(&project, threshold) != self.files.keys().cloned().collect() {
            return Err(refused(
                "backlog readiness input population differs from its source backlog",
            ));
        }
        for (path, text) in &self.files {
            let valid = match text {
                Some(text) => {
                    metadata.get(path).and_then(|t| t.split(':').next())
                        == Some(sha256_hex(text.as_bytes()).as_str())
                }
                None => metadata.get(path).is_some_and(|t| t == "absent"),
            };
            if !valid {
                return Err(refused(
                    "backlog readiness input differs from its before-review witness",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn passes(&self, outputs: &[CodeFile]) -> Result<bool, CoreError> {
        let (mut project, threshold) = self.project()?;
        if let Some(questions) = outputs.iter().find(|f| f.path == QUESTIONS) {
            project.questions = stores::parse(QUESTIONS, &questions.content)?;
        }
        Ok(
            super::gates::backlog_ready_with(&project, threshold, &mut |path| {
                outputs
                    .iter()
                    .find(|f| f.path == path)
                    .map(|f| f.content.clone())
                    .or_else(|| self.files.get(path).cloned().flatten())
            })
            .passed,
        )
    }
}
