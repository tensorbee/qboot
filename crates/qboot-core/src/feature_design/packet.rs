//! Complete bounded inputs for the first feature-design pass. No relevance
//! classifier, proposed task files, execution commands or approval are inferred.
use super::*;
use crate::formats::stores::{Assumptions, Questions, Requirements};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MAX_FILES: usize = 128;
const MAX_BYTES: usize = 16 * PER_FILE;
const MAX_TOKENS: u32 = 12_000;

pub struct FeaturePacket<'a, 'project> {
    owner: &'a ApprovedStory<'project>,
    body: Value,
    metadata: BTreeMap<String, String>,
    tokens: u32,
}

impl<'a, 'project> FeaturePacket<'a, 'project> {
    pub(super) fn build(
        owner: &'a ApprovedStory<'project>,
        token_budget: u32,
    ) -> Result<Self, CoreError> {
        Self::build_with(owner, token_budget, || {})
    }

    fn build_with(
        owner: &'a ApprovedStory<'project>,
        token_budget: u32,
        after_read: impl FnOnce(),
    ) -> Result<Self, CoreError> {
        owner.require_current()?;
        let project = owner.project;
        let mut read = Reader {
            owner,
            metadata: owner.metadata.clone(),
            files: MAX_FILES,
            remaining: MAX_BYTES,
            cache: BTreeMap::new(),
            sources: vec![
                json!({"path":planning::story_path(&owner.id), "sha256":crate::hash::sha256_hex(owner.doc.text.as_bytes()), "role":"approved story"}),
            ],
        };
        let r = read.loaded(crate::hash::REQUIREMENTS, "canonical requirement store")?;
        let requirements: Requirements = stores::parse(crate::hash::REQUIREMENTS, &r)?;
        let a = read.loaded(crate::hash::ASSUMPTIONS, "canonical assumption store")?;
        let assumptions: Assumptions = stores::parse(crate::hash::ASSUMPTIONS, &a)?;
        let q = read.loaded(
            project::QUESTIONS,
            "canonical question rows, not raw answer submissions",
        )?;
        let questions: Questions = stores::parse(project::QUESTIONS, &q)?;
        if requirements != project.requirements
            || assumptions != project.assumptions
            || questions != project.questions
        {
            return Err(fail(
                "a parsed canonical store differs from its exact source buffer",
            ));
        }
        let acs: BTreeSet<_> = owner.doc.acceptance.iter().map(|ac| &ac.id).collect();
        if acs.is_empty() || acs.len() != owner.doc.acceptance.len() {
            return Err(fail(
                "feature design needs nonempty, uniquely identified acceptance criteria",
            ));
        }
        let mut documents = Vec::new();
        for layer in [Layer::Vision, Layer::Architecture, Layer::Contracts] {
            let record = project.state.get(layer);
            for path in &record.artifacts {
                if path.contains('#') {
                    continue;
                } // virtual stores are bound above, separately labelled
                let text = read.loaded(path, "approved design document")?;
                let hash = crate::hash::sha256_hex(text.as_bytes());
                if record.artifact_hashes.get(path) != Some(&hash) {
                    return Err(fail(format!("{path} has no matching approved member hash")));
                }
                documents.push(json!({"path":path,"sha256":hash,"text":text}));
            }
        }
        let manifests = ["Cargo.toml", "package.json", "pyproject.toml", "go.mod"];
        let mut repository_manifests = Vec::new();
        for path in manifests {
            if let Some(text) = read.workspace(
                path,
                "observed manifest declarations, not resolved dependency facts",
            )? {
                repository_manifests.push(json!({"path":path,"text":text}));
            }
        }
        let mut guidance = Vec::new();
        for path in ["CONVENTIONS.md", "lessons.md", "scripts/check.sh"] {
            if let Some(text) =
                read.workspace(path, "project guidance, not new product approval")?
            {
                guidance.push(json!({"path":path,"text":text}));
            }
        }
        let mut assurance = Vec::new();
        for path in [".qboot/skills/registry.toml", ".qboot/guards/registry.toml"] {
            let text = read.policy(path)?;
            assurance.push(json!({"path":path,"classification":if text.is_some() {"unclassified"} else {"missing"},"text":text,"evidence":"No applicability or execution result is established by reading this registry."}));
        }
        let mut repository_sources = Vec::new();
        let mut uninspected = Vec::new();
        let inventory: Vec<_> = owner
            .inputs
            .files
            .keys()
            .filter(|p| {
                !p.starts_with("docs/") && !p.starts_with("backlog/") && !p.starts_with("sprints/")
            })
            .cloned()
            .collect();
        if inventory.len() > 512 {
            return Err(fail(
                "repository inventory exceeds the feature packet budget",
            ));
        }
        for path in &inventory {
            if read.cache.contains_key(path) {
                continue;
            }
            let member = path
                .strip_prefix("crates/")
                .and_then(|p| p.split_once('/'))
                .filter(|(name, _)| !name.starts_with('.'))
                .map(|(_, tail)| tail);
            if member == Some("Cargo.toml") {
                if let Some(text) = read.workspace(
                    path,
                    "observed manifest declarations, not resolved dependency facts",
                )? {
                    repository_manifests.push(json!({"path":path,"text":text}));
                }
                continue;
            }
            let code = (path.starts_with("src/")
                || path.starts_with("scripts/")
                || member.is_some_and(|p| p.starts_with("src/")))
                && !path.split('/').any(|p| p.starts_with('.'))
                && path.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(
                        ext,
                        "rs" | "ts"
                            | "tsx"
                            | "js"
                            | "jsx"
                            | "py"
                            | "go"
                            | "java"
                            | "kt"
                            | "sql"
                            | "sh"
                    )
                });
            if code {
                if let Some(text) = read.workspace(
                    path,
                    "observed repository source, not verified implementation",
                )? {
                    repository_sources.push(json!({"path":path,"text":text}));
                }
            } else if !manifests.contains(&path.as_str())
                && !["qboot.toml", "CONVENTIONS.md", "lessons.md"].contains(&path.as_str())
            {
                uninspected.push(path);
            }
        }
        let applicable = |layer: &str, story: &str| layer != "story" || story == owner.id;
        let body = json!({
            "protocol":"qboot-feature-design-inputs-v1", "story_id":owner.id,
            "project_name":project.name, "approved_story":owner.doc.text,
            "acceptance_criteria":owner.doc.acceptance.iter().map(|a| json!({"id":a.id,"text":a.text})).collect::<Vec<_>>(),
            "requirements":requirements.items.iter().filter(|r| r.status == "active" && applicable(&r.layer,&r.story)).collect::<Vec<_>>(),
            "unconfirmed_assumptions":assumptions.items.iter().filter(|a| a.status == "active" && applicable(&a.layer,&a.story)).collect::<Vec<_>>(),
            "canonical_questions":questions.items.iter().filter(|q| applicable(&q.layer,&q.story)).collect::<Vec<_>>(),
            "question_provenance":"Canonical rows only; not original operator submissions or typed-answer receipts.",
            "approved_documents":documents, "approved_versions":owner.inputs.design.approvals,
            "manifest_declarations":repository_manifests, "repository_sources":repository_sources,
            "repository_inventory":inventory, "uninspected_repository_paths":uninspected,
            "guidance":guidance,"assurance_registries":assurance,"sources":read.sources,
            "scope":"Inputs for a proposed LLD. Repository text is observed, not proof of working or verified code. Uninspected paths and unclassified assurance remain unresolved. Existing task references are history, not newly generated microtasks. No design approval or execution authority is granted."
        });
        let text = serde_json::to_string_pretty(&body).map_err(|e| fail(e.to_string()))?;
        let tokens = qboot_model::tokens::estimate(&text).tokens;
        let budget = token_budget.min(MAX_TOKENS);
        if tokens > budget {
            return Err(CoreError::OverBudget {
                tokens,
                budget,
                slots: vec![crate::context::SlotUsage {
                    name: "Complete feature design inputs".into(),
                    priority: 1,
                    tokens,
                    truncated: false,
                }],
            });
        }
        after_read();
        let packet = Self {
            owner,
            body,
            metadata: read.metadata,
            tokens,
        };
        packet.require_current()?;
        Ok(packet)
    }

    pub fn body(&self) -> &Value {
        &self.body
    }
    pub fn tokens(&self) -> u32 {
        self.tokens
    }
    pub fn metadata_inputs(&self) -> &BTreeMap<String, String> {
        &self.metadata
    }
    pub(super) fn owner(&self) -> &ApprovedStory<'project> {
        self.owner
    }
    pub(super) fn citation_source(&self, path: &str) -> Option<(&str, &'static str)> {
        if path == planning::story_path(&self.owner.id) {
            return Some((&self.owner.doc.text, "approved"));
        }
        for (field, basis) in [
            ("approved_documents", "approved"),
            ("repository_sources", "observed"),
            ("manifest_declarations", "observed"),
            ("guidance", "observed"),
        ] {
            if let Some(source) = self.body[field]
                .as_array()?
                .iter()
                .find(|s| s["path"] == path)
            {
                return source["text"].as_str().map(|text| (text, basis));
            }
        }
        None
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        publication::require_metadata(&self.owner.project.root, &self.metadata)?;
        self.owner.require_current()?;
        publication::require_metadata(&self.owner.project.root, &self.metadata)
    }
}

