//! Prompt files (spec/08 README): TOML front matter between `+++` lines, the
//! system prompt, then `=== TASK ===` and the task template. Projects carry
//! their own copies in `.qboot/prompts/`; Settings › Prompts restores defaults.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::assets;
use crate::error::{CoreError, ParseError};
#[cfg(not(unix))]
use crate::fsio::write_atomic;

pub const PROMPTS_DIR: &str = ".qboot/prompts";
const TASK_MARKER: &str = "=== TASK ===";

/// Placeholders a task template may use (spec/08 README).
pub const PLACEHOLDERS: &[&str] = &[
    "layer",
    "layer_code",
    "batch_size",
    "round",
    "max_task_lines",
    "project_name",
    "project_type",
    "story_id",
    "required_diagrams",
    "required_headings",
    "lens",
    "lens_instructions",
    "artifact_kind",
    "attempt",
    "max_attempts",
    "task_id",
    "test_name",
];

/// Slot sources (spec/08 README). `{param}` parts are filled at assembly.
pub const SOURCES: &[&str] = &[
    "interview:decision",
    "intake",
    "conventions",
    "lessons",
    "coverage:{layer}",
    "requirements:upto:{layer}",
    "assumptions:active",
    "questions:open:{layer}",
    "questions:answered:{layer}",
    "round:last:{layer}",
    "round:new:{layer}",
    "docs:approved",
    "docs:{layer}",
    "diagrams:{layer}",
    "diagram_ir:{layer}",
    "diagram_notes:{layer}",
    "categories:{layer}",
    "story:{story_id}",
    "contracts:for:{story_id}",
    "wireframes:{story_id}",
    "review:inputs",
    "review:artifact",
    "review:digest",
    "review:ledger",
    "review:spec_ref",
    "review:disputed_test",
    "review:dispute",
    "tests:frozen",
    "task:{task_id}",
    "task:files:{task_id}",
    "stub:{task_id}",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Truncate {
    Head,
    Tail,
    SummaryLinePerItem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub name: String,
    pub source: String,
    /// 1 = must keep; never truncated.
    #[serde(default = "two")]
    pub priority: u8,
    #[serde(default)]
    pub truncate: Option<Truncate>,
}

fn two() -> u8 {
    2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct FrontMatter {
    role: String,
    #[serde(default)]
    schema: Option<String>,
    #[serde(default)]
    validator: Option<String>,
    #[serde(default = "temperature")]
    temperature: f32,
    #[serde(default = "max_tokens")]
    max_tokens: u32,
    #[serde(default, rename = "slot")]
    slots: Vec<Slot>,
}

fn temperature() -> f32 {
    0.3
}

fn max_tokens() -> u32 {
    3000
}

/// A loaded, validated prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    /// Exact on-disk template version, including an absent project override.
    pub source_version: Option<(String, String)>,
    pub role: String,
    /// Schema name, or `@artifact` (repairer) resolved at call time.
    pub schema: Option<String>,
    pub validator: Option<String>,
    pub temperature: f32,
    pub max_tokens: u32,
    pub slots: Vec<Slot>,
    pub system: String,
    pub task: String,
}

/// `answer-analyst` → `answer-analyst.md`.
pub fn file_name(role: &str) -> String {
    format!("{role}.md")
}

fn source_known(source: &str) -> bool {
    if let Some(rest) = source
        .strip_prefix("file:")
        .or_else(|| source.strip_prefix("glob:"))
    {
        return !rest.trim().is_empty();
    }
    SOURCES.contains(&source)
}

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .map_or(1, |i| u32::try_from(i + 1).unwrap_or(u32::MAX))
}

impl Prompt {
    /// Parse and validate. Unknown placeholders and sources fail fast (spec/08).
    pub fn parse(path: &str, text: &str) -> Result<Prompt, ParseError> {
        let err = |line: u32, m: String| ParseError::new("prompt.invalid", path, line, m);
        let rest = text
            .strip_prefix("+++\n")
            .ok_or_else(|| err(1, "a prompt starts with `+++` and TOML front matter".into()))?;
        let (front, body) = rest
            .split_once("\n+++\n")
            .ok_or_else(|| err(1, "the front matter has no closing `+++` line".into()))?;
        let fm: FrontMatter = toml::from_str(front).map_err(|e| {
            let line = e
                .span()
                .map_or(2, |s| crate::error::line_at(front, s.start) + 1);
            err(line, format!("front matter: {}", e.message().trim()))
        })?;
        let (system, task) = body.split_once(TASK_MARKER).ok_or_else(|| {
            err(
                line_of(text, "+++"),
                format!("missing the `{TASK_MARKER}` line"),
            )
        })?;
        for slot in &fm.slots {
            if !source_known(&slot.source) {
                return Err(err(
                    line_of(text, &slot.source),
                    format!("slot \"{}\": unknown source `{}`", slot.name, slot.source),
                ));
            }
            if slot.priority == 1 && slot.truncate.is_some() {
                return Err(err(
                    line_of(text, &slot.source),
                    format!(
                        "slot \"{}\": priority-1 slots are never truncated",
                        slot.name
                    ),
                ));
            }
        }
        let templates = format!("{system}\n{task}");
        let mut from = 0;
        while let Some(open) = templates[from..].find("{{").map(|i| i + from) {
            let Some(close) = templates[open..].find("}}").map(|i| i + open) else {
                break;
            };
            let name = &templates[open + 2..close];
            if !PLACEHOLDERS.contains(&name) {
                return Err(err(
                    line_of(text, &format!("{{{{{name}}}}}")),
                    format!(
                        "unknown placeholder `{{{{{name}}}}}`; known: {}",
                        PLACEHOLDERS.join(", ")
                    ),
                ));
            }
            from = close + 2;
        }
        Ok(Prompt {
            source_version: None,
            role: fm.role,
            schema: fm.schema,
            validator: fm.validator,
            temperature: fm.temperature,
            max_tokens: fm.max_tokens,
            slots: fm.slots,
            system: system.trim().to_string(),
            task: task.trim().to_string(),
        })
    }

