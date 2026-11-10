//! JSON schemas for model output (spec/05): loading, bundling and validation.
//!
//! Servers need one self-contained schema, so every `$ref` (into
//! `common.schema.json`, another schema file, or `#/$defs` of the same file) is
//! resolved and inlined, and `$id`/`$schema` keys are removed (spec/05 README).
//! Validation uses the same bundled form.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::validate::Issue;

/// Schemas shipped with qboot (copied from `spec/05-schemas` by `cargo xtask schemas`).
pub const BUILTIN: &[(&str, &str)] = &[
    (
        "answer_analysis",
        include_str!("../../../assets/schemas/answer_analysis.schema.json"),
    ),
    (
        "code_change",
        include_str!("../../../assets/schemas/code_change.schema.json"),
    ),
    (
        "code_change_exact",
        include_str!("../../../assets/schemas/code_change_exact.schema.json"),
    ),
    (
        "common",
        include_str!("../../../assets/schemas/common.schema.json"),
    ),
    (
        "diagram_set",
        include_str!("../../../assets/schemas/diagram_set.schema.json"),
    ),
    (
        "feature_applicability_meaning",
        include_str!("../../../assets/schemas/feature_applicability_meaning.schema.json"),
    ),
    (
        "feature_assurance",
        include_str!("../../../assets/schemas/feature_assurance.schema.json"),
    ),
    (
        "feature_assurance_classification",
        include_str!("../../../assets/schemas/feature_assurance_classification.schema.json"),
    ),
    (
        "feature_assurance_findings",
        include_str!("../../../assets/schemas/feature_assurance_findings.schema.json"),
    ),
    (
        "feature_classification_literal_findings",
        include_str!("../../../assets/schemas/feature_classification_literal_findings.schema.json"),
    ),
    (
        "feature_critic_correction",
        include_str!("../../../assets/schemas/feature_critic_correction.schema.json"),
    ),
    (
        "feature_critic_refusal",
        include_str!("../../../assets/schemas/feature_critic_refusal.schema.json"),
    ),
    (
        "feature_design",
        include_str!("../../../assets/schemas/feature_design.schema.json"),
    ),
    (
        "feature_guard_applicability",
        include_str!("../../../assets/schemas/feature_guard_applicability.schema.json"),
    ),
    (
        "feature_guard_applicability_meaning",
        include_str!("../../../assets/schemas/feature_guard_applicability_meaning.schema.json"),
    ),
    (
        "feature_guard_evidence_support",
        include_str!("../../../assets/schemas/feature_guard_evidence_support.schema.json"),
    ),
    (
        "feature_guard_findings",
        include_str!("../../../assets/schemas/feature_guard_findings.schema.json"),
    ),
    (
        "feature_guard_meaning_refs",
        include_str!("../../../assets/schemas/feature_guard_meaning_refs.schema.json"),
    ),
    (
        "feature_guard_scope_assessment",
        include_str!("../../../assets/schemas/feature_guard_scope_assessment.schema.json"),
    ),
    (
        "feature_skill_applicability",
        include_str!("../../../assets/schemas/feature_skill_applicability.schema.json"),
    ),
    (
        "feature_skill_findings",
        include_str!("../../../assets/schemas/feature_skill_findings.schema.json"),
    ),
    (
        "feature_task_findings",
        include_str!("../../../assets/schemas/feature_task_findings.schema.json"),
    ),
    (
        "question_assessment",
        include_str!("../../../assets/schemas/question_assessment.schema.json"),
    ),
    (
        "question_batch",
        include_str!("../../../assets/schemas/question_batch.schema.json"),
    ),
    (
        "question_framing",
        include_str!("../../../assets/schemas/question_framing.schema.json"),
    ),
    (
        "question_projection",
        include_str!("../../../assets/schemas/question_projection.schema.json"),
    ),
    (
        "review_findings",
        include_str!("../../../assets/schemas/review_findings.schema.json"),
    ),
    (
        "spec_draft",
        include_str!("../../../assets/schemas/spec_draft.schema.json"),
    ),
    (
        "story_set",
        include_str!("../../../assets/schemas/story_set.schema.json"),
    ),
    (
        "task_cards",
        include_str!("../../../assets/schemas/task_cards.schema.json"),
    ),
    (
        "test_audit",
        include_str!("../../../assets/schemas/test_audit.schema.json"),
    ),
    (
        "test_dispute",
        include_str!("../../../assets/schemas/test_dispute.schema.json"),
    ),
    (
        "test_list",
        include_str!("../../../assets/schemas/test_list.schema.json"),
    ),
];

