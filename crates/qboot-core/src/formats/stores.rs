//! Machine-owned TOML stores (spec/04 §4–8). qboot writes them; keys it does not
//! know are kept (`extra`) so a newer qboot's fields survive an older one.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::ParseError;

pub type Extra = toml::Table;

fn is_empty(s: &str) -> bool {
    s.is_empty()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub layer: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub story: String,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub priority: u32,
    pub text: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub proposed_default: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub blocks: Vec<String>,
    #[serde(default)]
    pub mandatory: bool,
    #[serde(default = "origin_interview")]
    pub origin: String,
    #[serde(default = "status_open")]
    pub status: String,
    #[serde(default)]
    pub answer_ref: String,
    #[serde(flatten)]
    pub extra: Extra,
}

fn origin_interview() -> String {
    "interview".into()
}

fn status_open() -> String {
    "open".into()
}

pub const QUESTION_STATUSES: &[&str] = &["open", "answered", "defaulted", "skipped", "withdrawn"];
pub const QUESTION_ORIGINS: &[&str] =
    &["interview", "contradiction", "playback", "review", "refine"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Requirement {
    pub id: String,
    pub layer: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub story: String,
    pub text: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default = "status_active")]
    pub status: String,
    #[serde(default)]
    pub superseded_by: String,
    #[serde(default)]
    pub created: String,
    #[serde(flatten)]
    pub extra: Extra,
}

fn status_active() -> String {
    "active".into()
}