    /// Load a role: the project's copy, else the shipped default.
    pub fn load(root: &Path, role: &str) -> Result<Prompt, CoreError> {
        let name = file_name(role);
        let rel = format!("{PROMPTS_DIR}/{name}");
        match crate::fsio::confined::inspect(root, &rel, 32 * 1024 * 1024)? {
            Some(file) => {
                let text = std::str::from_utf8(&file.bytes)
                    .map_err(|_| CoreError::Refused(format!("prompt {rel} is not UTF-8")))?;
                let mut prompt = Prompt::parse(&rel, text)?;
                prompt.source_version =
                    Some((rel, crate::execution::publication::metadata_token(&file)));
                Ok(prompt)
            }
            None => {
                let text = default_text(role)
                    .ok_or_else(|| CoreError::Refused(format!("no prompt for role `{role}`")))?;
                let mut prompt = Prompt::parse(&format!("assets/prompts/{name}"), text)?;
                prompt.source_version = Some((rel, "absent".into()));
                Ok(prompt)
            }
        }
    }

    /// The task text with placeholders filled.
    pub fn task_text(&self, params: &[(&str, String)]) -> String {
        interpolate(&self.task, params)
    }

    /// System instructions use the same declared parameters as the task. In
    /// particular the review lens instructions must reach the model, not remain
    /// an unresolved `{{lens_instructions}}` token.
    pub fn system_text(&self, params: &[(&str, String)]) -> String {
        interpolate(&self.system, params)
    }

    /// Check the template itself, before interpolation or source reads. Values
    /// and source documents may contain literal braces; they are never scanned.
    pub(crate) fn require_parameters(&self, params: &[(&str, String)]) -> Result<(), CoreError> {
        for (section, template) in [("system", &self.system), ("task", &self.task)] {
            let mut rest = template.as_str();
            while let Some(open) = rest.find("{{") {
                let Some(close) = rest[open..].find("}}").map(|i| i + open) else {
                    return Err(CoreError::Refused(format!(
                        "{} {section} template has an unfinished parameter; this call was not sent",
                        self.role
                    )));
                };
                let key = &rest[open + 2..close];
                if !params.iter().any(|(name, _)| *name == key) {
                    return Err(CoreError::Refused(format!(
                        "{} {section} template needs parameter `{key}`; this call was not sent",
                        self.role
                    )));
                }
                rest = &rest[close + 2..];
            }
        }
        Ok(())
    }

    /// A custom review/repair template cannot omit or truncate required inputs.
    pub(crate) fn require_review_inputs(&mut self) {
        self.require_source("review:inputs", "Required review inputs");
    }

    pub(crate) fn require_review_artifact(&mut self) {
        self.require_source("review:artifact", "Required candidate");
    }

    pub(crate) fn require_repair_context(&mut self) {
        self.require_review_artifact();
        self.require_source("review:digest", "Required repair failures");
        self.require_source("review:ledger", "Required repair history");
    }

    fn require_source(&mut self, source: &str, name: &str) {
        let mut found = false;
        for slot in self.slots.iter_mut().filter(|s| s.source == source) {
            slot.priority = 1;
            slot.truncate = None;
            found = true;
        }
        if !found {
            self.slots.push(Slot {
                name: name.into(),
                source: source.into(),
                priority: 1,
                truncate: None,
            });
        }
    }
}

/// One pass over the template: text supplied as a value is never reinterpreted
/// as another template, regardless of the parameter order.
fn interpolate(template: &str, params: &[(&str, String)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find("}}").map(|i| i + open) else {
            out.push_str(&rest[open..]);
            return out;
        };
        let key = &rest[open + 2..close];
        match params.iter().find(|(k, _)| *k == key) {
            Some((_, value)) => out.push_str(value),
            None => out.push_str(&rest[open..close + 2]),
        }
        rest = &rest[close + 2..];
    }
    out.push_str(rest);
    out
}

pub fn default_text(role: &str) -> Option<&'static str> {
    let name = file_name(role);
    assets::PROMPTS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// A role's prompt in Settings › Prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PromptStatus {
    pub role: String,
    /// The project's copy differs from the shipped default.
    pub customised: bool,
}

