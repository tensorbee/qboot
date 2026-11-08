//! A separate durable metadata-only intent. It never rebases or takes over the
//! canonical publication slot. Logical versions survive a further project copy.
use super::*;
use crate::fsio::confined::{self, transport};
use std::collections::BTreeMap;

const PENDING: &str = ".qboot/restoration/pending.json";
const LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Version {
    directory: bool,
    mode: u32,
    sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    version: u32,
    root_mode: u32,
    before: BTreeMap<String, Version>,
    pub actions: Vec<Action>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    sha256: String,
    body: Intent,
}

fn versions(snapshot: &Snapshot) -> BTreeMap<String, Version> {
    snapshot
        .entries
        .iter()
        .filter(|(path, _)| !transport::operational(path))
        .map(|(path, v)| {
            (
                path.clone(),
                Version {
                    directory: v.directory,
                    mode: v.mode,
                    sha256: v.sha256.clone(),
                },
            )
        })
        .collect()
}

impl Intent {
    pub fn new(snapshot: &Snapshot, actions: Vec<Action>) -> Self {
        Self {
            version: 1,
            root_mode: snapshot.root_mode,
            before: versions(snapshot),
            actions,
        }
    }
    pub fn id(&self) -> Result<String, CoreError> {
        Ok(sha256_hex(
            &serde_json::to_vec(self).map_err(|e| refused(e.to_string()))?,
        ))
    }
    fn encoded(&self) -> Result<Vec<u8>, CoreError> {
        let bytes = serde_json::to_vec(&Envelope {
            sha256: self.id()?,
            body: self.clone(),
        })
        .map_err(|e| refused(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(refused("The restoration record exceeds its byte limit."));
        }
        Ok(bytes)
    }
    fn decode(bytes: &[u8]) -> Result<Self, CoreError> {
        let value: Envelope = serde_json::from_slice(bytes).map_err(|e| refused(e.to_string()))?;
        let body = value.body;
        if body.version != 1
            || body.id()? != value.sha256
            || body.encoded()? != bytes
            || body.before.len() > 20_000
            || body.actions.is_empty()
            || body.actions.len() > 512
        {
            return Err(refused(
                "Invalid restoration record identity, version or population.",
            ));
        }
        let mut paths = std::collections::BTreeSet::new();
        for action in &body.actions {
            confined::validate_relative_path(&action.path)?;
            if !paths.insert(&action.path)
                || action.to_mode > 0o7777
                || action.reason.len() > 256
                || transport::operational(&action.path)
                || action.path.starts_with(".qboot/restoration/")
            {
                return Err(refused("Invalid restoration record action."));
            }
            if action.directory {
                if action.from_mode.is_some()
                    || action.to_mode != 0o700
                    || !matches!(
                        action.path.as_str(),
                        ".qboot/knowledge/objects" | ".qboot/knowledge/receipts"
                    )
                    || body.before.contains_key(&action.path)
                {
                    return Err(refused("Invalid restoration directory action."));
                }
            } else if body.before.get(&action.path).is_none_or(|v| {
                v.directory || Some(v.mode) != action.from_mode || action.to_mode == v.mode
            }) {
                return Err(refused("Invalid restoration file action."));
            }
        }
        for (path, v) in &body.before {
            confined::validate_relative_path(path)?;
            if transport::operational(path)
                || path.starts_with(".qboot/restoration/")
                || v.mode > 0o7777
                || v.sha256.len() != 64
                || !v
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(refused("Invalid restoration input version."));
            }
        }
        Ok(body)
    }
    pub fn require(&self, snapshot: &Snapshot) -> Result<(), CoreError> {
        let actual = versions(snapshot);
        let mut expected = self.before.clone();
        for action in &self.actions {
            if let Some(current) = actual.get(&action.path) {
                if action.directory {
                    if current.directory
                        && current.mode == action.to_mode
                        && current.sha256 == sha256_hex(b"")
                    {
                        expected.insert(action.path.clone(), current.clone());
                    }
                } else if let Some(before) = expected.get_mut(&action.path)
                    && current.mode == action.to_mode
                {
                    before.mode = action.to_mode;
                }
            }
        }
        if actual != expected || snapshot.root_mode != self.root_mode {
            return Err(refused(
                "Project bytes, permissions or file population changed outside the recorded restoration. Nothing further was repaired.",
            ));
        }
        Ok(())
    }
    pub fn require_plan(&self, snapshot: &Snapshot, actions: &[Action]) -> Result<(), CoreError> {
        self.require(snapshot)?;
        let remaining: Vec<_> = self
            .actions
            .iter()
            .filter(|a| {
                snapshot
                    .entries
                    .get(&a.path)
                    .is_none_or(|v| v.mode != a.to_mode || v.directory != a.directory)
            })
            .cloned()
            .collect();
        if remaining != actions {
            return Err(refused(
                "The retained restoration no longer matches the verified repair plan.",
            ));
        }
        Ok(())
    }
    pub fn install(&self, root: &Path) -> Result<(), CoreError> {
        if load(root)?.is_some() {
            return Err(refused("A restoration is already pending."));
        }
        let retained = Snapshot::records(root)?;
        let count = retained.as_ref().map_or(0, |s| s.entries.len());
        let bytes = retained
            .as_ref()
            .map_or(0, |s| s.contents.values().map(Vec::len).sum::<usize>());
        if count >= 64
            || bytes.saturating_add(self.encoded()?.len().saturating_mul(2)) > 16 * 1024 * 1024
        {
            return Err(refused(
                "The restoration audit has no room for a complete new intent and audit. No metadata was changed.",
            ));
        }
        confined::write_new(root, PENDING, &self.encoded()?, 0o600, Some(0o600))
    }
    pub fn require_pending(&self, root: &Path) -> Result<(), CoreError> {
        if load(root)?.as_ref() != Some(self) {
            return Err(refused(
                "The restoration record changed. No further repairs were made.",
            ));
        }
        Ok(())
    }
    pub fn finish(&self, root: &Path) -> Result<(), CoreError> {
        self.require_pending(root)?;
        let audit = format!(".qboot/restoration/{}.json", self.id()?);
        match confined::read(root, &audit, LIMIT)? {
            Some(bytes) if bytes != self.encoded()? => {
                return Err(refused(
                    "The restoration audit already contains different evidence.",
                ));
            }
            Some(_) => {}
            None => confined::write_new(root, &audit, &self.encoded()?, 0o600, Some(0o600))?,
        }
        self.require_pending(root)?;
        confined::remove(root, PENDING)
    }
}