/// At most this many issues are reported per validation (spec/02 §4).
pub const MAX_ISSUES: usize = 10;

const MAX_DEPTH: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum SchemaError {
    #[error("{name}: invalid JSON: {message}")]
    Json { name: String, message: String },
    #[error("{name}: unresolvable $ref `{reference}`")]
    Ref { name: String, reference: String },
    #[error("{name}: $ref nesting deeper than {MAX_DEPTH} (cycle?)")]
    Depth { name: String },
    #[error("{name}: does not compile: {message}")]
    Compile { name: String, message: String },
    #[error("reading {path}: {message}")]
    Io { path: String, message: String },
}

impl SchemaError {
    pub fn code(&self) -> &'static str {
        "model.schema_load"
    }
}

struct Compiled {
    bundled: Value,
    server: Value,
    validator: jsonschema::Validator,
}

/// All schemas, bundled and compiled once.
pub struct SchemaStore {
    compiled: BTreeMap<String, Compiled>,
}

impl std::fmt::Debug for SchemaStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SchemaStore")
            .field("schemas", &self.compiled.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl SchemaStore {
    /// The built-in schemas. They are tested to compile, so this cannot fail at
    /// runtime unless the build embedded a broken file.
    pub fn builtin() -> Result<SchemaStore, SchemaError> {
        let raw = BUILTIN
            .iter()
            .map(|(name, text)| parse(name, text).map(|v| (name.to_string(), v)))
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        SchemaStore::from_raw(raw)
    }

    /// No schemas: for clients that only make plain calls (status polling).
    pub fn empty() -> SchemaStore {
        SchemaStore {
            compiled: BTreeMap::new(),
        }
    }

    /// Schemas from a directory of `<name>.schema.json` files (a project's
    /// `.qboot/schemas/`).
    pub fn from_dir(dir: &Path) -> Result<SchemaStore, SchemaError> {
        let io = |e: std::io::Error| SchemaError::Io {
            path: dir.display().to_string(),
            message: e.to_string(),
        };
        let mut raw = BTreeMap::new();
        for entry in fs::read_dir(dir).map_err(io)? {
            let path = entry.map_err(io)?.path();
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".schema.json"))
            else {
                continue;
            };
            let text = fs::read_to_string(&path).map_err(io)?;
            raw.insert(name.to_string(), parse(name, &text)?);
        }
        SchemaStore::from_raw(raw)
    }

    fn from_raw(raw: BTreeMap<String, Value>) -> Result<SchemaStore, SchemaError> {
        let mut compiled = BTreeMap::new();
        for (name, doc) in &raw {
            let bundled = bundle_value(&raw, name, doc, 0)?;
            let validator =
                jsonschema::validator_for(&bundled).map_err(|e| SchemaError::Compile {
                    name: name.clone(),
                    message: e.to_string(),
                })?;
            let mut server = loosen(&bundled);
            if matches!(
                name.as_str(),
                "feature_assurance_findings"
                    | "feature_skill_findings"
                    | "feature_guard_findings"
                    | "feature_classification_literal_findings"
            ) {
                omit_transport_annotations(&mut server);
            }
            compiled.insert(
                name.clone(),
                Compiled {
                    bundled,
                    server,
                    validator,
                },
            );
        }
        Ok(SchemaStore { compiled })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.compiled.keys().map(String::as_str)
    }

    /// The self-contained schema: shown in prompt-only mode and used to validate.
    pub fn bundled(&self, name: &str) -> Option<&Value> {
        self.compiled.get(name).map(|c| &c.bundled)
    }

    /// The schema sent in `response_format`: the bundled schema with every
    /// `oneOf`/`anyOf`/`allOf` folded into plain properties. Server grammars
    /// (Ollama, llama.cpp) mishandle combinators, so they get this permissive
    /// superset; replies are still validated against the full schema.
    pub fn server(&self, name: &str) -> Option<&Value> {
        self.compiled.get(name).map(|c| &c.server)
    }

    /// Validate an instance; `None` if the schema is unknown.
    pub fn validate(&self, name: &str, instance: &Value) -> Option<Vec<Issue>> {
        let compiled = self.compiled.get(name)?;
        Some(
            compiled
                .validator
                .iter_errors(instance)
                .take(MAX_ISSUES)
                .map(|e| Issue::new(e.instance_path().to_string(), e.to_string()))
                .collect(),
        )
    }
}

