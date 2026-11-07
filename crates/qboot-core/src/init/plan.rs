//! Preflight the complete bounded operation set before creating project files.
use super::receipt::{self, Append, Body, Receipt};
use crate::{error::CoreError, fsio::confined as io, hash::sha256_hex};
use std::{collections::BTreeMap, path::Path};
const BYTES: usize = 8 * 1024 * 1024;
struct Create {
    bytes: Vec<u8>,
    executable: bool,
}
pub(super) struct Plan<'a> {
    root: &'a Path,
    create: BTreeMap<String, Create>,
    append: Option<(Vec<u8>, Vec<u8>)>,
    kept: Vec<String>,
    bytes: usize,
}
fn fail(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}
impl<'a> Plan<'a> {
    pub fn new(root: &'a Path) -> Result<Self, CoreError> {
        if io::ordinary_exists(root, receipt::APPEND_PENDING)? {
            return Err(fail(
                "An earlier initialization append is unresolved. Inspect .gitignore and .qboot/knowledge/init-append-pending.json before retrying.",
            ));
        }
        if io::ordinary_exists(root, receipt::PATH)? {
            return Err(fail(
                "initialization evidence already exists; inspect the existing project before retrying",
            ));
        }
        Ok(Self {
            root,
            create: BTreeMap::new(),
            append: None,
            kept: Vec::new(),
            bytes: 0,
        })
    }
    pub fn required(&mut self, path: &str, text: &str) -> Result<(), CoreError> {
        if io::ordinary_exists(self.root, path)? {
            return Err(fail(format!(
                "{path} already exists. Initialization stopped to preserve it."
            )));
        }
        self.add(path, text)
    }
    fn add(&mut self, path: &str, text: &str) -> Result<(), CoreError> {
        self.bytes = self
            .bytes
            .checked_add(text.len())
            .ok_or_else(|| fail("initialization byte limit exceeded"))?;
        if self.bytes > BYTES
            || self.create.len() + self.kept.len() >= 511
            || self.create.contains_key(path)
        {
            return Err(fail(
                "initialization plan exceeds its limits or repeats a path",
            ));
        }
        self.create.insert(
            path.into(),
            Create {
                bytes: text.as_bytes().to_vec(),
                executable: path.ends_with(".sh"),
            },
        );
        Ok(())
    }
    pub fn template(&mut self, path: &str, text: &str) -> Result<(), CoreError> {
        if path == "gitignore" {
            return self.ignore(text);
        }
        if io::ordinary_exists(self.root, path)? {
            self.kept.push(path.into());
            Ok(())
        } else {
            self.add(path, text)
        }
    }
    fn ignore(&mut self, text: &str) -> Result<(), CoreError> {
        if !io::ordinary_exists(self.root, ".gitignore")? {
            return self.add(".gitignore", text);
        }
        let before = io::append_baseline(self.root, ".gitignore")?;
        let existing = std::str::from_utf8(&before)
            .map_err(|_| fail(".gitignore is not UTF-8; initialization stopped to preserve it"))?;
        let missing: Vec<_> = text
            .lines()
            .filter(|line| {
                !line.trim().is_empty() && !existing.lines().any(|old| old.trim() == line.trim())
            })
            .collect();
        if missing.is_empty() {
            self.kept.push(".gitignore".into());
            return Ok(());
        }
        let mut suffix = String::new();
        if !existing.is_empty() && !existing.ends_with('\n') {
            suffix.push('\n');
        }
        suffix.push_str(&missing.join("\n"));
        suffix.push('\n');
        if before.len() + suffix.len() > receipt::LIMIT {
            return Err(fail(".gitignore append exceeds its byte limit"));
        }
        self.append = Some((before, suffix.into_bytes()));
        Ok(())
    }
    pub fn publish(self) -> Result<(Vec<String>, Vec<String>), CoreError> {
        let created = self
            .create
            .iter()
            .map(|(path, entry)| (path.clone(), sha256_hex(&entry.bytes)))
            .collect();
        let executable = self
            .create
            .iter()
            .filter(|(_, entry)| entry.executable)
            .map(|(path, _)| path.clone())
            .collect();
        let mut appended = BTreeMap::new();
        if let Some((before, suffix)) = &self.append {
            let mut after = before.clone();
            after.extend(suffix);
            appended.insert(
                ".gitignore".into(),
                Append {
                    before: sha256_hex(before),
                    suffix: sha256_hex(suffix),
                    after: sha256_hex(&after),
                },
            );
        }
        // All receipt paths, population and encoding limits are admitted before
        // the first append or creation. Outputs are the planned bytes, not later
        // observations that could adopt a user edit.
        let receipt = Receipt::new(Body {
            version: 1,
            at: crate::engine::now_rfc3339(),
            created,
            executable,
            appended,
            kept: self.kept.clone(),
        })?;
        let encoded = receipt.encoded()?;
        let mut written = Vec::new();
        if let Some((before, suffix)) = &self.append {
            // Persist the uncertain-operation boundary before touching user
            // bytes. Errors never remove it or silently derive a new baseline.
            let intent = serde_json::json!({"version":1,"receipt":receipt.id,"append":receipt.body.appended[".gitignore"],"suffix":std::str::from_utf8(suffix).map_err(|_|fail("invalid append suffix"))?});
            let bytes = serde_json::to_vec_pretty(&intent).map_err(|e| fail(e.to_string()))?;
            if bytes.len() > receipt::LIMIT {
                return Err(fail("initialization append intent exceeds its byte limit"));
            }
            io::write_new(self.root, receipt::APPEND_PENDING, &bytes, 0o600, None)?;
            io::append_checked(self.root, ".gitignore", before, suffix)?;
            written.push(".gitignore".into());
        }
        // The config marker is last among normal files. Each creation refuses
        // a concurrent destination, rather than replacing it after preflight.
        for (path, entry) in self
            .create
            .iter()
            .filter(|(path, _)| path.as_str() != "qboot.toml")
            .chain(self.create.get_key_value("qboot.toml"))
        {
            io::write_new(
                self.root,
                path,
                &entry.bytes,
                if path.starts_with(".qboot/") {
                    0o600
                } else {
                    0o666
                },
                entry.executable.then_some(0o755),
            )?;
            written.push(path.clone());
        }
        for (path, hash) in &receipt.body.created {
            let observed = io::inspect(self.root, path, BYTES)?
                .ok_or_else(|| fail(format!("{path} disappeared during initialization")))?;
            if sha256_hex(&observed.bytes) != *hash
                || (receipt.body.executable.contains(path) && observed.mode != 0o755)
            {
                return Err(fail(format!(
                    "{path} changed during initialization; no ownership receipt was published"
                )));
            }
        }
        io::write_new(self.root, receipt::PATH, &encoded, 0o600, None)?;
        written.push(receipt::PATH.into());
        if self.append.is_some() {
            io::remove(self.root, receipt::APPEND_PENDING)?;
        }
        Ok((written, self.kept))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn invalid_or_overlapping_kept_paths_are_rejected_before_mutations() {
        for scenario in ["duplicate", "count", "path"] {
            let root = tempfile::tempdir().unwrap();
            fs::write(root.path().join("keep.md"), "kept").unwrap();
            let mut plan = Plan::new(root.path()).unwrap();
            plan.required("qboot.toml", "[intake]\nname='guard'\n")
                .unwrap();
            match scenario {
                "duplicate" => {
                    plan.template("keep.md", "ignored").unwrap();
                    plan.template("keep.md", "ignored").unwrap();
                }
                "count" => {
                    for n in 0..512 {
                        plan.kept.push(format!("unowned-{n}.md"));
                    }
                }
                _ => {
                    plan.kept.push("../escape".into());
                }
            }
            assert!(plan.publish().is_err());
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
            assert_eq!(
                fs::read_to_string(root.path().join("keep.md")).unwrap(),
                "kept"
            );
        }
    }
    #[test]
    fn an_invalid_plan_cannot_publish_files_before_receipt_admission() {
        let root = tempfile::tempdir().unwrap();
        let mut plan = Plan::new(root.path()).unwrap();
        plan.required("draft.md", "uncommitted").unwrap();
        assert!(
            plan.publish().is_err(),
            "a successful init needs its config authority"
        );
        assert_eq!(
            fs::read_dir(root.path()).unwrap().count(),
            0,
            "invalid authority is rejected before any publication"
        );
    }
    #[test]
    fn gitignore_newline_cases_preserve_the_user_prefix_and_add_only_missing_lines() {
        for prefix in ["", "user", "user\n", "user\r\n", "target/\n"] {
            let root = tempfile::tempdir().unwrap();
            fs::write(root.path().join(".gitignore"), prefix).unwrap();
            let mut plan = Plan::new(root.path()).unwrap();
            plan.template("gitignore", "target/\n").unwrap();
            plan.required("qboot.toml", "[intake]\nname='lines'\n")
                .unwrap();
            plan.publish().unwrap();
            let expected = if prefix == "target/\n" {
                prefix.to_string()
            } else {
                format!(
                    "{prefix}{}target/\n",
                    if !prefix.is_empty() && !prefix.ends_with('\n') {
                        "\n"
                    } else {
                        ""
                    }
                )
            };
            assert_eq!(
                fs::read_to_string(root.path().join(".gitignore")).unwrap(),
                expected
            );
        }
    }
    #[test]
    fn a_destination_created_after_preflight_is_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let mut plan = Plan::new(root.path()).unwrap();
        plan.required("late.md", "planned").unwrap();
        plan.required("qboot.toml", "[intake]\nname='race'\n")
            .unwrap();
        fs::write(root.path().join("late.md"), "user edit").unwrap();
        assert!(plan.publish().is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("late.md")).unwrap(),
            "user edit"
        );
        assert!(!root.path().join("qboot.toml").exists());
        assert!(!root.path().join(receipt::PATH).exists());
    }
    #[test]
    fn a_gitignore_edit_after_preflight_stops_without_rewriting_the_prefix() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(".gitignore"), "original").unwrap();
        let mut plan = Plan::new(root.path()).unwrap();
        plan.template("gitignore", "target/\n").unwrap();
        plan.required("qboot.toml", "[intake]\nname='race'\n")
            .unwrap();
        fs::write(root.path().join(".gitignore"), "new user rules").unwrap();
        assert!(plan.publish().is_err());
        assert_eq!(
            fs::read_to_string(root.path().join(".gitignore")).unwrap(),
            "new user rules"
        );
        assert!(!root.path().join("qboot.toml").exists());
        assert!(!root.path().join(receipt::PATH).exists());
        assert!(root.path().join(receipt::APPEND_PENDING).exists());
        assert!(
            Plan::new(root.path()).is_err(),
            "an uncertain append cannot be blindly retried"
        );
    }
}
