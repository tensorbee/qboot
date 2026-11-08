//! Explicit metadata restoration. Preview verifies a disposable copy; it never
//! repairs the selected project or substitutes model output for retained bytes.
#[cfg(unix)]
mod records;
#[cfg(unix)]
mod verification;

use crate::error::CoreError;
#[cfg(unix)]
use crate::{fsio::confined::transport::Snapshot, hash::sha256_hex};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "RestorationAction"))]
pub struct Action {
    pub path: String,
    pub directory: bool,
    pub from_mode: Option<u32>,
    pub to_mode: u32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "RestorationPreview"))]
pub struct Preview {
    pub id: String,
    pub actions: Vec<Action>,
    pub resuming: bool,
}

fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}

impl crate::engine::Engine {
    pub fn preview_restoration(root: &Path) -> Result<Preview, CoreError> {
        preview(root)
    }
    pub fn apply_restoration(root: &Path, preview_id: &str) -> Result<(), CoreError> {
        apply(root, preview_id)
    }
}

pub fn supported() -> bool {
    cfg!(unix)
}

#[cfg(not(unix))]
pub fn preview(_root: &Path) -> Result<Preview, CoreError> {
    Err(refused(
        "Verified copied-project permission restoration is not supported on this platform.",
    ))
}
#[cfg(not(unix))]
pub fn apply(_root: &Path, _preview_id: &str) -> Result<(), CoreError> {
    Err(refused(
        "Verified copied-project permission restoration is not supported on this platform.",
    ))
}

#[cfg(unix)]
pub fn preview(root: &Path) -> Result<Preview, CoreError> {
    let (snapshot, actions, pending, records_witness) = verified(root)?;
    plan(
        &snapshot,
        actions,
        pending.as_ref(),
        records_witness.as_deref(),
    )
}

#[cfg(unix)]
fn plan(
    snapshot: &Snapshot,
    actions: Vec<Action>,
    pending: Option<&records::Intent>,
    records_witness: Option<&str>,
) -> Result<Preview, CoreError> {
    let id = sha256_hex(
        &serde_json::to_vec(&(
            snapshot.fingerprint()?,
            &actions,
            pending.map(records::Intent::id).transpose()?,
            records_witness,
        ))
        .map_err(|e| refused(e.to_string()))?,
    );
    Ok(Preview {
        id,
        actions,
        resuming: pending.is_some(),
    })
}

#[cfg(unix)]
type Prepared = (
    Snapshot,
    Vec<Action>,
    Option<records::Intent>,
    Option<String>,
);
#[cfg(unix)]
fn verified(root: &Path) -> Result<Prepared, CoreError> {
    let records_witness = records::witness(root)?;
    let pending = records::load(root)?;
    let snapshot = Snapshot::capture(root)?;
    if let Some(pending) = &pending {
        pending.require(&snapshot)?;
    }
    let actions = verification::verify(&snapshot)?;
    if let Some(pending) = &pending {
        pending.require_plan(&snapshot, &actions)?;
    }
    if actions.len() > 512 {
        return Err(refused("The restoration plan exceeds its action limit."));
    }
    let audit_bytes =
        Snapshot::records(root)?.map_or(0, |s| s.contents.values().map(Vec::len).sum::<usize>());
    let bytes: usize = snapshot
        .contents
        .values()
        .map(Vec::len)
        .sum::<usize>()
        .saturating_add(audit_bytes);
    if bytes
        .checked_mul(actions.len().saturating_mul(8).saturating_add(32))
        .is_none_or(|n| n > 512 * 1024 * 1024)
    {
        return Err(refused(
            "The complete restoration rechecks exceed their read budget.",
        ));
    }
    if snapshot.fingerprint()? != Snapshot::capture(root)?.fingerprint()? {
        return Err(refused(
            "The project changed during verification. Preview it again.",
        ));
    }
    if records::load(root)? != pending || records::witness(root)? != records_witness {
        return Err(refused("Restoration evidence changed during preview."));
    }
    Ok((snapshot, actions, pending, records_witness))
}

#[cfg(unix)]
pub(crate) use records::ensure_clear;

