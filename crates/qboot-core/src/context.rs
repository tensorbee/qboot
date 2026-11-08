//! The context assembler (spec/02 §6): a role's slots rendered from project
//! files, optional slots truncated to fit the budget, and calls over budget
//! refused before anything is sent.

use serde::{Deserialize, Serialize};
pub(crate) mod observation;
use observation::Reader;

use crate::error::CoreError;
use crate::formats::round::RoundFile;
use crate::interview;
use crate::project::Project;
use crate::prompts::{Prompt, Slot, Truncate};
use crate::snapshot::{Layer, LayerState};
use crate::state::layer_key;

pub const NONE: &str = "(none)";

/// The fixed category list of a layer (spec/06 G3), plus security, privacy and
/// audit when the intake names sensitive data.
pub fn categories(project: &Project, scope: &str) -> Vec<String> {
    let base: &[&str] = match scope {
        "vision" => &[
            "actors",
            "goals",
            "non-goals",
            "success measures",
            "external systems",
            "constraints",
            "top risks",
        ],
        "architecture" => &[
            "containers",
            "data stores",
            "communication",
            "deployment",
            "trust boundaries",
            "failure and recovery",
            "observability",
            "performance targets",
        ],
        "contracts" => &[
            "entities and fields",
            "ownership",
            "lifecycles",
            "module apis",
            "error model",
            "validation rules",
            "persistence schema",
            "external api shapes",
        ],
        "backlog" => &[
            "epics",
            "story list",
            "priorities",
            "dependencies",
            "walking skeleton",
            "acceptance criteria",
        ],
        _ => &[
            "inputs and validation",
            "outputs",
            "error and empty states",
            "permissions",
            "edge cases",
        ],
    };
    let mut out: Vec<String> = base.iter().map(|s| (*s).to_string()).collect();
    let sensitive = project
        .intake
        .get("sensitive_data")
        .and_then(|v| v.as_str())
        .unwrap_or("none");
    if sensitive != "none" && !scope.starts_with("story") {
        out.extend(["security", "privacy", "audit"].map(String::from));
    }
    out
}

/// What a review-role call is about (spec/08 `review:*` sources).
#[derive(Debug, Clone, Default)]
pub struct ReviewSlots {
    /// The author role's priority-1 slots, already rendered.
    pub inputs: String,
    pub artifact: String,
    pub digest: String,
    pub ledger: String,
}

