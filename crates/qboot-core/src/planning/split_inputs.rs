//! Exact prior story documents and metadata needed to replay a reviewed split.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    error::CoreError,
    execution::publication::{batch::ReadBudget, metadata_token},
    formats::stores,
    hash::sha256_hex,
    ids::Ids,
    interview::Changes,
    project::Project,
};

fn refused(message: &str) -> CoreError {
    CoreError::Refused(message.into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SplitInputs {
    files: BTreeMap<String, Option<String>>,
}

impl SplitInputs {
    pub(crate) fn capture(
        project: &Project,
        budget: &mut ReadBudget,
    ) -> Result<(Self, BTreeMap<String, String>), CoreError> {
        let paths: BTreeSet<_> = std::iter::once(super::STORE.to_string())
            .chain(
                project
                    .backlog
                    .stories
                    .iter()
                    .map(|s| super::story_path(&s.id)),
            )
            .collect();
        if paths.len() > 256 {
            return Err(refused(
                "The backlog has too many story files for one split. Refine its scope first.",
            ));
        }
        let mut files = BTreeMap::new();
        let mut metadata = BTreeMap::new();
        for path in paths {
            let file = budget.inspect(&project.root, &path)?;
            if file.is_some() && !project.registered_artifact(&path) {
                return Err(refused(
                    "An uploaded file occupies a backlog path. Preserve it and resolve its location before splitting the backlog.",
                ));
            }
            if file.is_none() && path != super::STORE {
                return Err(refused(
                    "A backlog story file is missing. Restore it before splitting the backlog.",
                ));
            }
            metadata.insert(
                path.clone(),
                file.as_ref()
                    .map(metadata_token)
                    .unwrap_or_else(|| "absent".into()),
            );
            files.insert(
                path,
                file.map(|f| {
                    String::from_utf8(f.bytes)
                        .map_err(|_| refused("A backlog story file is not valid UTF-8 text."))
                })
                .transpose()?,
            );
        }
        let before = Self { files };
        before.validate(&metadata)?;
        Ok((before, metadata))
    }

    fn backlog(&self) -> Result<super::Backlog, CoreError> {
        match self.files.get(super::STORE) {
            Some(Some(text)) => stores::parse(super::STORE, text).map_err(Into::into),
            Some(None) => Ok(super::Backlog::default()),
            None => Err(refused(
                "The saved split has no original backlog observation.",
            )),
        }
    }

    pub(crate) fn validate(&self, metadata: &BTreeMap<String, String>) -> Result<(), CoreError> {
        if self.files.len() > 256
            || self
                .files
                .values()
                .flatten()
                .map(String::len)
                .sum::<usize>()
                > 16 * 1024 * 1024
        {
            return Err(refused("The saved split exceeds its story input limit."));
        }
        let backlog = self.backlog()?;
        let expected: BTreeSet<_> = std::iter::once(super::STORE.to_string())
            .chain(backlog.stories.iter().map(|s| super::story_path(&s.id)))
            .collect();
        if expected != self.files.keys().cloned().collect() {
            return Err(refused(
                "The saved split does not include every original story file.",
            ));
        }
        for (path, text) in &self.files {
            if path != super::STORE {
                let id = path
                    .strip_prefix("backlog/stories/")
                    .and_then(|p| p.strip_suffix(".md"))
                    .ok_or_else(|| refused("The saved split contains an unexpected story path."))?;
                if text
                    .as_deref()
                    .and_then(|t| super::StoryDoc::parse(id, t))
                    .is_none()
                {
                    return Err(refused(
                        "A story file is malformed. Restore it before splitting the backlog.",
                    ));
                }
            }
            let valid = match text {
                Some(text) => {
                    metadata.get(path).and_then(|t| t.split(':').next())
                        == Some(sha256_hex(text.as_bytes()).as_str())
                }
                None => path == super::STORE && metadata.get(path).is_some_and(|t| t == "absent"),
            };
            if !valid {
                return Err(refused(
                    "The backlog changed since review. Reload and review it before saving.",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn original(&self, path: &str) -> Option<&str> {
        self.files.get(path).and_then(Option::as_deref)
    }

    pub(crate) fn documents(
        &self,
        set: &super::artifacts::StorySet,
        ids: &mut Ids,
    ) -> Result<Changes, CoreError> {
        let epics: BTreeSet<_> = set.epics.iter().map(|e| e.key.as_str()).collect();
        let stories: BTreeSet<_> = set.stories.iter().map(|s| s.key.as_str()).collect();
        if epics.len() != set.epics.len()
            || stories.len() != set.stories.len()
            || !epics.is_disjoint(&stories)
            || set.stories.iter().any(|s| {
                !epics.contains(s.epic.as_str())
                    || s.depends_on.iter().any(|d| !stories.contains(d.as_str()))
            })
        {
            return Err(refused(
                "The saved split has duplicate identities or unknown story links.",
            ));
        }
        let before = self.backlog()?;
        let (epics, stories) = super::artifacts::new_story_id_counts(&before, set);
        ids.check_capacity("E", epics)?;
        ids.check_capacity("STORY", stories)?;
        let (mut changes, backlog) = super::artifacts::story_documents(&before, set, ids, |id| {
            self.files
                .get(&super::story_path(id))
                .and_then(Option::as_deref)
                .and_then(|text| super::StoryDoc::parse(id, text))
        });
        super::artifacts::save_backlog(&mut changes, &backlog);
        Ok(changes)
    }
}
