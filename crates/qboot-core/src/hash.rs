//! Approval hashing (spec/03 §8) over a layer's artifacts (spec/04 §10).

use std::collections::BTreeMap;
#[cfg(any(not(unix), test))]
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{CoreError, ParseError};
use crate::formats::stores::{self, Assumptions, Entries, Requirements};
use crate::snapshot::Layer;

pub const REQUIREMENTS: &str = "docs/requirements.toml";
pub const ASSUMPTIONS: &str = "docs/assumptions.toml";

/// Store codes whose entries belong to a layer (story entries count as backlog).
fn codes(layer: Layer) -> &'static [&'static str] {
    match layer {
        Layer::Vision => &["VIS"],
        Layer::Architecture => &["ARC"],
        Layer::Contracts => &["CON"],
        Layer::Backlog => &["BLG", "STY"],
    }
}

/// Files directly in `dir` with extension `ext` (relative paths, sorted).
fn files_in(root: &Path, dir: &str, ext: &str, recursive: bool) -> Vec<String> {
    #[cfg(unix)]
    {
        let prefix = format!("{dir}/");
        crate::fsio::confined::artifact_files(root)
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                p.strip_prefix(&prefix).is_some_and(|suffix| {
                    (recursive || !suffix.contains('/'))
                        && (ext.is_empty() || Path::new(p).extension().is_some_and(|e| e == ext))
                })
            })
            .collect()
    }
    #[cfg(not(unix))]
    {
        let mut out = Vec::new();
        let base = root.join(dir);
        let mut stack = vec![base.clone()];
        while let Some(d) = stack.pop() {
            let Ok(entries) = fs::read_dir(&d) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if recursive {
                        stack.push(p);
                    }
                } else if (ext.is_empty() || p.extension().is_some_and(|x| x == ext))
                    && let Ok(rel) = p.strip_prefix(root)
                {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        out.sort();
        out
    }
}

/// The artifacts of a layer as they exist now, real and virtual paths, sorted.
pub fn layer_artifacts(root: &Path, layer: Layer) -> Vec<String> {
    let mut out = Vec::new();
    let existing = |p: &str| root.join(p).is_file().then(|| p.to_string());
    match layer {
        Layer::Vision => {
            out.extend(existing("docs/vision.md"));
            out.extend(files_in(root, "docs/diagrams/vision", "json", false));
        }
        Layer::Architecture => {
            out.extend(existing("docs/architecture.md"));
            out.extend(files_in(root, "docs/adr", "md", false));
            out.extend(files_in(root, "docs/diagrams/architecture", "json", false));
        }
        Layer::Contracts => {
            out.extend(files_in(root, "docs/contracts", "md", false));
            out.extend(existing("docs/glossary.md"));
            out.extend(files_in(root, "docs/diagrams/contracts", "json", false));
        }
        Layer::Backlog => {
            out.extend(files_in(root, "docs/diagrams/story", "json", true));
            out.extend(existing("backlog/backlog.toml"));
            out.extend(files_in(root, "backlog/stories", "md", false));
            out.extend(files_in(root, "backlog/tasks", "md", false));
            out.extend(files_in(root, "docs/diagrams/backlog", "json", false));
            out.extend(files_in(root, "docs/interview/story", "", true));
        }
    }
    for code in codes(layer) {
        out.push(format!("{REQUIREMENTS}#{code}"));
        out.push(format!("{ASSUMPTIONS}#{code}"));
    }
    out.sort();
    out.dedup();
    out
}

