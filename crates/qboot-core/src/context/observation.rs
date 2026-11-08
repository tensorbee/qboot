//! One assembly reads each explicit file once and keeps its exact version.
use super::*;
use std::{cell::RefCell, collections::BTreeMap, ops::Deref};

pub(super) struct Reader<'a> {
    project: &'a Project,
    contents: RefCell<BTreeMap<String, Option<String>>>,
    metadata: RefCell<BTreeMap<String, String>>,
    population_files: RefCell<Option<Vec<String>>>,
    failure: RefCell<Option<CoreError>>,
    remaining: RefCell<usize>,
}
impl<'a> Reader<'a> {
    pub fn new(project: &'a Project) -> Self {
        Self {
            project,
            contents: RefCell::new(BTreeMap::new()),
            metadata: RefCell::new(BTreeMap::new()),
            population_files: RefCell::new(None),
            failure: RefCell::new(None),
            remaining: RefCell::new(64 * 1024 * 1024),
        }
    }
    fn observed(&self, path: &str) -> Result<Option<String>, CoreError> {
        if self.contents.borrow().len() >= 4096 {
            return Err(CoreError::Refused(
                "prompt source population exceeds its budget".into(),
            ));
        }
        let file = crate::fsio::confined::inspect(
            &self.root,
            path,
            (*self.remaining.borrow()).min(32 * 1024 * 1024),
        )?;
        let (text, token) = match file {
            None => (None, "absent".into()),
            Some(file) => {
                *self.remaining.borrow_mut() -= file.bytes.len();
                if self
                    .hashes
                    .get(path)
                    .is_some_and(|hash| hash != &crate::hash::sha256_hex(&file.bytes))
                {
                    return Err(CoreError::Refused(format!(
                        "prompt source {path} changed since project loading"
                    )));
                }
                let token = crate::execution::publication::metadata_token(&file);
                let text = String::from_utf8(file.bytes).map_err(|_| {
                    CoreError::Refused(format!("prompt source {path} is not UTF-8"))
                })?;
                (Some(text), token)
            }
        };
        self.metadata.borrow_mut().insert(path.into(), token);
        self.contents.borrow_mut().insert(path.into(), text.clone());
        Ok(text)
    }
    pub fn read(&self, path: &str) -> Option<String> {
        if let Some(text) = self.contents.borrow().get(path) {
            return text.clone();
        }
        match self.observed(path) {
            Ok(text) => text,
            Err(error) => {
                self.failure.borrow_mut().get_or_insert(error);
                None
            }
        }
    }
    pub fn population(&self, pattern: Option<&str>) -> Result<(), CoreError> {
        if self.metadata.borrow().len() >= 4096 {
            return Err(CoreError::Refused(
                "prompt source population exceeds its budget".into(),
            ));
        }
        let expected = population(&self.files, pattern);
        if self.population_files.borrow().is_none() {
            *self.population_files.borrow_mut() =
                Some(crate::fsio::confined::artifact_files(&self.root)?);
        }
        let current = self.population_files.borrow();
        if population(current.as_deref().unwrap_or_default(), pattern) != expected {
            return Err(CoreError::Refused(
                "prompt file population changed since project loading".into(),
            ));
        }
        self.metadata.borrow_mut().insert(
            pattern.map_or_else(|| "@files".into(), |p| format!("@glob:{p}")),
            expected,
        );
        Ok(())
    }
    pub fn finish(self) -> Result<BTreeMap<String, String>, CoreError> {
        if let Some(error) = self.failure.into_inner() {
            return Err(error);
        }
        Ok(self.metadata.into_inner())
    }
    pub fn existing_files(&self) -> Result<Vec<String>, CoreError> {
        let files = crate::fsio::confined::inventory::files(&self.root)?;
        self.metadata.borrow_mut().insert(
            crate::fsio::confined::inventory::KEY.into(),
            crate::fsio::confined::inventory::token(&files)?,
        );
        let mut lines: Vec<_> = self
            .files
            .iter()
            .filter(|p| !p.starts_with(".qboot/"))
            .cloned()
            .collect();
        lines.extend(files.into_iter().map(|(path, mode)| {
            format!(
                "{path} [{}]",
                if mode & 0o222 == 0 {
                    "read-only"
                } else {
                    "writable"
                }
            )
        }));
        lines.sort();
        Ok(lines)
    }
    pub fn template(&self, prompt: &Prompt) {
        if let Some((path, token)) = &prompt.source_version {
            self.metadata
                .borrow_mut()
                .insert(path.clone(), token.clone());
        }
    }
}
impl Deref for Reader<'_> {
    type Target = Project;
    fn deref(&self) -> &Self::Target {
        self.project
    }
}
pub(crate) fn population(files: &[String], pattern: Option<&str>) -> String {
    let selected: Vec<_> = files
        .iter()
        .filter(|path| {
            pattern.is_none_or(|pattern| {
                let (head, tail) = pattern.rsplit_once('*').unwrap_or((pattern, ""));
                path.starts_with(head) && path.ends_with(tail)
            })
        })
        .collect();
    crate::hash::sha256_hex(&serde_json::to_vec(&selected).unwrap_or_default())
}