/// Apply only the exact inspected plan. Normal canonical recovery remains a
/// separate ordinary open after this metadata operation releases both leases.
#[cfg(unix)]
pub fn apply(root: &Path, preview_id: &str) -> Result<(), CoreError> {
    apply_with(root, preview_id, |_| Ok(()))
}

#[cfg(unix)]
pub(crate) fn apply_with(
    root: &Path,
    preview_id: &str,
    mut checkpoint: impl FnMut(usize) -> Result<(), CoreError>,
) -> Result<(), CoreError> {
    let (snapshot, actions, pending, records_witness) = verified(root)?;
    if plan(
        &snapshot,
        actions.clone(),
        pending.as_ref(),
        records_witness.as_deref(),
    )?
    .id != preview_id
    {
        return Err(refused(
            "This restoration preview is out of date. Preview the project again.",
        ));
    }
    if actions.is_empty() && pending.is_none() {
        return Ok(());
    }
    let _project = crate::fsio::ProjectLock::acquire(root)?
        .ok_or_else(|| refused("Close the project in its other window before restoring it."))?;
    let _store = crate::fsio::confined::transport::store_lease(root)?;
    if snapshot.fingerprint()? != Snapshot::capture(root)?.fingerprint()? {
        return Err(refused(
            "The project changed before restoration. Preview it again.",
        ));
    }
    if records::witness(root)? != records_witness {
        return Err(refused("The restoration records changed after preview."));
    }
    let intent = match pending {
        Some(intent) => {
            intent.require_pending(root)?;
            intent
        }
        None => {
            let intent = records::Intent::new(&snapshot, actions.clone());
            intent.install(root)?;
            intent
        }
    };
    let held_records = records::witness(root)?;
    checkpoint(0)?;
    let mut observed = Snapshot::capture(root)?;
    if observed.fingerprint()? != snapshot.fingerprint()? {
        return Err(refused(
            "The project changed after recording the restoration.",
        ));
    }
    for (index, action) in actions.iter().enumerate() {
        if records::witness(root)? != held_records {
            return Err(refused("The restoration records changed between repairs."));
        }
        intent.require_pending(root)?;
        let current = Snapshot::capture(root)?;
        if current.fingerprint()? != observed.fingerprint()? {
            return Err(refused("The project changed between restoration steps."));
        }
        intent.require(&current)?;
        crate::fsio::confined::transport::apply(
            root,
            &current,
            &action.path,
            action.to_mode,
            action.directory,
        )?;
        let after = Snapshot::capture(root)?;
        require_step(&current, &after, action)?;
        intent.require(&after)?;
        observed = after;
        checkpoint(index + 1)?;
    }
    intent.require_pending(root)?;
    let (current, remaining, pending, current_records) = verified(root)?;
    if current.root != snapshot.root
        || !remaining.is_empty()
        || pending.as_ref() != Some(&intent)
        || current_records != held_records
    {
        return Err(refused(
            "Restoration did not reach its verified metadata result.",
        ));
    }
    checkpoint(actions.len() + 1)?;
    intent.finish(root)
}

#[cfg(unix)]
fn require_step(before: &Snapshot, after: &Snapshot, action: &Action) -> Result<(), CoreError> {
    let mut expected = before.entries.clone();
    if action.directory {
        let actual = after
            .entries
            .get(&action.path)
            .ok_or_else(|| refused("The restored folder disappeared."))?;
        if !actual.directory || actual.mode != action.to_mode || actual.sha256 != sha256_hex(b"") {
            return Err(refused(
                "The restored folder does not match its recorded result.",
            ));
        }
        expected.insert(action.path.clone(), actual.clone());
    } else {
        let file = expected
            .get_mut(&action.path)
            .ok_or_else(|| refused("The restored file disappeared."))?;
        file.mode = action.to_mode;
    }
    expected.retain(|path, _| !crate::fsio::confined::transport::operational(path));
    let mut actual = after.entries.clone();
    actual.retain(|path, _| !crate::fsio::confined::transport::operational(path));
    if before.root != after.root || before.root_mode != after.root_mode || expected != actual {
        return Err(refused(
            "Project inputs changed during the metadata repair. No further repairs were made.",
        ));
    }
    Ok(())
}
