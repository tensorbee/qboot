//! Staged file mechanics only. Callers retain their own authority, context and
//! transition checks and run them before each rename. These data types preserve
//! the existing v1 publication wire encoding; they do not confer write authority.
use super::{LIMIT, refused};
use crate::{code_loop::CodeFile, error::CoreError, fsio::confined, hash::sha256_hex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fingerprint {
    pub(crate) sha256: String,
    pub(crate) mode: u32,
}
impl Fingerprint {
    pub(crate) fn of(file: &confined::Inspected) -> Self {
        Self {
            sha256: sha256_hex(&file.bytes),
            mode: file.mode,
        }
    }
    pub(crate) fn source_token(&self) -> String {
        format!("{}:{:o}", self.sha256, self.mode & 0o111)
    }
    pub(crate) fn metadata_token(&self) -> String {
        format!("{}:{:o}", self.sha256, self.mode)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Write {
    pub(crate) path: String,
    pub(crate) payload: String,
    pub(crate) content: String,
    pub(crate) source: bool,
    pub(crate) before: Option<Fingerprint>,
    pub(crate) after: Fingerprint,
}

/// A caller-owned quota counts every observation, including repeated reads.
/// An uncertain read exhausts it rather than making partial consumption reusable.
pub(crate) struct ReadBudget {
    remaining: usize,
}
impl ReadBudget {
    pub(crate) fn remaining(&self) -> usize {
        self.remaining
    }
    pub(crate) fn new(bytes: usize) -> Self {
        Self { remaining: bytes }
    }
    pub(crate) fn inspect(
        &mut self,
        root: &Path,
        path: &str,
    ) -> Result<Option<confined::Inspected>, CoreError> {
        if self.remaining == 0 {
            return Err(refused("publication read budget is exhausted"));
        }
        match confined::inspect(root, path, self.remaining.min(LIMIT)) {
            Ok(file) => {
                if let Some(file) = &file {
                    self.remaining -= file.bytes.len();
                }
                Ok(file)
            }
            Err(error) => {
                self.remaining = 0;
                Err(error)
            }
        }
    }
}

/// Only layout admission, not membership/approval authority. Owners must still
/// validate their complete operation and recheck it before each publication.
pub(crate) struct Batch<'a> {
    root: &'a Path,
    writes: &'a [Write],
}
fn admit_path(root: &Path, path: &str) -> Result<(), CoreError> {
    crate::project::safe_join(root, path)?;
    confined::validate_relative_path(path)?;
    let folded = path.to_ascii_lowercase();
    if folded == super::INTENT || folded.starts_with(".qboot/execution/staging/") {
        return Err(refused(
            "publication target is not a canonical non-staging path",
        ));
    }
    Ok(())
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
impl<'a> Batch<'a> {
    pub(crate) fn new(root: &'a Path, id: &str, writes: &'a [Write]) -> Result<Self, CoreError> {
        if !valid_id(id) || writes.is_empty() || writes.len() > 256 {
            return Err(refused(
                "publication batch population or staging ID is invalid",
            ));
        }
        let mut paths = BTreeSet::new();
        let mut total = 0usize;
        for (index, item) in writes.iter().enumerate() {
            admit_path(root, &item.path)?;
            total = total.saturating_add(item.content.len());
            if !paths.insert(&item.path)
                || total > 24 * 1024 * 1024
                || item.payload != format!(".qboot/execution/staging/{id}/{index}")
                || item.after.sha256 != sha256_hex(item.content.as_bytes())
                || item.after.mode > 0o777
                || item.before.as_ref().is_some_and(|before| {
                    before.mode > 0o777
                        || !crate::knowledge::catalogue::valid_sha256(&before.sha256)
                })
            {
                return Err(refused(
                    "publication batch layout or content fingerprint is invalid",
                ));
            }
        }
        Ok(Self { root, writes })
    }
}

pub(crate) fn stage(
    root: &Path,
    id: &str,
    files: Vec<CodeFile>,
    sources: &BTreeSet<String>,
    metadata: &BTreeMap<String, String>,
    budget: &mut ReadBudget,
) -> Result<Vec<Write>, CoreError> {
    if files.is_empty() || files.len() > 256 || !valid_id(id) {
        return Err(refused(
            "publication batch population or staging ID is invalid",
        ));
    }
    let mut writes = Vec::new();
    let mut unique = BTreeSet::new();
    let mut total = 0usize;
    // Admit every destination before staging or touching any source file.
    for (index, file) in files.into_iter().enumerate() {
        admit_path(root, &file.path)?;
        total = total.saturating_add(file.content.len());
        if !unique.insert(file.path.clone()) || total > 24 * 1024 * 1024 {
            return Err(refused(
                "publication has duplicate destinations or exceeds its payload budget",
            ));
        }
        let existing = budget
            .inspect(root, &file.path)?
            .map(|f| Fingerprint::of(&f));
        let source = sources.contains(&file.path);
        if !source
            && metadata.get(&file.path)
                != Some(
                    &existing
                        .as_ref()
                        .map(Fingerprint::metadata_token)
                        .unwrap_or_else(|| "absent".into()),
                )
        {
            return Err(refused(format!(
                "{} changed while publication was being prepared",
                file.path
            )));
        }
        writes.push(Write {
            payload: format!(".qboot/execution/staging/{id}/{index}"),
            path: file.path,
            content: file.content,
            source,
            before: existing,
            after: Fingerprint {
                sha256: String::new(),
                mode: 0,
            },
        });
    }
    for item in &mut writes {
        confined::write_new(
            root,
            &item.payload,
            item.content.as_bytes(),
            if item.source { 0o666 } else { 0o600 },
            item.before.as_ref().map(|f| f.mode),
        )?;
        let staged = budget
            .inspect(root, &item.payload)?
            .ok_or_else(|| refused("staged payload is missing"))?;
        item.after = Fingerprint::of(&staged);
        confined::same_filesystem(root, &item.payload, &item.path)?;
    }
    Batch::new(root, id, &writes)?;
    Ok(writes)
}

impl Batch<'_> {
    pub(crate) fn require_compatible(&self, budget: &mut ReadBudget) -> Result<(), CoreError> {
        let root = self.root;
        let writes = self.writes;
        for item in writes {
            let actual = budget
                .inspect(root, &item.path)?
                .map(|f| Fingerprint::of(&f));
            if actual != item.before && actual.as_ref() != Some(&item.after) {
                return Err(refused(format!(
                    "{} changed outside the recorded publication; no further files were written",
                    item.path
                )));
            }
        }
        Ok(())
    }

    /// A stricter authority may require an intact private payload for every before
    /// target. Existing code recovery deliberately reconstructs its frozen payload.
    pub(crate) fn publish(
        &self,
        index: usize,
        reconstruct_missing: bool,
        budget: &mut ReadBudget,
    ) -> Result<(), CoreError> {
        self.publish_with(index, reconstruct_missing, budget, || Ok(()))
    }
    fn publish_with(
        &self,
        index: usize,
        reconstruct_missing: bool,
        budget: &mut ReadBudget,
        before_rename: impl FnOnce() -> Result<(), CoreError>,
    ) -> Result<(), CoreError> {
        let root = self.root;
        let item = self
            .writes
            .get(index)
            .ok_or_else(|| refused("publication index is outside the admitted batch"))?;
        let actual = budget
            .inspect(root, &item.path)?
            .map(|f| Fingerprint::of(&f));
        if actual != item.before && actual.as_ref() != Some(&item.after) {
            return Err(refused(format!(
                "{} changed after the publication authority check",
                item.path
            )));
        }
        if actual.as_ref() != Some(&item.after) {
            match budget.inspect(root, &item.payload)? {
                Some(file) if Fingerprint::of(&file) == item.after => {}
                Some(_) => return Err(refused("a private publication payload changed")),
                None if reconstruct_missing => confined::write_new(
                    root,
                    &item.payload,
                    item.content.as_bytes(),
                    0o600,
                    Some(item.after.mode),
                )?,
                None => return Err(refused("required private publication payload is missing")),
            }
            before_rename()?;
            // This is a fresh guarded observation after payload verification,
            // not an atomic compare-and-swap against an external editor.
            let latest = budget
                .inspect(root, &item.path)?
                .map(|f| Fingerprint::of(&f));
            if latest != item.before && latest.as_ref() != Some(&item.after) {
                return Err(refused(format!(
                    "{} changed while the publication payload was prepared",
                    item.path
                )));
            }
            if latest.as_ref() != Some(&item.after) {
                confined::publish(root, &item.payload, &item.path)?;
            }
        }
        Ok(())
    }

    pub(crate) fn verify_and_cleanup(&self, budget: &mut ReadBudget) -> Result<(), CoreError> {
        let root = self.root;
        let writes = self.writes;
        for item in writes {
            if budget
                .inspect(root, &item.path)?
                .as_ref()
                .map(Fingerprint::of)
                .as_ref()
                != Some(&item.after)
            {
                return Err(refused("publication metadata changed before completion"));
            }
            if let Some(file) = budget.inspect(root, &item.payload)? {
                if Fingerprint::of(&file) != item.after {
                    return Err(refused("a retained publication payload changed"));
                }
                confined::remove(root, &item.payload)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs;

    fn staged(root: &Path) -> Vec<Write> {
        fs::write(root.join("answer.md"), "before\n").unwrap();
        stage(
            root,
            "publish-test",
            vec![CodeFile {
                path: "answer.md".into(),
                content: "published\n".into(),
            }],
            &BTreeSet::from(["answer.md".into()]),
            &BTreeMap::new(),
            &mut ReadBudget::new(4096),
        )
        .unwrap()
    }

    #[test]
    fn a_target_changed_after_the_authority_check_is_not_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let writes = staged(root.path());
        Batch::new(root.path(), "publish-test", &writes)
            .unwrap()
            .require_compatible(&mut ReadBudget::new(4096))
            .unwrap();
        fs::write(root.path().join("answer.md"), "outside edit\n").unwrap();
        let result = Batch::new(root.path(), "publish-test", &writes)
            .unwrap()
            .publish(0, false, &mut ReadBudget::new(4096));
        assert!(
            result.is_err(),
            "a newly observed foreign target must refuse: {result:?}"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("answer.md")).unwrap(),
            "outside edit\n"
        );
        assert!(root.path().join(&writes[0].payload).exists());
    }

    #[test]
    fn strict_publication_requires_the_payload_but_legacy_recovery_can_reconstruct_it() {
        let root = tempfile::tempdir().unwrap();
        let writes = staged(root.path());
        fs::remove_file(root.path().join(&writes[0].payload)).unwrap();
        assert!(
            Batch::new(root.path(), "publish-test", &writes)
                .unwrap()
                .publish(0, false, &mut ReadBudget::new(4096))
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(root.path().join("answer.md")).unwrap(),
            "before\n"
        );
        Batch::new(root.path(), "publish-test", &writes)
            .unwrap()
            .publish(0, true, &mut ReadBudget::new(4096))
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.path().join("answer.md")).unwrap(),
            "published\n"
        );
        // The rename consumed the payload; an already-published after target is
        // still valid without recreating it, including under the strict policy.
        Batch::new(root.path(), "publish-test", &writes)
            .unwrap()
            .publish(0, false, &mut ReadBudget::new(4096))
            .unwrap();
        Batch::new(root.path(), "publish-test", &writes)
            .unwrap()
            .verify_and_cleanup(&mut ReadBudget::new(4096))
            .unwrap();
    }

    #[test]
    fn invalid_staging_ids_and_duplicate_paths_refuse_before_staging() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("answer.md"), "before\n").unwrap();
        let output = || CodeFile {
            path: "answer.md".into(),
            content: "after\n".into(),
        };
        let sources = BTreeSet::from(["answer.md".into()]);
        assert!(
            stage(
                root.path(),
                "../escape",
                vec![output()],
                &sources,
                &BTreeMap::new(),
                &mut ReadBudget::new(4096),
            )
            .is_err()
        );
        assert!(
            stage(
                root.path(),
                "publish-test",
                vec![output(), output()],
                &sources,
                &BTreeMap::new(),
                &mut ReadBudget::new(4096),
            )
            .is_err()
        );
        assert!(!root.path().join(".qboot").exists());
        assert_eq!(
            fs::read_to_string(root.path().join("answer.md")).unwrap(),
            "before\n"
        );
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod target_tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn a_new_file_or_mode_change_after_admission_is_preserved() {
        for change in ["created", "removed", "mode"] {
            let root = tempfile::tempdir().unwrap();
            let target = root.path().join("answer.md");
            if change != "created" {
                fs::write(&target, "before\n").unwrap();
            }
            let writes = stage(
                root.path(),
                "publish-test",
                vec![CodeFile {
                    path: "answer.md".into(),
                    content: "published\n".into(),
                }],
                &BTreeSet::from(["answer.md".into()]),
                &BTreeMap::new(),
                &mut ReadBudget::new(4096),
            )
            .unwrap();
            Batch::new(root.path(), "publish-test", &writes)
                .unwrap()
                .require_compatible(&mut ReadBudget::new(4096))
                .unwrap();
            match change {
                "created" => fs::write(&target, "outside creation\n").unwrap(),
                "removed" => fs::remove_file(&target).unwrap(),
                _ => fs::set_permissions(
                    &target,
                    fs::Permissions::from_mode(writes[0].before.as_ref().unwrap().mode ^ 0o100),
                )
                .unwrap(),
            }
            let before = confined::inspect(root.path(), "answer.md", 100).unwrap();
            assert!(
                Batch::new(root.path(), "publish-test", &writes)
                    .unwrap()
                    .publish(0, true, &mut ReadBudget::new(4096))
                    .is_err(),
                "overwrote {change}"
            );
            let after = confined::inspect(root.path(), "answer.md", 100).unwrap();
            assert_eq!(
                before.as_ref().map(Fingerprint::of),
                after.as_ref().map(Fingerprint::of)
            );
            assert!(root.path().join(&writes[0].payload).exists());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod admission_tests {
    use super::*;
    use std::fs;

    fn staged(root: &Path) -> Vec<Write> {
        fs::write(root.join("answer.md"), "before\n").unwrap();
        stage(
            root,
            "publish-test",
            vec![CodeFile {
                path: "answer.md".into(),
                content: "published\n".into(),
            }],
            &BTreeSet::from(["answer.md".into()]),
            &BTreeMap::new(),
            &mut ReadBudget::new(4096),
        )
        .unwrap()
    }

    #[test]
    fn a_foreign_edit_while_preparing_the_payload_is_preserved() {
        let root = tempfile::tempdir().unwrap();
        let writes = staged(root.path());
        let batch = Batch::new(root.path(), "publish-test", &writes).unwrap();
        let result = batch.publish_with(0, true, &mut ReadBudget::new(4096), || {
            fs::write(
                root.path().join("answer.md"),
                "edit during payload verification\n",
            )
            .unwrap();
            Ok(())
        });
        assert!(
            result.is_err(),
            "payload verification must not hide a later external edit: {result:?}"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("answer.md")).unwrap(),
            "edit during payload verification\n"
        );
        assert!(root.path().join(&writes[0].payload).exists());
    }

    #[test]
    fn repeated_observations_share_one_quota_and_zero_refuses_before_io() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("input"), b"abcdef").unwrap();
        let mut budget = ReadBudget::new(12);
        assert_eq!(
            budget.inspect(root.path(), "input").unwrap().unwrap().bytes,
            b"abcdef"
        );
        assert_eq!(
            budget.inspect(root.path(), "input").unwrap().unwrap().bytes,
            b"abcdef"
        );
        let error = budget.inspect(root.path(), "missing").err().unwrap();
        assert!(error.to_string().contains("read budget is exhausted"));
        let mut short = ReadBudget::new(5);
        assert!(short.inspect(root.path(), "input").is_err());
        assert_eq!(short.remaining, 0);
        assert!(
            short
                .inspect(root.path(), "missing")
                .err()
                .unwrap()
                .to_string()
                .contains("read budget is exhausted")
        );
    }

    #[test]
    fn untrusted_serialized_layouts_do_not_produce_an_admitted_batch() {
        for defect in ["content", "payload", "mode", "before_hash", "duplicate"] {
            let root = tempfile::tempdir().unwrap();
            let mut writes = staged(root.path());
            match defect {
                "content" => writes[0].content.push('!'),
                "payload" => writes[0].payload = ".qboot/execution/staging/other/0".into(),
                "mode" => writes[0].after.mode = 0o1000,
                "before_hash" => writes[0].before.as_mut().unwrap().sha256 = "x".repeat(64),
                _ => {
                    let mut duplicate: Write =
                        serde_json::from_slice(&serde_json::to_vec(&writes[0]).unwrap()).unwrap();
                    duplicate.payload = ".qboot/execution/staging/publish-test/1".into();
                    writes.push(duplicate);
                }
            }
            assert!(
                Batch::new(root.path(), "publish-test", &writes).is_err(),
                "admitted {defect}"
            );
            assert_eq!(
                fs::read_to_string(root.path().join("answer.md")).unwrap(),
                "before\n"
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod reserved_path_tests {
    use super::*;
    #[test]
    fn targets_cannot_alias_private_staging_or_the_pending_slot() {
        for path in [
            ".qboot/execution/publication.json",
            ".qboot/execution/staging/op/0",
            ".QBOOT/EXECUTION/STAGING/op/0",
            "docs/./question.md",
        ] {
            let root = tempfile::tempdir().unwrap();
            let result = stage(
                root.path(),
                "op",
                vec![CodeFile {
                    path: path.into(),
                    content: "wrong target".into(),
                }],
                &BTreeSet::from([path.into()]),
                &BTreeMap::new(),
                &mut ReadBudget::new(4096),
            );
            assert!(
                result.is_err(),
                "admitted reserved or aliased target {path}"
            );
            assert!(!root.path().join(".qboot").exists());
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod legacy_path_tests {
    use super::*;
    #[test]
    fn legacy_code_filename_with_hash_is_not_treated_as_a_document_fragment() {
        let root = tempfile::tempdir().unwrap();
        let path = "src/part#1.rs";
        let writes = stage(
            root.path(),
            "publish-test",
            vec![CodeFile {
                path: path.into(),
                content: "pub fn value() -> u8 { 1 }\n".into(),
            }],
            &BTreeSet::from([path.into()]),
            &BTreeMap::new(),
            &mut ReadBudget::new(4096),
        )
        .unwrap();
        let batch = Batch::new(root.path(), "publish-test", &writes).unwrap();
        batch.publish(0, false, &mut ReadBudget::new(4096)).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join(path)).unwrap(),
            "pub fn value() -> u8 { 1 }\n"
        );
        batch
            .verify_and_cleanup(&mut ReadBudget::new(4096))
            .unwrap();
    }
}