/// Visit schema nodes only. Property names and annotation/example data are not
/// schema keywords, even when their keys happen to be `title` or `description`.
fn omit_transport_annotations(schema: &mut Value) {
    let Some(node) = schema.as_object_mut() else {
        return;
    };
    for key in ["title", "description", "$comment"] {
        node.remove(key);
    }
    for key in [
        "properties",
        "patternProperties",
        "$defs",
        "definitions",
        "dependentSchemas",
    ] {
        if let Some(children) = node.get_mut(key).and_then(Value::as_object_mut) {
            for child in children.values_mut() {
                omit_transport_annotations(child);
            }
        }
    }
    for key in [
        "items",
        "additionalProperties",
        "additionalItems",
        "unevaluatedProperties",
        "propertyNames",
        "contains",
        "unevaluatedItems",
        "not",
        "if",
        "then",
        "else",
    ] {
        if let Some(child) = node.get_mut(key) {
            if let Some(children) = child.as_array_mut() {
                for child in children {
                    omit_transport_annotations(child);
                }
            } else {
                omit_transport_annotations(child);
            }
        }
    }
    for key in ["allOf", "anyOf", "oneOf", "prefixItems"] {
        if let Some(children) = node.get_mut(key).and_then(Value::as_array_mut) {
            for child in children {
                omit_transport_annotations(child);
            }
        }
    }
}

fn parse(name: &str, text: &str) -> Result<Value, SchemaError> {
    serde_json::from_str(text).map_err(|e| SchemaError::Json {
        name: name.to_string(),
        message: e.to_string(),
    })
}

/// Inline every `$ref` in `value`, resolving relative to the document `doc`.
fn bundle_value(
    raw: &BTreeMap<String, Value>,
    doc: &str,
    value: &Value,
    depth: usize,
) -> Result<Value, SchemaError> {
    if depth > MAX_DEPTH {
        return Err(SchemaError::Depth { name: doc.into() });
    }
    match value {
        Value::Object(map) => {
            if let Some(Value::String(reference)) = map.get("$ref") {
                let (target_doc, target) = resolve(raw, doc, reference)?;
                let mut out = match bundle_value(raw, &target_doc, &target, depth + 1)? {
                    Value::Object(m) => m,
                    other => return Ok(other),
                };
                // Sibling keywords (e.g. a local description) apply alongside the target.
                for (k, v) in map {
                    if k != "$ref" && k != "$id" && k != "$schema" {
                        out.insert(k.clone(), bundle_value(raw, doc, v, depth + 1)?);
                    }
                }
                return Ok(Value::Object(out));
            }
            let mut out = Map::new();
            for (k, v) in map {
                if k == "$id" || k == "$schema" {
                    continue;
                }
                // `$defs` are only reachable through `$ref`s, which are now inlined.
                if k == "$defs" && depth == 0 {
                    continue;
                }
                out.insert(k.clone(), bundle_value(raw, doc, v, depth)?);
            }
            Ok(Value::Object(out))
        }
        Value::Array(items) => items
            .iter()
            .map(|v| bundle_value(raw, doc, v, depth))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        other => Ok(other.clone()),
    }
}

