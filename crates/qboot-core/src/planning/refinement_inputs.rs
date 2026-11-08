//! Retained originals for one story's test-list or task-card publication.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    Layer,
    error::CoreError,
    execution::publication::{batch::ReadBudget, metadata_token},
    hash::sha256_hex,
    ids::Ids,
    interview::Changes,
    project::Project,
    state::StateFile,
};

fn refused(message: &str) -> CoreError {
    CoreError::Refused(message.into())
}
fn task_id(path: &str) -> Option<&str> {
    path.strip_prefix("backlog/tasks/")
        .and_then(|p| p.strip_suffix(".md"))
        .filter(|id| super::numbered(id, "TASK-"))
}
fn paths(state: &StateFile, story: &str, kind: &str) -> BTreeSet<String> {
    let mut paths = BTreeSet::from([super::story_path(story)]);
    if kind == "task_cards" {
        paths.extend(
            state
                .project
                .artifact_writes
                .keys()
                .chain(state.get(Layer::Backlog).artifact_hashes.keys())
                .filter(|p| task_id(p).is_some() && !state.project.artifact_removals.contains(*p))
                .cloned(),
        );
    }
    paths
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RefinementInputs {
    story: String,
    kind: String,
    files: BTreeMap<String, String>,
}

impl RefinementInputs {
    pub(crate) fn capture(
        project: &Project,
        scope: &str,
        kind: &str,
        budget: &mut ReadBudget,
    ) -> Result<(Self, BTreeMap<String, String>), CoreError> {
        let story = super::scope_story(scope)
            .ok_or_else(|| refused("Select a real story before refining its tests or cards."))?;
        if !project
            .backlog
            .stories
            .iter()
            .any(|s| s.id == story && s.interview_closed)
        {
            return Err(refused(
                "Close this story's interview before refining its tests or cards.",
            ));
        }
        if kind == "task_cards" && !super::artifacts::task_ids_fit(&project.ids, 1) {
            return Err(refused(
                "Task IDs are exhausted. No canonical three-digit task ID remains.",
            ));
        }
        let population = paths(&project.state, story, kind);
        if population.len() > 256 {
            return Err(refused("The task input population exceeds its save limit."));
        }
        let mut files = BTreeMap::new();
        let mut metadata = BTreeMap::new();
        for path in population {
            if !project.registered_artifact(&path) {
                return Err(refused(
                    "An uploaded file cannot become a story or task-card save target.",
                ));
            }
            let file = budget.inspect(&project.root, &path)?
                .ok_or_else(|| refused("A required story or task card is missing. Restore it before refining this story."))?;
            metadata.insert(path.clone(), metadata_token(&file));
            files.insert(
                path,
                String::from_utf8(file.bytes)
                    .map_err(|_| refused("A story or task card is not valid UTF-8 text."))?,
            );
        }
        let inputs = Self {
            story: story.into(),
            kind: kind.into(),
            files,
        };
        inputs.validate(&metadata, &project.state, scope, kind)?;
        Ok((inputs, metadata))
    }

    fn story_doc(&self) -> Result<super::StoryDoc, CoreError> {
        self.files
            .get(&super::story_path(&self.story))
            .and_then(|s| super::StoryDoc::parse(&self.story, s))
            .ok_or_else(|| refused("The saved original story is missing or malformed."))
    }

    pub(crate) fn validate(
        &self,
        metadata: &BTreeMap<String, String>,
        state: &StateFile,
        scope: &str,
        kind: &str,
    ) -> Result<(), CoreError> {
        if !matches!(kind, "test_list" | "task_cards")
            || self.kind != kind
            || super::scope_story(scope) != Some(self.story.as_str())
            || self.files.len() > 256
            || self.files.values().map(String::len).sum::<usize>() > 16 * 1024 * 1024
            || paths(state, &self.story, kind) != self.files.keys().cloned().collect()
        {
            return Err(refused(
                "The saved refinement does not contain its exact story and required task inputs.",
            ));
        }
        let story = self.story_doc()?;
        for (path, text) in &self.files {
            if metadata.get(path).and_then(|t| t.split(':').next())
                != Some(sha256_hex(text.as_bytes()).as_str())
            {
                return Err(refused(
                    "A story or task input changed since review. Reload and review it before saving.",
                ));
            }
            if let Some(id) = task_id(path) {
                let card = super::TaskDoc::parse(path, id, text.clone())
                    .ok_or_else(|| refused("A required task card is malformed."))?;
                if kind == "task_cards"
                    && !story.tasks.iter().any(|old| old == id)
                    && card.depends_on.iter().any(|d| story.tasks.contains(d))
                {
                    return Err(refused(
                        "A retained task depends on a card being replaced. Resolve that dependency before replacing this story's cards.",
                    ));
                }
            }
        }
        if kind == "task_cards" {
            let mut seen = BTreeSet::new();
            for id in &story.tasks {
                let path = super::task_path(id);
                let card = self
                    .files
                    .get(&path)
                    .and_then(|text| super::TaskDoc::parse(&path, id, text.clone()))
                    .ok_or_else(|| refused("A card being replaced is missing or unregistered."))?;
                if !seen.insert(id) || card.story != self.story {
                    return Err(refused(
                        "A card being replaced does not belong to this story.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn original(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(String::as_str)
    }

    pub(crate) fn documents(&self, value: &Value, ids: &mut Ids) -> Result<Changes, CoreError> {
        let story = self.story_doc()?;
        if self.kind == "test_list" {
            let list: super::artifacts::TestList =
                serde_json::from_value(value.clone()).map_err(|e| refused(&e.to_string()))?;
            if list.story != self.story {
                return Err(refused("The test list belongs to another story."));
            }
            return Ok(super::artifacts::test_documents(&story.text, &list));
        }
        let cards: super::artifacts::TaskCards =
            serde_json::from_value(value.clone()).map_err(|e| refused(&e.to_string()))?;
        if !super::artifacts::task_ids_fit(ids, cards.tasks.len()) {
            return Err(refused(
                "Task IDs cannot fit this batch within the canonical three-digit range.",
            ));
        }
        if !super::artifacts::replaced_card_dependencies(&story, &cards).is_empty() {
            return Err(refused(
                "A new task depends on a card being replaced. Revise its dependencies before saving.",
            ));
        }
        let keys: BTreeSet<_> = cards.tasks.iter().map(|t| t.key.as_str()).collect();
        if keys.len() != cards.tasks.len()
            || cards.tasks.iter().any(|t| {
                t.story != self.story
                    || t.depends_on.iter().any(|d| {
                        !keys.contains(d.as_str()) && !self.files.contains_key(&super::task_path(d))
                    })
            })
        {
            return Err(refused(
                "The task cards contain duplicate keys, another story or an unknown dependency.",
            ));
        }
        Ok(super::artifacts::task_documents(
            &self.story,
            &story.text,
            &cards,
            ids,
        ))
    }
}
