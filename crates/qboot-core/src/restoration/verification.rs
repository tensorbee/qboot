//! Tentative metadata is tested only in an isolated copy. A candidate mode does
//! not enter the real plan until the existing canonical verifiers accept it.
use super::*;
use crate::{
    engine::Engine,
    init::receipt,
    knowledge::store::{Store, generations},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::PermissionsExt,
};

const OBJECTS: &str = ".qboot/knowledge/objects/";
const REQUIRED: [&str; 2] = [".qboot/knowledge/objects", ".qboot/knowledge/receipts"];

#[derive(Default)]
struct Modes(BTreeMap<String, (u32, u32, String)>);
impl Modes {
    fn add(
        &mut self,
        snapshot: &Snapshot,
        path: &str,
        hash: &str,
        mask: u32,
        bits: u32,
        reason: &str,
    ) -> Result<(), CoreError> {
        let Some(file) = snapshot.entries.get(path) else {
            return Ok(());
        };
        if file.directory || file.sha256 != hash {
            return Ok(());
        }
        if mask > 0o7777 || bits & !mask != 0 {
            return Err(refused("Invalid recorded restoration mode."));
        }
        if let Some((old_mask, old_bits, _)) = self.0.get(path)
            && (old_bits ^ bits) & old_mask & mask != 0
        {
            return Err(refused(format!(
                "Conflicting recorded permissions for {path}."
            )));
        }
        let entry = self.0.entry(path.into()).or_insert((0, 0, reason.into()));
        entry.0 |= mask;
        entry.1 |= bits;
        Ok(())
    }
    fn mode(&self, path: &str, observed: u32) -> u32 {
        self.0
            .get(path)
            .map_or(observed, |(mask, bits, _)| (observed & !mask) | bits)
    }
}

fn fingerprint(value: &Value) -> Option<(&str, u32)> {
    Some((
        value.get("sha256")?.as_str()?,
        u32::try_from(value.get("mode")?.as_u64()?).ok()?,
    ))
}

fn token(
    modes: &mut Modes,
    snapshot: &Snapshot,
    path: &str,
    value: &Value,
    mask: u32,
) -> Result<(), CoreError> {
    if let Some((hash, mode)) = value.as_str().and_then(|s| s.rsplit_once(':'))
        && let Ok(mode) = u32::from_str_radix(mode, 8)
    {
        modes.add(
            snapshot,
            path,
            hash,
            mask,
            mode,
            "Match permissions recorded before the interrupted save",
        )?;
    }
    Ok(())
}

fn pending_modes(snapshot: &Snapshot, modes: &mut Modes) -> Result<(), CoreError> {
    let Some(bytes) = snapshot.contents.get(crate::execution::publication::INTENT) else {
        return Ok(());
    };
    let envelope: Value = serde_json::from_slice(bytes).map_err(|e| refused(e.to_string()))?;
    let body = &envelope["body"];
    let writes = body["writes"]
        .as_array()
        .ok_or_else(|| refused("The interrupted save has no write population."))?;
    if writes.len() > 256 {
        return Err(refused("The interrupted save exceeds its write limit."));
    }
    for write in writes {
        let path = write["path"]
            .as_str()
            .ok_or_else(|| refused("Missing interrupted-save path."))?;
        for field in ["before", "after"] {
            if let Some((hash, mode)) = fingerprint(&write[field]) {
                modes.add(
                    snapshot,
                    path,
                    hash,
                    0o7777,
                    mode,
                    "Match permissions recorded before the interrupted save",
                )?;
            }
        }
        if let (Some(path), Some((hash, mode))) =
            (write["payload"].as_str(), fingerprint(&write["after"]))
        {
            modes.add(
                snapshot,
                path,
                hash,
                0o7777,
                mode,
                "Match permissions recorded for the interrupted save's staged file",
            )?;
        }
    }
    for field in ["metadata", "context_metadata"] {
        if let Some(values) = body[field].as_object() {
            for (path, value) in values {
                token(modes, snapshot, path, value, 0o7777)?;
            }
        }
    }
    for field in ["before", "after"] {
        if let Some(values) = body[field]["files"].as_object() {
            for (path, value) in values {
                token(modes, snapshot, path, value, 0o111)?;
            }
        }
    }
    Ok(())
}