/// Rewrite combinators into the one form server grammars handle (Ollama
/// mishandles a `oneOf` whose alternatives only add constraints to the parent):
/// an `anyOf` of complete objects. Each alternative becomes the parent merged
/// with it, without the properties only other alternatives require, so
/// `kind: graph` can only come with a `graph` body. `allOf` is merged into
/// the parent.
fn loosen(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out: Map<String, Value> = map
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "oneOf" | "anyOf" | "allOf"))
                .map(|(k, v)| (k.clone(), loosen(v)))
                .collect();
            if let Some(Value::Array(alts)) = map.get("allOf") {
                for alt in alts {
                    out = merge(out, &loosen(alt), &[]);
                }
            }
            let alts = ["oneOf", "anyOf"]
                .iter()
                .filter_map(|k| map.get(*k).and_then(Value::as_array))
                .flatten()
                .map(loosen)
                .collect::<Vec<_>>();
            if alts.is_empty() {
                return Value::Object(out);
            }
            if !out.contains_key("properties") {
                // Alternatives are complete on their own.
                out.insert("anyOf".into(), Value::Array(alts));
                return Value::Object(out);
            }
            let required = |v: &Value| -> Vec<String> {
                v.get("required")
                    .and_then(Value::as_array)
                    .map(|r| {
                        r.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let all_required: Vec<String> = alts.iter().flat_map(required).collect();
            let merged = alts
                .iter()
                .map(|alt| {
                    let mine = required(alt);
                    let others: Vec<String> = all_required
                        .iter()
                        .filter(|r| !mine.contains(r))
                        .cloned()
                        .collect();
                    Value::Object(merge(out.clone(), alt, &others))
                })
                .collect();
            let mut keep = Map::new();
            for k in ["description", "title"] {
                if let Some(v) = out.get(k) {
                    keep.insert(k.into(), v.clone());
                }
            }
            keep.insert("anyOf".into(), Value::Array(merged));
            Value::Object(keep)
        }
        Value::Array(items) => Value::Array(items.iter().map(loosen).collect()),
        other => other.clone(),
    }
}

/// Serialize a request body for the wire. Server grammars emit object keys
/// in the order a schema lists them, and `serde_json` sorts keys, so every
/// `properties` map is written with its required keys first, in `required`
/// order: `kind` comes before the body it selects.
pub fn wire_json(value: &Value) -> String {
    let mut out = String::new();
    write_wire(value, None, &mut out);
    out
}