/// Values for `{param}` in sources and `{{param}}` in the task.
#[derive(Debug, Clone, Default)]
pub struct Params {
    pub values: Vec<(&'static str, String)>,
}

impl Params {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Common project facts are available to every author/reviewer/repair role.
    /// Stage-specific parameters still have to be supplied by their owner.
    pub(crate) fn with_project(mut self, project: &Project) -> Self {
        for (name, value) in [
            ("project_name", project.name.as_str()),
            (
                "project_type",
                project
                    .intake
                    .get("project_type")
                    .and_then(toml::Value::as_str)
                    .unwrap_or("unspecified project type"),
            ),
        ] {
            if self.get(name).is_none() {
                self.values.push((name, value.to_string()));
            }
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SlotUsage {
    pub name: String,
    pub priority: u8,
    pub tokens: u32,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assembled {
    pub system: String,
    pub user: String,
    pub slots: Vec<SlotUsage>,
    /// System + user, estimated.
    pub tokens: u32,
    pub budget: u32,
    pub metadata_inputs: std::collections::BTreeMap<String, String>,
}

fn tokens(text: &str) -> u32 {
    qboot_model::tokens::estimate(text).tokens
}

fn read(project: &Reader<'_>, rel: &str) -> Option<String> {
    project.read(rel)
}

fn lines_or_none(lines: Vec<String>) -> String {
    if lines.is_empty() {
        NONE.to_string()
    } else {
        lines.join("\n")
    }
}

fn layer_from(scope: &str) -> Option<Layer> {
    Layer::ALL.into_iter().find(|&l| layer_key(l) == scope)
}

/// Render one source. `Ok(None)` = a `file:`/`glob:` source with nothing.
fn render(
    project: &Reader<'_>,
    source: &str,
    params: &Params,
    review: Option<&ReviewSlots>,
) -> Result<Option<String>, CoreError> {
    let scope = params.get("layer").unwrap_or("vision");
    let filled = source
        .replace("{layer}", scope)
        .replace("{story_id}", params.get("story_id").unwrap_or(""))
        .replace("{task_id}", params.get("task_id").unwrap_or(""));
    if let Some(rel) = filled.strip_prefix("file:") {
        return Ok(project.read(rel.trim()));
    }
    if let Some(pattern) = filled.strip_prefix("glob:") {
        let pattern = pattern.trim();
        project.population(Some(pattern))?;
        let (dir, suffix) = pattern.rsplit_once('*').unwrap_or((pattern, ""));
        let mut parts = Vec::new();
        for f in project
            .files
            .iter()
            .filter(|f| f.starts_with(dir) && f.ends_with(suffix))
        {
            if let Some(t) = project.read(f) {
                parts.push(format!("### {f}\n{t}"));
            }
        }
        return Ok((!parts.is_empty()).then(|| parts.join("\n\n")));
    }
    let text = match filled.as_str() {
        "intake" => read(project, "docs/intake.md").unwrap_or_else(|| NONE.into()),
        "conventions" => read(project, "CONVENTIONS.md").unwrap_or_else(|| NONE.into()),
        "files:existing" => lines_or_none(project.existing_files()?),
        "lessons" => read(project, "lessons.md").unwrap_or_else(|| NONE.into()),
        "assumptions:active" => lines_or_none(
            project
                .assumptions
                .items
                .iter()
                .filter(|a| {
                    a.status == "active"
                        && (a.layer != "story"
                            || crate::planning::in_scope(&a.layer, &a.story, scope))
                })
                .map(|a| format!("{} — {}", a.id, a.text))
                .collect(),
        ),
        "interview:decision" => {
            return Err(CoreError::Refused(
                "interview:decision requires the enabled Vision decision-packet preparation path; no model call was sent".into(),
            ));
        }
        "review:inputs" => review.map_or_else(|| NONE.into(), |r| r.inputs.clone()),
        "review:artifact" => review.map_or_else(|| NONE.into(), |r| r.artifact.clone()),
        "review:digest" => review.map_or_else(|| NONE.into(), |r| r.digest.clone()),
        "review:ledger" => review.map_or_else(|| NONE.into(), |r| r.ledger.clone()),
        "tests:frozen" => {
            let id = params.get("task_id").or_else(|| {
                scope
                    .strip_prefix("code:")
                    .and_then(|s| s.split(':').next())
            });
            id.map_or_else(
                || NONE.into(),
                |id| {
                    let state = crate::code_loop::load(project, id);
                    lines_or_none(
                        state
                            .frozen_hashes
                            .keys()
                            .filter_map(|path| {
                                read(project, path)
                                    .map(|text| format!("### {path} (frozen, read-only)\n{text}"))
                            })
                            .collect(),
                    )
                },
            )
        }
        s if s.starts_with("task:files:") => {
            let id = s.trim_start_matches("task:files:");
            let task = crate::sprint0::task(project, id)
                .or_else(|| crate::planning::TaskDoc::read(project, id));
            let mut parts = Vec::new();
            if let Some(task) = task {
                for path in &task.files {
                    let path = path.strip_prefix("new:").unwrap_or(path);
                    if crate::code_loop::test_file(path) {
                        continue;
                    }
                    // Witness the whole source; an approved literal scope is
                    // a selection boundary, never normative-text truncation.
                    if let Some(full) = read(project, path) {
                        let selected = crate::code_loop::exact::context(project, &task, path)
                            .map_err(CoreError::Refused)?;
                        parts.push(selected.unwrap_or_else(|| format!("### {path}\n{full}")));
                    }
                }
            }
            lines_or_none(parts)
        }
        s if s.starts_with("task:") => {
            let id = s.trim_start_matches("task:");
            crate::sprint0::task(project, id)
                .or_else(|| crate::planning::TaskDoc::read(project, id))
                .map_or_else(|| NONE.into(), |task| task.text)
        }
        s if s.starts_with("stub:") => {
            let id = s.trim_start_matches("stub:");
            crate::sprint0::task(project, id)
                .or_else(|| crate::planning::TaskDoc::read(project, id))
                .and_then(|task| crate::code_loop::stub(&task).ok())
                .map_or_else(
                    || NONE.into(),
                    |file| format!("### {}\n{}", file.path, file.content),
                )
        }
        s if s.starts_with("coverage:") => match interview::coverage_for(project, scope) {
            Some(c) => lines_or_none(
                c.categories
                    .iter()
                    .map(|k| {
                        let ev = if k.evidence.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", k.evidence.join(", "))
                        };
                        format!("- {}: {}{ev}", k.name, k.status)
                    })
                    .collect(),
            ),
            None => NONE.into(),
        },
        s if s.starts_with("categories:") => categories(project, scope).join("\n"),
        s if s.starts_with("requirements:upto:") => {
            let upto = layer_from(scope).map_or(usize::MAX, Layer::index);
            let approved_or_this = |layer: &str| {
                layer == scope
                    || (crate::planning::scope_story(scope).is_some() && layer == "backlog")
                    || layer_from(layer).is_some_and(|l| {
                        l.index() < upto && project.layer_state(l) == LayerState::Approved
                    })
            };
            lines_or_none(
                project
                    .requirements
                    .items
                    .iter()
                    .filter(|r| {
                        r.status == "active"
                            && (crate::planning::in_scope(&r.layer, &r.story, scope)
                                || (r.layer != "story" && approved_or_this(&r.layer)))
                    })
                    .map(|r| format!("{} — {}", r.id, r.text))
                    .collect(),
            )
        }
        s if s.starts_with("questions:open:") => lines_or_none(
            project
                .questions
                .items
                .iter()
                .filter(|q| {
                    crate::planning::in_scope(&q.layer, &q.story, scope) && q.status == "open"
                })
                .map(|q| format!("{} [{}] {}", q.id, q.category, q.text))
                .collect(),
        ),
        s if s.starts_with("questions:answered:") => {
            let answers = interview::answers(project, scope);
            let items: Vec<String> = project
                .questions
                .items
                .iter()
                .filter(|q| {
                    crate::planning::in_scope(&q.layer, &q.story, scope)
                        && q.status != "open"
                        && q.status != "withdrawn"
                })
                .map(|q| {
                    let a = answers
                        .get(&q.id)
                        .map_or_else(|| q.status.clone(), |t| t.replace('\n', " "));
                    format!("{} [{}] {}\nAnswer: {a}", q.id, q.category, q.text)
                })
                .collect();
            if items.is_empty() {
                NONE.into()
            } else {
                items.join("\n\n")
            }
        }
        s if s.starts_with("round:new:") => render_new(project, scope),
        s if s.starts_with("round:last:") => match interview::last_round(project, scope) {
            Some((_, round)) => render_round(
                project,
                scope,
                &round,
                interview::adhoc(project, scope).as_ref(),
            ),
            None => NONE.into(),
        },
        s if s.starts_with("diagram_ir:") => layer_from(scope)
            .and_then(|l| crate::playback::ir_slot(project, l))
            .unwrap_or_else(|| NONE.into()),
        s if s.starts_with("diagrams:") => layer_from(scope)
            .and_then(|l| crate::playback::text_slot(project, l))
            .unwrap_or_else(|| NONE.into()),
        s if s.starts_with("diagram_notes:") => layer_from(scope)
            .and_then(|l| crate::playback::notes_slot(project, l))
            .unwrap_or_else(|| NONE.into()),
        "docs:approved" => {
            let docs: Vec<String> = Layer::ALL
                .into_iter()
                .filter(|&l| project.layer_state(l) == LayerState::Approved)
                .filter_map(|l| layer_doc(project, l))
                .collect();
            if docs.is_empty() {
                NONE.into()
            } else {
                docs.join("\n\n")
            }
        }
        s if s.starts_with("contracts:for:") => {
            contracts_for(project, s.trim_start_matches("contracts:for:"))
                .unwrap_or_else(|| NONE.into())
        }
        s if s.starts_with("docs:") => layer_from(scope)
            .and_then(|l| layer_doc(project, l))
            .unwrap_or_else(|| NONE.into()),
        s if s.starts_with("story:") => {
            story_context(project, s.trim_start_matches("story:")).unwrap_or_else(|| NONE.into())
        }
        s if s.starts_with("wireframes:") => {
            let ds = crate::playback::diagrams_in(
                project,
                &crate::planning::wireframe_dir(s.trim_start_matches("wireframes:")),
            );
            if ds.is_empty() {
                NONE.into()
            } else {
                serde_json::to_string(&ds).unwrap_or_else(|_| NONE.into())
            }
        }
        // Sources of later milestones' roles (diagrams, stories, tasks, code
        // loop) have nothing to show yet.
        _ => NONE.into(),
    };
    Ok(Some(text))
}

/// Story work sees its own refined decisions as well as the editable story.
/// The appendix is context only; it never overwrites human-owned Markdown.
fn story_context(project: &Reader<'_>, id: &str) -> Option<String> {
    if id == "sprint0" {
        let mut parts = vec![format!(
            "## Architecture containers\n{}",
            crate::planning::section(&read(project, "docs/architecture.md")?, "Containers")
        )];
        for story in project
            .backlog
            .stories
            .iter()
            .filter(|s| s.walking_skeleton)
        {
            if let Some(text) = story_context(project, &story.id) {
                parts.push(text);
            }
        }
        return Some(parts.join("\n\n"));
    }
    let text = read(project, &crate::planning::story_path(id))?;
    let scope = crate::planning::story_scope(id);
    let referenced: std::collections::BTreeSet<_> =
        crate::planning::tags(&text).into_iter().collect();
    let requirements = project
        .requirements
        .items
        .iter()
        .filter(|r| {
            r.status == "active"
                && (crate::planning::in_scope(&r.layer, &r.story, &scope)
                    || referenced.contains(&r.id))
        })
        .map(|r| format!("- {} — {}", r.id, r.text));
    let assumptions = project
        .assumptions
        .items
        .iter()
        .filter(|a| {
            a.status == "active"
                && (crate::planning::in_scope(&a.layer, &a.story, &scope)
                    || referenced.contains(&a.id))
        })
        .map(|a| format!("- {} — {}", a.id, a.text));
    let decisions: Vec<_> = requirements.chain(assumptions).collect();
    let answers = interview::answers(project, &scope);
    let answered: Vec<_> = project
        .questions
        .items
        .iter()
        .filter(|q| {
            crate::planning::in_scope(&q.layer, &q.story, &scope)
                && matches!(q.status.as_str(), "answered" | "defaulted" | "skipped")
        })
        .map(|q| {
            format!(
                "- {} {}\n  Answer: {}",
                q.id,
                q.text,
                answers.get(&q.id).map_or(q.status.as_str(), String::as_str)
            )
        })
        .collect();
    Some(format!(
        "{text}\n### Referenced requirements and story decisions\n{}\n\n### Story interview decisions\n{}",
        lines_or_none(decisions),
        lines_or_none(answered)
    ))
}

/// Every document of a layer (architecture with its ADRs, contracts with the
/// glossary), each under its path.
fn layer_doc(project: &Reader<'_>, layer: Layer) -> Option<String> {
    let docs: Vec<String> = crate::gates::layer_documents(project, layer)
        .iter()
        .filter_map(|rel| read(project, rel).map(|t| format!("### {rel}\n{t}")))
        .collect();
    (!docs.is_empty()).then(|| docs.join("\n\n"))
}

/// `contracts:for:{story_id}`: the contract documents citing an ID the story
/// cites, and the IR of the contracts layer's state diagrams that cite them
/// too (so tests can name `transition:<diagram>/<id>`). Stories arrive in
/// M10; until a story file exists this is `(none)`.
fn contracts_for(project: &Reader<'_>, story_id: &str) -> Option<String> {
    if story_id == "sprint0" {
        let parts: Vec<_> = crate::gates::layer_documents(project, Layer::Contracts)
            .iter()
            .filter(|p| p.starts_with("docs/contracts/"))
            .filter_map(|path| read(project, path).map(|text| (path, text)))
            .filter(|(_, text)| {
                text.lines().next().is_some_and(|line| {
                    line.contains("form=module") || line.contains("form=\"module\"")
                })
            })
            .map(|(path, text)| format!("### {path}\n{text}"))
            .collect();
        return Some(lines_or_none(parts));
    }
    let story = read(project, &format!("backlog/stories/{story_id}.md"))?;
    let ids: std::collections::BTreeSet<String> = crate::formats::trace::id_references(&story)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let cites = |text: &str| {
        crate::formats::trace::id_references(text)
            .iter()
            .any(|(id, _)| ids.contains(id))
    };
    let mut parts: Vec<String> = crate::gates::layer_documents(project, Layer::Contracts)
        .iter()
        .filter(|rel| rel.starts_with("docs/contracts/"))
        .filter_map(|rel| read(project, rel).map(|t| (rel.clone(), t)))
        .filter(|(_, t)| cites(t))
        .map(|(rel, t)| format!("### {rel}\n{t}"))
        .collect();
    for e in crate::playback::diagrams(project, Layer::Contracts) {
        let ir = serde_json::to_string(&e.diagram).unwrap_or_default();
        if e.diagram.kind == qboot_diagram::Kind::State && cites(&ir) {
            parts.push(format!("### state diagram {}\n{ir}", e.diagram.name));
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// The questions still waiting for analysis (open in `questions.toml`), from
/// the last round and `adhoc.md`, with their answers: after `Reopen`, only the
/// new answers, so earlier ones are not analysed twice.
fn render_new(project: &Project, scope: &str) -> String {
    let round = interview::last_round(project, scope).map(|(_, r)| r);
    let adhoc = interview::adhoc(project, scope);
    render_round_files(
        project,
        scope,
        round.as_ref().into_iter().chain(adhoc.as_ref()),
        true,
    )
}

/// A round's questions with their answers, for the model.
pub fn render_round(
    project: &Project,
    scope: &str,
    round: &RoundFile,
    adhoc: Option<&RoundFile>,
) -> String {
    render_round_files(project, scope, std::iter::once(round).chain(adhoc), false)
}

fn render_round_files<'a>(
    project: &Project,
    scope: &str,
    rounds: impl Iterator<Item = &'a RoundFile>,
    only_open: bool,
) -> String {
    let mut out = Vec::new();
    for r in rounds {
        let path = if r.number == 0 {
            interview::adhoc_path(scope)
        } else {
            interview::round_path(scope, r.number)
        };
        for q in &r.questions {
            if !interview::owns_question(project, scope, &path, r, &q.id)
                || (only_open
                    && !project
                        .questions
                        .items
                        .iter()
                        .any(|row| row.id == q.id && row.status == "open"))
            {
                continue;
            }
            let answer = r
                .answer(&q.id)
                .map(|a| a.content.trim().to_string())
                .filter(|a| !a.is_empty())
                .unwrap_or_else(|| "(unanswered)".into());
            out.push(format!(
                "### {} ({})\n{}\nAnswer: {answer}",
                q.id,
                q.category,
                q.body.trim()
            ));
        }
    }
    if out.is_empty() {
        NONE.into()
    } else {
        out.join("\n\n")
    }
}

fn truncate(text: &str, how: Truncate, target_tokens: u32) -> String {
    let lines: Vec<&str> = text.lines().collect();
    match how {
        Truncate::SummaryLinePerItem => text
            .split("\n\n")
            .filter_map(|item| item.lines().next())
            .collect::<Vec<_>>()
            .join("\n"),
        Truncate::Head | Truncate::Tail => {
            let mut kept: Vec<&str> = Vec::new();
            let mut used = 0;
            let iter: Box<dyn Iterator<Item = &&str>> = if how == Truncate::Head {
                Box::new(lines.iter())
            } else {
                Box::new(lines.iter().rev())
            };
            for l in iter {
                let t = tokens(l) + 1;
                if used + t > target_tokens {
                    break;
                }
                used += t;
                kept.push(l);
            }
            if how == Truncate::Tail {
                kept.reverse();
            }
            let note = format!("(… {} of {} lines kept)", kept.len(), lines.len());
            if how == Truncate::Head {
                format!("{}\n{note}", kept.join("\n"))
            } else {
                format!("{note}\n{}", kept.join("\n"))
            }
        }
    }
}

fn user_message(parts: &[(Slot, String)], task: &str) -> String {
    let mut out = String::from("# Context\n");
    for (slot, content) in parts {
        out.push_str(&format!("\n## {}\n{}\n", slot.name, content.trim_end()));
    }
    out.push_str(&format!("\n# Task\n{task}\n"));
    out
}

/// Assemble `prompt`'s call. `budget` = `floor(context × ratio) − max_tokens`.
pub fn assemble(
    project: &Project,
    prompt: &Prompt,
    params: &Params,
    review: Option<&ReviewSlots>,
    budget: u32,
) -> Result<Assembled, CoreError> {
    let reader = Reader::new(project);
    reader.template(prompt);
    let project = &reader;
    let values = params
        .values
        .iter()
        .map(|(k, v)| (*k, v.clone()))
        .collect::<Vec<_>>();
    prompt.require_parameters(&values)?;
    let task = prompt.task_text(&values);
    let system = prompt.system_text(&values);
    let mut parts: Vec<(Slot, String, bool)> = Vec::new();
    for slot in &prompt.slots {
        match render(project, &slot.source, params, review)? {
            Some(text) => parts.push((slot.clone(), text, false)),
            None if slot.priority == 1 => {
                return Err(CoreError::Refused(format!(
                    "slot \"{}\": {} has no content and is required",
                    slot.name, slot.source
                )));
            }
            None => {}
        }
    }
    let total = |parts: &[(Slot, String, bool)]| {
        let plain: Vec<(Slot, String)> = parts
            .iter()
            .map(|(s, t, _)| (s.clone(), t.clone()))
            .collect();
        tokens(&system) + tokens(&user_message(&plain, &task))
    };
    // Truncate optional slots, lowest priority and largest first, until it fits.
    let mut order: Vec<usize> = (0..parts.len())
        .filter(|&i| parts[i].0.priority > 1)
        .collect();
    order.sort_by_key(|&i| {
        (
            std::cmp::Reverse(parts[i].0.priority),
            std::cmp::Reverse(tokens(&parts[i].1)),
        )
    });
    for i in order {
        let over = total(&parts).saturating_sub(budget);
        if over == 0 {
            break;
        }
        let current = tokens(&parts[i].1);
        let target = current.saturating_sub(over);
        let how = parts[i].0.truncate.unwrap_or(Truncate::Head);
        let mut cut = truncate(&parts[i].1, how, target);
        if tokens(&cut) > target {
            // Still too big after its own strategy: keep what fits from the head.
            cut = truncate(&cut, Truncate::Head, target);
        }
        parts[i].1 = cut;
        parts[i].2 = true;
    }
    let used = total(&parts);
    let mut slots: Vec<SlotUsage> = parts
        .iter()
        .map(|(s, t, cut)| SlotUsage {
            name: s.name.clone(),
            priority: s.priority,
            tokens: tokens(t),
            truncated: *cut,
        })
        .collect();
    if used > budget {
        slots.sort_by_key(|s| std::cmp::Reverse(s.tokens));
        return Err(CoreError::OverBudget {
            tokens: used,
            budget,
            slots,
        });
    }
    let plain: Vec<(Slot, String)> = parts.into_iter().map(|(s, t, _)| (s, t)).collect();
    Ok(Assembled {
        system,
        user: user_message(&plain, &task),
        slots,
        tokens: used,
        budget,
        metadata_inputs: reader.finish()?,
    })
}

/// The author's priority-1 slots, rendered: what an artifact must honour
/// (the repairer's `review:inputs`, spec/15 §3.2).
pub fn inputs(project: &Project, prompt: &Prompt, params: &Params) -> Result<String, CoreError> {
    inputs_observed(project, prompt, params).map(|(text, _)| text)
}

pub(crate) fn inputs_observed(
    project: &Project,
    prompt: &Prompt,
    params: &Params,
) -> Result<(String, std::collections::BTreeMap<String, String>), CoreError> {
    inputs_observed_with(project, prompt, params, None)
}

pub(crate) fn inputs_observed_with(
    project: &Project,
    prompt: &Prompt,
    params: &Params,
    review: Option<&ReviewSlots>,
) -> Result<(String, std::collections::BTreeMap<String, String>), CoreError> {
    let reader = Reader::new(project);
    reader.template(prompt);
    let project = &reader;
    let mut out = Vec::new();
    for slot in prompt.slots.iter().filter(|s| s.priority == 1) {
        if let Some(text) = render(project, &slot.source, params, review)? {
            out.push(format!("### {}\n{}", slot.name, text.trim_end()));
        }
    }
    Ok((
        if out.is_empty() {
            NONE.into()
        } else {
            out.join("\n\n")
        },
        reader.finish()?,
    ))
}

/// Capture declared external inputs before any model call. Later assembly must
/// read these exact bytes; missing optional inputs are also witnessed.
pub(crate) fn declared_inputs(
    project: &Project,
    prompt: &Prompt,
    params: &Params,
) -> Result<std::collections::BTreeMap<String, String>, CoreError> {
    let reader = Reader::new(project);
    reader.template(prompt);
    for slot in &prompt.slots {
        if !slot.source.starts_with("review:") {
            render(&reader, &slot.source, params, None)?;
        }
    }
    reader.finish()
}

pub(crate) fn merge_inputs(
    target: &mut std::collections::BTreeMap<String, String>,
    observed: std::collections::BTreeMap<String, String>,
) -> Result<(), CoreError> {
    for (path, token) in observed {
        if target.get(&path).is_some_and(|prior| prior != &token) {
            return Err(CoreError::Refused(format!(
                "prompt source {path} changed during assembly"
            )));
        }
        target.insert(path, token);
    }
    if target.len() > 4096 {
        return Err(CoreError::Refused(
            "prompt source population exceeds its budget".into(),
        ));
    }
    Ok(())
}

pub(crate) fn require_inputs(
    project: &Project,
    expected: &std::collections::BTreeMap<String, String>,
    observed: &std::collections::BTreeMap<String, String>,
) -> Result<(), CoreError> {
    if observed
        .iter()
        .any(|(path, token)| expected.get(path) != Some(token))
    {
        return Err(CoreError::Refused(
            "a prompt read an unwitnessed or changed input".into(),
        ));
    }
    crate::execution::publication::require_metadata(&project.root, expected)
}
