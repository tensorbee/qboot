//! Exact successful initialization writes, not inferred template ownership.
use crate::{error::CoreError, hash::sha256_hex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path},
};
pub const PATH: &str = ".qboot/knowledge/init.json";
pub const APPEND_PENDING: &str = ".qboot/knowledge/init-append-pending.json";
pub const LIMIT: usize = 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Append {
    pub before: String,
    pub suffix: String,
    pub after: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub version: u32,
    pub at: String,
    pub created: BTreeMap<String, String>,
    pub executable: BTreeSet<String>,
    pub appended: BTreeMap<String, Append>,
    pub kept: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub id: String,
    pub body: Body,
}
fn fail(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}
fn path_ok(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 2048
        && !path.contains('\\')
        && !path.contains('#')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && path != PATH
}
fn hash_ok(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
impl Receipt {
    pub(crate) fn new(body: Body) -> Result<Self, CoreError> {
        let id = sha256_hex(&serde_json::to_vec(&body).map_err(|e| fail(e.to_string()))?);
        let result = Self { id, body };
        result.validate()?;
        Ok(result)
    }
    pub fn validate(&self) -> Result<(), CoreError> {
        let body = &self.body;
        let expected = sha256_hex(&serde_json::to_vec(body).map_err(|e| fail(e.to_string()))?);
        if body.version != 1
            || self.id != expected
            || time::OffsetDateTime::parse(&body.at, &time::format_description::well_known::Rfc3339)
                .is_err()
            || body.created.is_empty()
            || !body.created.contains_key("qboot.toml")
            || body.created.len() + body.kept.len() + body.appended.len() > 512
        {
            return Err(fail(
                "invalid initialization receipt identity, timestamp or population",
            ));
        }
        let mut seen = BTreeSet::new();
        for path in body
            .created
            .keys()
            .chain(body.appended.keys())
            .chain(body.kept.iter())
        {
            if !path_ok(path) || !seen.insert(path) {
                return Err(fail("invalid or overlapping initialization receipt paths"));
            }
        }
        if body
            .executable
            .iter()
            .any(|path| !body.created.contains_key(path))
        {
            return Err(fail(
                "initialization executable paths must name created files",
            ));
        }
        if body.created.values().any(|hash| !hash_ok(hash))
            || body.appended.iter().any(|(path, a)| {
                path != ".gitignore"
                    || !hash_ok(&a.before)
                    || !hash_ok(&a.suffix)
                    || !hash_ok(&a.after)
            })
        {
            return Err(fail(
                "invalid initialization output hash or append authority",
            ));
        }
        Ok(())
    }
    pub(crate) fn encoded(&self) -> Result<Vec<u8>, CoreError> {
        self.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| fail(e.to_string()))?;
        bytes.push(b'\n');
        if bytes.len() > LIMIT {
            return Err(fail("initialization receipt exceeds its byte limit"));
        }
        Ok(bytes)
    }
    /// Expected authored bytes remain fixed after user edits or removal. This is
    /// write evidence, not live-source completeness or human design approval.
    pub fn created_hashes(&self) -> Result<&BTreeMap<String, String>, CoreError> {
        self.validate()?;
        Ok(&self.body.created)
    }
}
pub fn load(root: &Path) -> Result<Option<Receipt>, CoreError> {
    let Some(bytes) = crate::fsio::read_project(root, PATH, LIMIT)? else {
        return Ok(None);
    };
    let receipt: Receipt = serde_json::from_slice(&bytes)
        .map_err(|e| fail(format!("invalid initialization receipt: {e}")))?;
    if receipt.encoded()? != bytes {
        return Err(fail("initialization receipt encoding was changed"));
    }
    Ok(Some(receipt))
}