fn write_wire(value: &Value, order: Option<&[Value]>, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = Vec::with_capacity(map.len());
            for r in order.unwrap_or_default() {
                if let Some((k, _)) = r.as_str().and_then(|r| map.get_key_value(r)) {
                    keys.push(k);
                }
            }
            for k in map.keys() {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
            let required = map.get("required").and_then(Value::as_array);
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                let child_order = if k == "properties" {
                    required.map(Vec::as_slice)
                } else {
                    None
                };
                write_wire(&map[k], child_order, out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_wire(v, None, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// `parent` with `alt`'s keywords applied: its properties replace the
/// parent's, its `required` adds to the parent's, and `drop` is removed.
fn merge(mut parent: Map<String, Value>, alt: &Value, drop: &[String]) -> Map<String, Value> {
    let Value::Object(alt) = alt else {
        return parent;
    };
    for (k, v) in alt {
        match (k.as_str(), parent.get_mut(k), v) {
            ("properties", Some(Value::Object(props)), Value::Object(theirs)) => {
                for (name, schema) in theirs {
                    props.insert(name.clone(), schema.clone());
                }
            }
            ("required", Some(Value::Array(req)), Value::Array(theirs)) => {
                for r in theirs {
                    if !req.contains(r) {
                        req.push(r.clone());
                    }
                }
            }
            _ => {
                parent.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(Value::Object(props)) = parent.get_mut("properties") {
        for d in drop {
            props.remove(d);
        }
    }
    parent
}

/// `common.schema.json#/$defs/x`, `#/$defs/x` or `other.schema.json`.
fn resolve(
    raw: &BTreeMap<String, Value>,
    doc: &str,
    reference: &str,
) -> Result<(String, Value), SchemaError> {
    let err = || SchemaError::Ref {
        name: doc.to_string(),
        reference: reference.to_string(),
    };
    let (file, pointer) = reference.split_once('#').unwrap_or((reference, ""));
    let target_doc = if file.is_empty() {
        doc.to_string()
    } else {
        file.strip_suffix(".schema.json")
            .ok_or_else(err)?
            .to_string()
    };
    let document = raw.get(&target_doc).ok_or_else(err)?;
    let target = if pointer.is_empty() {
        document
    } else {
        document.pointer(pointer).ok_or_else(err)?
    };
    Ok((target_doc, target.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_native_annotation_cleanup_preserves_data_names_constants_and_examples() {
        let raw = serde_json::json!({"title":"Schema annotation","description":"Schema explanation",
        "type":"object","additionalProperties":false,"required":["title","description"],
        "properties":{
            "title":{"type":"string","const":"Literal title","description":"Field annotation"},
            "description":{"type":"object","const":{"title":"Data title","description":"Data description"},
                "default":{"title":"Default data","description":"Keep me"},
                "examples":[{"title":"Example data","description":"Keep this too"}]}
        }});
        let schemas = SchemaStore::from_raw(BTreeMap::from([
            ("feature_assurance_findings".into(), raw.clone()),
            ("ordinary".into(), raw.clone()),
        ]))
        .unwrap_or_else(|e| panic!("{e}"));
        let native = schemas
            .server("feature_assurance_findings")
            .unwrap_or_else(|| panic!("schema"));
        assert!(native.get("title").is_none());
        assert!(native.get("description").is_none());
        assert_eq!(native["properties"]["title"]["const"], "Literal title");
        assert!(native["properties"]["title"].get("description").is_none());
        for data in ["const", "default", "examples"] {
            assert_eq!(
                native["properties"]["description"][data], raw["properties"]["description"][data],
                "{data}"
            );
        }
        assert!(
            schemas
                .server("ordinary")
                .is_some_and(|schema| schema.get("title").is_some())
        );
        assert!(
            schemas
                .bundled("feature_assurance_findings")
                .is_some_and(|schema| schema.get("title").is_some())
        );
        assert!(schemas.validate("feature_assurance_findings",&serde_json::json!({
            "title":"Literal title","description":{"title":"Data title","description":"Data description"}
        })).is_some_and(|issues|issues.is_empty()));
    }

    fn store() -> SchemaStore {
        match SchemaStore::builtin() {
            Ok(s) => s,
            Err(e) => panic!("builtin schemas: {e}"),
        }
    }

    #[test]
    fn bundled_schemas_have_no_refs_or_ids() {
        let s = store();
        for name in s.names() {
            let text = s.bundled(name).map(Value::to_string).unwrap_or_default();
            assert!(!text.contains("\"$ref\""), "{name} still has $ref");
            assert!(!text.contains("\"$id\""), "{name} still has $id");
            assert!(!text.contains("\"$schema\""), "{name} still has $schema");
        }
    }

    #[test]
    fn cross_file_refs_are_inlined() {
        let s = store();
        let dispute = s
            .bundled("code_change")
            .and_then(|v| v.pointer("/properties/dispute/properties/spec_ref/pattern"));
        assert!(
            dispute.is_some(),
            "code_change → test_dispute → common inlined"
        );
    }

    #[test]
    fn reports_at_most_ten_issues_with_paths() {
        let s = store();
        let bad = serde_json::json!({
            "questions": (0..20).map(|_| serde_json::json!({"key": "nope"})).collect::<Vec<_>>(),
            "contradictions": [],
            "coverage_view": []
        });
        let issues = s.validate("question_batch", &bad).unwrap_or_default();
        assert_eq!(issues.len(), MAX_ISSUES);
        assert!(
            issues.iter().all(|i| i.path.starts_with("/questions")),
            "{issues:?}"
        );
    }

    #[test]
    fn server_schemas_use_only_complete_any_of_alternatives() {
        let s = store();
        for name in s.names() {
            let text = s.server(name).map(Value::to_string).unwrap_or_default();
            for k in ["\"oneOf\"", "\"allOf\""] {
                assert!(!text.contains(k), "{name} server schema has {k}");
            }
        }
        let item = s
            .server("diagram_set")
            .and_then(|v| v.pointer("/properties/diagrams/items/anyOf/0"))
            .cloned()
            .unwrap_or_default();
        assert_eq!(item["properties"]["kind"]["const"], "graph", "{item}");
        let required = item["required"].as_array().cloned().unwrap_or_default();
        for r in ["name", "kind", "graph"] {
            assert!(required.contains(&Value::from(r)), "{item}");
        }
        assert!(item["properties"].get("wireframe").is_none(), "{item}");
        assert!(item["properties"].get("title").is_some(), "{item}");

        // The server schema accepts what the full schema accepts, and rejects
        // a kind paired with another kind's body.
        let server = s.server("diagram_set").cloned().unwrap_or_default();
        let loose = match jsonschema::validator_for(&server) {
            Ok(v) => v,
            Err(e) => panic!("server schema compiles: {e}"),
        };
        let good = serde_json::json!({
            "diagrams": [{
                "name": "context", "kind": "graph", "title": "Context",
                "graph": {
                    "direction": "LR",
                    "nodes": [{"id": "app", "label": "App", "kind": "system", "tags": ["R-VIS-001"]}],
                    "edges": []
                }
            }],
            "new_questions": [],
            "not_drawn": []
        });
        assert_eq!(s.validate("diagram_set", &good).map(|i| i.len()), Some(0));
        assert!(loose.is_valid(&good));
        let mut bad = good.clone();
        if let Some(d) = bad.pointer_mut("/diagrams/0") {
            let body = d["graph"].take();
            d["wireframe"] = body;
            if let Value::Object(m) = d {
                m.remove("graph");
            }
        }
        assert!(!loose.is_valid(&bad));
    }

    #[test]
    fn wire_json_lists_required_properties_first() {
        let s = store();
        let graph = s
            .server("diagram_set")
            .and_then(|v| v.pointer("/properties/diagrams/items/anyOf/0"))
            .cloned()
            .unwrap_or_default();
        let text = wire_json(&graph);
        let at = |k: &str| text.find(&format!("\"{k}\":")).unwrap_or(usize::MAX);
        assert!(
            at("name") < at("kind") && at("kind") < at("title"),
            "{text}"
        );
        assert!(at("title") < at("graph"), "{text}");
        let back: Value = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(back, graph);
    }

    #[test]
    fn unknown_schema_is_none() {
        assert!(store().validate("nope", &Value::Null).is_none());
    }

    #[test]
    fn builtin_list_matches_assets() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/schemas");
        let mut files: Vec<String> = fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter_map(|n| n.strip_suffix(".schema.json").map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        let builtin: Vec<String> = BUILTIN.iter().map(|(n, _)| n.to_string()).collect();
        assert_eq!(builtin, files, "update BUILTIN when schemas are added");
    }
}