fn shadow(
    snapshot: &Snapshot,
    modes: &Modes,
    private_objects: bool,
) -> Result<tempfile::TempDir, CoreError> {
    let temp = tempfile::tempdir().map_err(|e| refused(e.to_string()))?;
    let root = temp.path();
    for (path, version) in &snapshot.entries {
        if version.directory {
            fs::create_dir_all(root.join(path)).map_err(|e| CoreError::io(root, &e))?;
        }
    }
    for (path, bytes) in &snapshot.contents {
        let destination = root.join(path);
        fs::write(&destination, bytes).map_err(|e| CoreError::io(&destination, &e))?;
        let mode = if private_objects && path.starts_with(OBJECTS) {
            0o600
        } else {
            modes.mode(path, snapshot.entries[path].mode)
        };
        fs::set_permissions(&destination, fs::Permissions::from_mode(mode))
            .map_err(|e| CoreError::io(&destination, &e))?;
    }
    for path in REQUIRED {
        fs::create_dir_all(root.join(path)).map_err(|e| CoreError::io(root, &e))?;
    }
    // Directory permissions are preserved once the isolated copy is populated.
    for (path, version) in snapshot.entries.iter().rev() {
        if version.directory {
            fs::set_permissions(root.join(path), fs::Permissions::from_mode(version.mode))
                .map_err(|e| CoreError::io(root, &e))?;
        }
    }
    Ok(temp)
}

fn validate(root: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>), CoreError> {
    let engine = Engine::open(root, false)?;
    if engine.read_only() {
        return Err(refused(
            "The verification copy could not acquire its own write lock.",
        ));
    }
    let project = engine.project();
    let store = Store::open_write(root)?;
    store.recover_transport_checkpoint()?;
    let init =
        receipt::load(root)?.ok_or_else(|| refused("Missing restoration initialization."))?;
    if init
        .body
        .created
        .contains_key(".qboot/knowledge/inputs.json")
        || crate::fsio::confined::ordinary_exists(root, ".qboot/knowledge/inputs.json")?
        || crate::fsio::confined::ordinary_exists(root, ".qboot/knowledge/input-pending.json")?
        || crate::fsio::confined::is_directory(root, ".qboot/knowledge/input-events")?
    {
        store.recover_typed_inputs()?;
    }
    let sources = store.transport_references();
    drop(store);
    let generations = generations::transport_objects(&project)?;
    Ok((sources, generations))
}

pub(super) fn verify(snapshot: &Snapshot) -> Result<Vec<Action>, CoreError> {
    let mut modes = Modes::default();
    pending_modes(snapshot, &mut modes)?;
    let first = shadow(snapshot, &modes, true)?;
    let init = receipt::load(first.path())?
        .ok_or_else(|| refused("Restoration requires the original initialization receipt."))?;
    for path in &init.body.executable {
        modes.add(
            snapshot,
            path,
            &init.body.created[path],
            0o7777,
            0o755,
            "Match the unchanged executable created with this project",
        )?;
    }
    drop(first);
    let first = shadow(snapshot, &modes, true)?;
    let (sources, generations) = validate(first.path())?;
    for path in sources {
        if let Some(file) = snapshot.entries.get(&path) {
            modes.add(
                snapshot,
                &path,
                &file.sha256,
                0o7177,
                0,
                "Keep the verified saved source record private",
            )?;
        }
    }
    for path in generations {
        if let Some(file) = snapshot.entries.get(&path) {
            modes.add(
                snapshot,
                &path,
                &file.sha256,
                0o7777,
                0o600,
                "Keep the verified saved question record private",
            )?;
        }
    }
    let mut actions = Vec::new();
    for (path, (_, _, reason)) in &modes.0 {
        let file = &snapshot.entries[path];
        let mode = modes.mode(path, file.mode);
        if mode != file.mode {
            actions.push(Action {
                path: path.clone(),
                directory: false,
                from_mode: Some(file.mode),
                to_mode: mode,
                reason: reason.clone(),
            });
        }
    }
    for path in REQUIRED {
        if !snapshot.entries.contains_key(path) {
            actions.push(Action {
                path: path.into(),
                directory: true,
                from_mode: None,
                to_mode: 0o700,
                reason: "Saved history confirms this required folder has no missing records".into(),
            });
        }
    }
    // Repeat all ordinary validators using only the proposed actions. This
    // prevents broad tentative normalization from leaking into the real plan.
    let final_copy = shadow(snapshot, &modes, false)?;
    validate(final_copy.path())?;
    actions.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(actions)
}