struct Reader<'a, 'p> {
    owner: &'a ApprovedStory<'p>,
    metadata: BTreeMap<String, String>,
    files: usize,
    remaining: usize,
    cache: BTreeMap<String, Option<String>>,
    sources: Vec<Value>,
}
impl Reader<'_, '_> {
    fn read(&mut self, path: &str, role: &str) -> Result<Option<String>, CoreError> {
        if let Some(text) = self.cache.get(path) {
            return Ok(text.clone());
        }
        if self.files == 0 || self.remaining == 0 {
            return Err(fail("feature source budget exhausted"));
        }
        self.files -= 1;
        let result = (|| {
            let file =
                confined::inspect(&self.owner.project.root, path, self.remaining.min(PER_FILE))?;
            let (text, version, hash) = if let Some(file) = file {
                self.remaining = self.remaining.saturating_sub(file.bytes.len());
                let version = publication::metadata_token(&file);
                let hash = crate::hash::sha256_hex(&file.bytes);
                let text = String::from_utf8(file.bytes)
                    .map_err(|_| fail(format!("{path} is not UTF-8")))?;
                (Some(text), version, Some(hash))
            } else {
                (None, "absent".into(), None)
            };
            if self.metadata.get(path).is_some_and(|old| old != &version) {
                return Err(fail(format!(
                    "{path} changed while building feature inputs"
                )));
            }
            self.metadata.insert(path.into(), version);
            self.sources
                .push(json!({"path":path,"sha256":hash,"role":role}));
            self.cache.insert(path.into(), text.clone());
            Ok(text)
        })();
        if result.is_err() {
            self.remaining = 0;
            self.files = 0;
        }
        result
    }
    fn loaded(&mut self, path: &str, role: &str) -> Result<String, CoreError> {
        let expected = self
            .owner
            .project
            .hashes
            .get(path)
            .ok_or_else(|| fail(format!("{path} lacks its mandatory loaded hash")))?;
        let text = self
            .read(path, role)?
            .ok_or_else(|| fail(format!("{path} is missing")))?;
        if crate::hash::sha256_hex(text.as_bytes()) != *expected {
            return Err(fail(format!("{path} differs from its loaded version")));
        }
        Ok(text)
    }
    fn workspace(&mut self, path: &str, role: &str) -> Result<Option<String>, CoreError> {
        let text = self.read(path, role)?;
        match (self.owner.inputs.files.get(path), &text) {
            (None, None) => {}
            (Some(expected), Some(text)) => {
                let mode = self.metadata[path]
                    .rsplit_once(':')
                    .map(|(_, m)| u32::from_str_radix(m, 8))
                    .transpose()
                    .map_err(|_| fail("invalid source mode"))?
                    .unwrap_or(0);
                if expected
                    != &format!(
                        "{}:{:o}",
                        crate::hash::sha256_hex(text.as_bytes()),
                        mode & 0o111
                    )
                {
                    return Err(fail(format!(
                        "{path} differs from its captured workspace version"
                    )));
                }
            }
            _ => {
                return Err(fail(format!(
                    "{path} is outside its captured source population"
                )));
            }
        }
        Ok(text)
    }
    fn policy(&mut self, path: &str) -> Result<Option<String>, CoreError> {
        // The captured design hashes these registry bytes (including absence).
        // Final owner freshness compares that same policy; no new baseline is kept.
        self.read(
            path,
            "unclassified assurance registry, not guard execution evidence",
        )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::fs;

    #[test]
    fn edits_after_reading_are_not_adopted_as_a_new_packet_baseline() {
        for path in ["src/lib.rs", ".qboot/guards/registry.toml", project::CONFIG] {
            let dir = tempfile::tempdir().unwrap();
            qboot_testkit::sprint0::write_project(dir.path()).unwrap();
            let project = Project::load(dir.path()).unwrap();
            let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
            let target = dir.path().join(path);
            let changed = format!(
                "{}\n# outside edit after reading\n",
                fs::read_to_string(&target).unwrap_or_default()
            );
            let result = FeaturePacket::build_with(&story, 12_000, || {
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::write(&target, &changed).unwrap();
            });
            assert!(result.is_err(), "{path}");
            assert_eq!(fs::read_to_string(target).unwrap(), changed);
        }
    }

    #[test]
    fn exhausted_or_failed_source_reads_cannot_start_another_disk_read() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let project = Project::load(dir.path()).unwrap();
        let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        let make_reader = || Reader {
            owner: &story,
            metadata: story.metadata.clone(),
            files: MAX_FILES,
            remaining: MAX_BYTES,
            cache: BTreeMap::new(),
            sources: Vec::new(),
        };
        let mut reader = make_reader();
        for n in 0..MAX_FILES {
            assert!(
                reader
                    .read(&format!("src/absent-{n}.rs"), "test")
                    .unwrap()
                    .is_none()
            );
        }
        assert!(reader.read("src/lib.rs", "test").is_err());
        let mut reader = make_reader();
        fs::write(dir.path().join("src/non-utf8.rs"), [0xff]).unwrap();
        assert!(reader.read("src/non-utf8.rs", "test").is_err());
        assert!(reader.read("src/lib.rs", "test").is_err());
    }
}