/// JSON with object keys sorted and no whitespace.
pub fn canonical_json(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Object(map) => {
            let sorted: BTreeMap<&String, &serde_json::Value> = map.iter().collect();
            let parts: Vec<String> = sorted
                .into_iter()
                .map(|(k, v)| {
                    format!(
                        "{}:{}",
                        serde_json::Value::String(k.clone()),
                        canonical_json(v)
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        serde_json::Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(canonical_json)
                .collect::<Vec<_>>()
                .join(",")
        ),
        other => other.to_string(),
    }
}

/// Bytes of an artifact: the file, or for a virtual path `<store>#<CODE>` the
/// canonical serialisation of that layer's entries.
pub fn artifact_bytes(root: &Path, artifact: &str) -> Result<Vec<u8>, CoreError> {
    if let Some((store, code)) = artifact.split_once('#') {
        let text = crate::fsio::read_project_text(root, store)?.unwrap_or_default();
        let entries = match store {
            REQUIREMENTS => stores::parse::<Requirements>(store, &text)?.entries(),
            ASSUMPTIONS => stores::parse::<Assumptions>(store, &text)?.entries(),
            other => {
                return Err(ParseError::new(
                    "store.hash.virtual_path",
                    other,
                    1,
                    format!("{artifact} is not a hashable store"),
                )
                .into());
            }
        };
        let mut mine: Vec<_> = entries.into_iter().filter(|(_, c, _)| c == code).collect();
        mine.sort_by(|a, b| a.0.cmp(&b.0));
        let lines: Vec<String> = mine.iter().map(|(_, _, v)| canonical_json(v)).collect();
        return Ok(lines.join("\n").into_bytes());
    }
    crate::fsio::read_project(root, artifact, 32 * 1024 * 1024)?
        .ok_or_else(|| CoreError::Refused(format!("{artifact} is missing")))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// The approval hash and the per-artifact hashes it was built from.
pub fn approval_hash(
    root: &Path,
    artifacts: &[String],
) -> Result<(String, BTreeMap<String, String>), CoreError> {
    let mut sorted = artifacts.to_vec();
    sorted.sort();
    let mut per = BTreeMap::new();
    let mut acc = Vec::new();
    for a in &sorted {
        let h = sha256_hex(&artifact_bytes(root, a)?);
        acc.extend_from_slice(a.as_bytes());
        acc.push(0);
        acc.extend_from_slice(h.as_bytes());
        acc.push(b'\n');
        per.insert(a.clone(), h);
    }
    Ok((format!("sha256:{}", sha256_hex(&acc)), per))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        let w = |p: &str, t: &str| {
            let path = dir.path().join(p);
            fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            fs::write(path, t).expect("write");
        };
        w(
            "docs/vision.md",
            "<!-- qboot:doc layer=vision version=1 -->\n# V\n",
        );
        w("docs/diagrams/vision/context.json", "{}");
        w("docs/diagrams/vision/notes.txt", "not an artifact");
        w(
            REQUIREMENTS,
            "[[requirement]]\nid = \"R-VIS-002\"\nlayer = \"vision\"\ntext = \"b\"\n\n[[requirement]]\nid = \"R-VIS-001\"\nlayer = \"vision\"\ntext = \"a\"\n\n[[requirement]]\nid = \"R-ARC-001\"\nlayer = \"architecture\"\ntext = \"c\"\n",
        );
        dir
    }

    #[test]
    fn artifacts_follow_spec_04_section_10() {
        let dir = project();
        assert_eq!(
            layer_artifacts(dir.path(), Layer::Vision),
            vec![
                "docs/assumptions.toml#VIS",
                "docs/diagrams/vision/context.json",
                "docs/requirements.toml#VIS",
                "docs/vision.md",
            ]
        );
    }

    #[test]
    fn virtual_paths_are_canonical_and_layer_scoped() {
        let dir = project();
        let bytes = artifact_bytes(dir.path(), "docs/requirements.toml#VIS").expect("bytes");
        let text = String::from_utf8(bytes).expect("utf8");
        assert_eq!(
            text,
            "{\"created\":\"\",\"id\":\"R-VIS-001\",\"layer\":\"vision\",\"sources\":[],\"status\":\"active\",\"superseded_by\":\"\",\"text\":\"a\"}\n{\"created\":\"\",\"id\":\"R-VIS-002\",\"layer\":\"vision\",\"sources\":[],\"status\":\"active\",\"superseded_by\":\"\",\"text\":\"b\"}"
        );
    }

    #[test]
    fn hash_ignores_other_layers_and_changes_with_own_artifacts() {
        let dir = project();
        let arts = layer_artifacts(dir.path(), Layer::Vision);
        let (h1, per) = approval_hash(dir.path(), &arts).expect("hash");
        assert!(h1.starts_with("sha256:"));
        assert_eq!(per.len(), 4);
        // Adding an ARC requirement does not change the vision hash.
        let reqs = dir.path().join(REQUIREMENTS);
        let mut t = fs::read_to_string(&reqs).expect("read");
        t.push_str(
            "\n[[requirement]]\nid = \"R-ARC-002\"\nlayer = \"architecture\"\ntext = \"d\"\n",
        );
        fs::write(&reqs, &t).expect("write");
        assert_eq!(approval_hash(dir.path(), &arts).expect("hash").0, h1);
        // Editing vision.md does.
        fs::write(dir.path().join("docs/vision.md"), "changed").expect("write");
        assert_ne!(approval_hash(dir.path(), &arts).expect("hash").0, h1);
    }
}