pub(super) fn load(root: &Path) -> Result<Option<Intent>, CoreError> {
    let Some(records) = Snapshot::records(root)? else {
        return Ok(None);
    };
    if records.entries.len() > 65
        || records.contents.values().map(Vec::len).sum::<usize>() > 16 * 1024 * 1024
    {
        return Err(refused(
            "The restoration audit exceeds its retained population or byte limit.",
        ));
    }
    let mut pending = None;
    for (path, version) in &records.entries {
        if version.directory || version.mode != 0o600 || path.contains('/') {
            return Err(refused(
                "The restoration records have invalid paths or private permissions.",
            ));
        }
        let body = Intent::decode(&records.contents[path])?;
        if path == "pending.json" {
            pending = Some(body);
        } else if path != &format!("{}.json", body.id()?) {
            return Err(refused(
                "An unrecognized file is present in the restoration audit.",
            ));
        }
    }
    Ok(pending)
}

pub(super) fn witness(root: &Path) -> Result<Option<String>, CoreError> {
    Snapshot::records(root)?
        .map(|s| s.fingerprint())
        .transpose()
}

pub(crate) fn ensure_clear(root: &Path) -> Result<(), CoreError> {
    if confined::ordinary_exists(root, PENDING)? {
        return Err(refused(
            "A copied-project restoration is unfinished. Use Restore copied project to review and continue it.",
        ));
    }
    Ok(())
}