pub const REQUIREMENT_STATUSES: &[&str] = &["active", "superseded"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assumption {
    pub id: String,
    pub layer: String,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub story: String,
    pub text: String,
    #[serde(default)]
    pub source: String,
    #[serde(default = "kind_default")]
    pub kind: String,
    #[serde(default = "status_active")]
    pub status: String,
    #[serde(flatten)]
    pub extra: Extra,
}

fn kind_default() -> String {
    "default".into()
}

pub const ASSUMPTION_KINDS: &[&str] = &["default", "skipped", "intake-default", "review"];
pub const ASSUMPTION_STATUSES: &[&str] = &["active", "confirmed", "retired"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Questions {
    #[serde(default, rename = "question")]
    pub items: Vec<Question>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Requirements {
    #[serde(default, rename = "requirement")]
    pub items: Vec<Requirement>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Assumptions {
    #[serde(default, rename = "assumption")]
    pub items: Vec<Assumption>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    #[serde(default = "status_unknown")]
    pub status: String,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub asked: Vec<String>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn status_unknown() -> String {
    "unknown".into()
}

pub const CATEGORY_STATUSES: &[&str] = &["unknown", "assumed", "confirmed"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coverage {
    pub layer: String,
    #[serde(default)]
    pub round: u32,
    #[serde(default)]
    pub stop_rule_met: bool,
    #[serde(default, rename = "category")]
    pub categories: Vec<Category>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub element: String,
    pub text: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub resolved_in_version: u32,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    #[serde(default, rename = "note")]
    pub items: Vec<Note>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// Parse a store, reporting TOML and value errors with file:line.
pub fn parse<T: DeserializeOwned + Checked>(path: &str, text: &str) -> Result<T, ParseError> {
    let value: T = toml::from_str(text).map_err(|e| ParseError::from_toml(path, text, &e))?;
    value.check(path, text)?;
    Ok(value)
}

/// Canonical serialisation, used for every write.
pub fn write<T: Serialize>(value: &T) -> String {
    toml::to_string(value).unwrap_or_default()
}

/// Value checks beyond the TOML shape (enumerations, duplicate IDs).
pub trait Checked {
    fn check(&self, path: &str, text: &str) -> Result<(), ParseError>;
}

/// Line of the `id = "<id>"` (or other key = value) occurrence, for errors.
fn line_of(text: &str, key: &str, value: &str) -> u32 {
    let needle_a = format!("{key} = \"{value}\"");
    let needle_b = format!("{key}=\"{value}\"");
    text.lines()
        .position(|l| {
            let l = l.trim();
            l.starts_with(&needle_a) || l.starts_with(&needle_b)
        })
        .map_or(1, |i| u32::try_from(i + 1).unwrap_or(u32::MAX))
}

fn check_enum(
    path: &str,
    text: &str,
    id: &str,
    key: &str,
    value: &str,
    allowed: &[&str],
) -> Result<(), ParseError> {
    if allowed.contains(&value) {
        return Ok(());
    }
    let id_line = line_of(text, "id", id);
    // The bad value is on a later line of the same entry.
    let line = text
        .lines()
        .enumerate()
        .skip(id_line.saturating_sub(1) as usize)
        .find(|(_, l)| l.trim_start().starts_with(key) && l.contains(value))
        .map_or(id_line, |(i, _)| u32::try_from(i + 1).unwrap_or(u32::MAX));
    Err(ParseError::new(
        "store.parse.value",
        path,
        line,
        format!(
            "{id}: {key} = \"{value}\" is not one of {}",
            allowed.join(", ")
        ),
    ))
}

fn check_unique<'a>(
    path: &str,
    text: &str,
    ids: impl Iterator<Item = &'a str>,
) -> Result<(), ParseError> {
    let mut seen = std::collections::BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            let line = text
                .lines()
                .enumerate()
                .filter(|(_, l)| l.trim() == format!("id = \"{id}\""))
                .nth(1)
                .map_or(1, |(i, _)| u32::try_from(i + 1).unwrap_or(u32::MAX));
            return Err(ParseError::new(
                "store.parse.duplicate_id",
                path,
                line,
                format!("{id} appears twice"),
            ));
        }
    }
    Ok(())
}

impl Checked for Questions {
    fn check(&self, path: &str, text: &str) -> Result<(), ParseError> {
        check_unique(path, text, self.items.iter().map(|q| q.id.as_str()))?;
        for q in &self.items {
            check_enum(path, text, &q.id, "status", &q.status, QUESTION_STATUSES)?;
            check_enum(path, text, &q.id, "origin", &q.origin, QUESTION_ORIGINS)?;
        }
        Ok(())
    }
}

impl Checked for Requirements {
    fn check(&self, path: &str, text: &str) -> Result<(), ParseError> {
        check_unique(path, text, self.items.iter().map(|r| r.id.as_str()))?;
        for r in &self.items {
            check_enum(path, text, &r.id, "status", &r.status, REQUIREMENT_STATUSES)?;
        }
        Ok(())
    }
}

impl Checked for Assumptions {
    fn check(&self, path: &str, text: &str) -> Result<(), ParseError> {
        check_unique(path, text, self.items.iter().map(|a| a.id.as_str()))?;
        for a in &self.items {
            check_enum(path, text, &a.id, "kind", &a.kind, ASSUMPTION_KINDS)?;
            check_enum(path, text, &a.id, "status", &a.status, ASSUMPTION_STATUSES)?;
        }
        Ok(())
    }
}

impl Checked for Coverage {
    fn check(&self, path: &str, text: &str) -> Result<(), ParseError> {
        for c in &self.categories {
            if !CATEGORY_STATUSES.contains(&c.status.as_str()) {
                let line = line_of(text, "name", &c.name);
                return Err(ParseError::new(
                    "store.parse.value",
                    path,
                    line,
                    format!(
                        "category \"{}\": status = \"{}\" is not one of {}",
                        c.name,
                        c.status,
                        CATEGORY_STATUSES.join(", ")
                    ),
                ));
            }
        }
        Ok(())
    }
}

impl Checked for Notes {
    fn check(&self, _: &str, _: &str) -> Result<(), ParseError> {
        Ok(())
    }
}

/// Entries of a store as JSON objects with their IDs, for hashing (spec/03 §8).
pub trait Entries {
    /// `(id, layer code, entry as JSON)`.
    fn entries(&self) -> Vec<(String, String, serde_json::Value)>;
}

fn layer_code(layer: &str) -> String {
    match layer {
        "vision" => "VIS",
        "architecture" => "ARC",
        "contracts" => "CON",
        "backlog" => "BLG",
        "story" => "STY",
        other => other,
    }
    .to_string()
}

macro_rules! entries {
    ($t:ty) => {
        impl Entries for $t {
            fn entries(&self) -> Vec<(String, String, serde_json::Value)> {
                self.items
                    .iter()
                    .map(|e| {
                        (
                            e.id.clone(),
                            layer_code(&e.layer),
                            serde_json::to_value(e).unwrap_or_default(),
                        )
                    })
                    .collect()
            }
        }
    };
}

entries!(Questions);
entries!(Requirements);
entries!(Assumptions);

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const REQS: &str = r#"[[requirement]]
id = "R-VIS-012"
layer = "vision"
text = "The first release succeeds when 3 pilot users complete an end-to-end run unaided."
sources = ["Q-VIS-007"]
status = "active"
superseded_by = ""
created = "2026-10-26T09:31:44Z"
reviewer_note = "kept by older qboot"
"#;

    #[test]
    fn requirements_round_trip_and_keep_unknown_keys() {
        let r: Requirements = parse("docs/requirements.toml", REQS).expect("parse");
        assert_eq!(r.items[0].sources, vec!["Q-VIS-007"]);
        assert_eq!(
            r.items[0]
                .extra
                .get("reviewer_note")
                .and_then(|v| v.as_str()),
            Some("kept by older qboot")
        );
        let written = write(&r);
        assert_eq!(written, REQS, "canonical form is stable");
        let again: Requirements = parse("x", &written).expect("reparse");
        assert_eq!(again, r);
    }

    #[test]
    fn every_store_round_trips() {
        let q: Questions = parse(
            "q",
            "[[question]]\nid = \"Q-VIS-007\"\nlayer = \"vision\"\nround = 2\ncategory = \"success measures\"\npriority = 1\ntext = \"How?\"\nwhy = \"w\"\nproposed_default = \"d\"\noptions = [\"a\", \"b\"]\nblocks = [\"vision:success measures\"]\nmandatory = false\norigin = \"interview\"\nstatus = \"answered\"\nanswer_ref = \"docs/interview/vision/round-02.md#Q-VIS-007\"\n",
        )
        .expect("q");
        assert_eq!(parse::<Questions>("q", &write(&q)).expect("q2"), q);
        let a: Assumptions = parse(
            "a",
            "[[assumption]]\nid = \"A-INTAKE-I6\"\nlayer = \"vision\"\ntext = \"t\"\nsource = \"intake:I6\"\nkind = \"intake-default\"\nstatus = \"active\"\n",
        )
        .expect("a");
        assert_eq!(parse::<Assumptions>("a", &write(&a)).expect("a2"), a);
        let c: Coverage = parse(
            "c",
            "layer = \"vision\"\nround = 2\nstop_rule_met = false\n\n[[category]]\nname = \"top risks\"\nstatus = \"unknown\"\nevidence = []\nopen_questions = [\"Q-VIS-009\"]\n",
        )
        .expect("c");
        assert_eq!(parse::<Coverage>("c", &write(&c)).expect("c2"), c);
        let n: Notes = parse(
            "n",
            "[[note]]\nelement = \"edge:export-store\"\ntext = \"wrong way\"\ncreated = \"2026-10-26T10:02:11Z\"\nresolved_in_version = 0\n",
        )
        .expect("n");
        assert_eq!(parse::<Notes>("n", &write(&n)).expect("n2"), n);
    }

    #[test]
    fn errors_have_lines() {
        let e = parse::<Requirements>("r.toml", "[[requirement]]\nid = \"R-VIS-001\"\nlayer = 3\n")
            .expect_err("type");
        assert_eq!((e.line, e.code.as_str()), (3, "store.parse.toml"));
        let e = parse::<Requirements>(
            "r.toml",
            "[[requirement]]\nid = \"R-VIS-001\"\nlayer = \"vision\"\ntext = \"t\"\nstatus = \"done\"\n",
        )
        .expect_err("enum");
        assert_eq!((e.line, e.code.as_str()), (5, "store.parse.value"));
        assert!(e.message.contains("active, superseded"), "{}", e.message);
        let e = parse::<Requirements>(
            "r.toml",
            "[[requirement]]\nid = \"R-VIS-001\"\nlayer = \"vision\"\ntext = \"t\"\n\n[[requirement]]\nid = \"R-VIS-001\"\nlayer = \"vision\"\ntext = \"u\"\n",
        )
        .expect_err("dup");
        assert_eq!((e.line, e.code.as_str()), (7, "store.parse.duplicate_id"));
    }
}