/// Every shipped role and whether the project changed it.
pub fn statuses(root: &Path) -> Vec<PromptStatus> {
    assets::PROMPTS
        .iter()
        .map(|(name, _)| {
            let role = name.trim_end_matches(".md");
            PromptStatus {
                role: role.to_string(),
                customised: is_customised(root, role),
            }
        })
        .collect()
}

/// Whether the project's copy differs from the shipped default.
pub fn is_customised(root: &Path, role: &str) -> bool {
    let current =
        crate::fsio::read_project_text(root, &format!("{PROMPTS_DIR}/{}", file_name(role)))
            .ok()
            .flatten();
    current.as_deref() != default_text(role)
}

/// Settings › Prompts › Reset to default (spec/08 README): one role, or all.
pub fn reset(root: &Path, role: Option<&str>) -> Result<Vec<String>, CoreError> {
    let mut done = Vec::new();
    for (name, text) in assets::PROMPTS {
        let r = name.trim_end_matches(".md");
        if role.is_some_and(|wanted| wanted != r) {
            continue;
        }
        #[cfg(unix)]
        crate::fsio::confined::write(
            root,
            &format!("{PROMPTS_DIR}/{name}"),
            text.as_bytes(),
            None,
        )?;
        #[cfg(not(unix))]
        write_atomic(&root.join(PROMPTS_DIR).join(name), text.as_bytes(), None)?;
        done.push(r.to_string());
    }
    if done.is_empty()
        && let Some(r) = role
    {
        return Err(CoreError::Refused(format!(
            "no default prompt for role `{r}`"
        )));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_prompt_parses() {
        for (name, text) in assets::PROMPTS {
            let p = Prompt::parse(name, text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(file_name(&p.role), *name);
            assert!(!p.system.is_empty() && !p.task.is_empty(), "{name}");
        }
    }

    #[test]
    fn interviewer_slots_and_task() {
        let p =
            Prompt::parse("i.md", default_text("interviewer").unwrap_or_default()).expect("parse");
        assert_eq!(p.schema.as_deref(), Some("question_batch"));
        assert_eq!(p.slots[0].name, "Intake");
        assert_eq!(p.slots[0].priority, 1);
        let task = p.task_text(&[("round", "2".into()), ("layer", "vision".into())]);
        assert!(
            task.starts_with("Write round 2 of the vision interview"),
            "{task}"
        );
    }

    #[test]
    fn system_parameters_are_validated_and_values_are_not_nested_templates() {
        let p = Prompt::parse("reviewer.md", default_text("reviewer").unwrap_or_default())
            .expect("parse");
        let system = p.system_text(&[
            ("lens", "prose".into()),
            ("lens_instructions", "Preserve obligations.".into()),
        ]);
        assert!(system.contains("Your lens: prose.\nPreserve obligations."));
        assert!(!system.contains("{{lens"));
        let bad = "+++\nrole = \"x\"\n+++\nUse {{unknown}}\n=== TASK ===\nt\n";
        assert!(Prompt::parse("x.md", bad).is_err());
        assert_eq!(
            interpolate(
                "{{layer}} {{round}}",
                &[("layer", "{{round}}".into()), ("round", "2".into())]
            ),
            "{{round}} 2"
        );
    }

    #[test]
    fn bad_prompts_fail_fast_with_lines() {
        let bad = "+++\nrole = \"x\"\n[[slot]]\nname = \"A\"\nsource = \"weather\"\n+++\nsys\n=== TASK ===\nt\n";
        let e = Prompt::parse("x.md", bad).expect_err("source");
        assert_eq!((e.line, e.code.as_str()), (5, "prompt.invalid"));
        let bad = "+++\nrole = \"x\"\n+++\nsys\n=== TASK ===\nDo {{nonsense}}\n";
        let e = Prompt::parse("x.md", bad).expect_err("placeholder");
        assert!(
            e.message.contains("unknown placeholder `{{nonsense}}`"),
            "{}",
            e.message
        );
        assert_eq!(e.line, 6);
        let e = Prompt::parse("x.md", "+++\nrole = \"x\"\n+++\nno marker\n").expect_err("marker");
        assert!(e.message.contains("=== TASK ==="));
    }

    #[test]
    fn project_copy_wins_and_reset_restores() {
        let dir = tempfile::tempdir().expect("tempdir");
        let custom = default_text("interviewer")
            .unwrap_or_default()
            .replace("senior business analyst", "terse analyst");
        std::fs::create_dir_all(dir.path().join(PROMPTS_DIR)).expect("mkdir");
        std::fs::write(dir.path().join(PROMPTS_DIR).join("interviewer.md"), &custom)
            .expect("write");
        assert!(
            Prompt::load(dir.path(), "interviewer")
                .expect("load")
                .system
                .contains("terse analyst")
        );
        assert!(is_customised(dir.path(), "interviewer"));
        assert_eq!(
            reset(dir.path(), Some("interviewer")).expect("reset"),
            vec!["interviewer"]
        );
        assert!(!is_customised(dir.path(), "interviewer"));
        assert!(reset(dir.path(), Some("nobody")).is_err());
    }
}
