//! Opt-in Vision decision context. A packet is data, never generation authority.
use super::*;
use crate::{
    formats::{round::RoundFile, stores},
    fsio::confined,
};
use std::collections::BTreeMap;

const KIND: &str = "qboot-vision-decision-packet-v1";
const LIMIT: usize = 1024 * 1024;
const SUFFIX: &str = ".decision-packet.json";
const SOURCE: &str = "interview:decision";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    kind: String,
    run: String,
    scope: String,
    target: Option<String>,
    inputs: Value,
    metadata: BTreeMap<String, String>,
}
pub(super) struct Prepared {
    pub target: Option<String>,
    pub metadata: BTreeMap<String, String>,
}

struct Reader<'a> {
    project: &'a Project,
    remaining: usize,
    files: BTreeMap<String, Option<String>>,
    metadata: BTreeMap<String, String>,
}
impl<'a> Reader<'a> {
    fn new(project: &'a Project) -> Self {
        Self {
            project,
            remaining: 64 * LIMIT,
            files: BTreeMap::new(),
            metadata: BTreeMap::new(),
        }
    }
    fn read(&mut self, path: &str) -> Result<Option<String>, CoreError> {
        if let Some(value) = self.files.get(path) {
            return Ok(value.clone());
        }
        if self.files.len() >= 256 || self.remaining == 0 {
            return Err(refused("decision packet source budget exhausted"));
        }
        let observed = confined::inspect(&self.project.root, path, self.remaining.min(LIMIT))?;
        let (text, token) = match observed {
            None => (None, "absent".into()),
            Some(file) => {
                self.remaining -= file.bytes.len();
                if self
                    .project
                    .hashes
                    .get(path)
                    .is_none_or(|h| h != &crate::hash::sha256_hex(&file.bytes))
                {
                    return Err(refused(format!(
                        "decision source {path} is not the loaded project version"
                    )));
                }
                let token = crate::execution::publication::metadata_token(&file);
                let text = String::from_utf8(file.bytes)
                    .map_err(|_| refused(format!("decision source {path} is not UTF-8")))?;
                (Some(text), token)
            }
        };
        self.files.insert(path.into(), text.clone());
        self.metadata.insert(path.into(), token);
        Ok(text)
    }
    fn required(&mut self, path: &str) -> Result<String, CoreError> {
        self.read(path)?
            .ok_or_else(|| refused(format!("decision source {path} is missing")))
    }
    fn same<T: serde::de::DeserializeOwned + PartialEq>(
        &mut self,
        path: &str,
        expected: &T,
    ) -> Result<T, CoreError> {
        let parsed: T = toml::from_str(&self.required(path)?)
            .map_err(|e| refused(format!("decision source {path}: {e}")))?;
        if &parsed != expected {
            return Err(refused(format!(
                "decision source {path} differs from the loaded project"
            )));
        }
        Ok(parsed)
    }
}

fn path(run: &str) -> Result<String, CoreError> {
    if run.is_empty()
        || run.len() > 128
        || !run
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(refused("invalid decision packet run"));
    }
    Ok(format!("{}/{run}{SUFFIX}", review::REVIEW_DIR))
}

fn configure(author: &mut Prompt) -> Result<(), CoreError> {
    let builtin = Prompt::parse(
        "interviewer.md",
        crate::prompts::default_text("interviewer")
            .ok_or_else(|| refused("missing interviewer"))?,
    )?;
    let ordinary = author.role == builtin.role
        && author.schema == builtin.schema
        && author.validator == builtin.validator
        && author.system == builtin.system
        && author.task == builtin.task
        && author.slots == builtin.slots;
    if ordinary {
        // Every builtin data source is retained below, from witnessed buffers.
        author.slots.clear();
    } else {
        if !author.slots.iter().any(|s| s.source == SOURCE) {
            return Err(refused(
                "this custom interviewer needs an interview:decision slot before Vision decision packets can be used",
            ));
        }
        for slot in author.slots.iter().filter(|s| s.source != SOURCE) {
            let safe = slot.source.starts_with("file:")
                || slot.source.starts_with("glob:")
                || matches!(
                    slot.source.as_str(),
                    "intake"
                        | "conventions"
                        | "lessons"
                        | "assumptions:active"
                        | "categories:{layer}"
                        | "coverage:{layer}"
                        | "requirements:upto:{layer}"
                        | "questions:open:{layer}"
                        | "docs:approved"
                        | "docs:{layer}"
                );
            if !safe {
                return Err(refused(format!(
                    "decision packets cannot freeze custom source {}; use literal file sources or the existing interview mode",
                    slot.source
                )));
            }
        }
        author.slots.retain(|s| s.source != SOURCE);
        for slot in &mut author.slots {
            slot.priority = 1;
            slot.truncate = None;
        }
    }
    Ok(())
}

fn build(
    project: &Project,
    run: &str,
    mut reader: Reader<'_>,
    config: &toml::Table,
) -> Result<Packet, CoreError> {
    let requirements: stores::Requirements =
        reader.same(crate::hash::REQUIREMENTS, &project.requirements)?;
    let assumptions: stores::Assumptions =
        reader.same(crate::hash::ASSUMPTIONS, &project.assumptions)?;
    let questions: stores::Questions =
        reader.same(crate::project::QUESTIONS, &project.questions)?;
    let expected = interview::coverage_for(project, "vision")
        .ok_or_else(|| refused("the Vision interview has not started"))?;
    let coverage: stores::Coverage = reader.same(&interview::coverage_path("vision"), expected)?;
    let names = context::categories(project, "vision");
    if coverage.layer != "vision"
        || coverage.categories.len() != names.len()
        || names.iter().any(|name| {
            coverage
                .categories
                .iter()
                .filter(|c| &c.name == name)
                .count()
                != 1
        })
        || coverage
            .categories
            .iter()
            .any(|c| !stores::CATEGORY_STATUSES.contains(&c.status.as_str()))
    {
        return Err(refused(
            "decision packet coverage is incomplete, duplicated or invalid",
        ));
    }
    let mut current = Vec::new();
    for q in questions.items.iter().filter(|q| {
        crate::planning::in_scope(&q.layer, &q.story, "vision") && q.status != "withdrawn"
    }) {
        let rel = q
            .answer_ref
            .strip_suffix(&format!("#{}", q.id))
            .ok_or_else(|| refused("question has no canonical answer reference"))?;
        let raw = reader.required(rel)?;
        let round = RoundFile::parse(rel, &raw)?;
        if !interview::owns_question(project, "vision", rel, &round, &q.id) {
            return Err(refused(format!(
                "{} has no unique canonical question block",
                q.id
            )));
        }
        let answer = round
            .answer(&q.id)
            .ok_or_else(|| refused("canonical answer block is missing"))?;
        let parsed_answer = Answer::parse(&answer.content, &q.options).map_err(refused)?;
        if q.status == "open" && parsed_answer == Answer::Unanswered {
            return Err(refused(format!(
                "answer {} before asking another Vision question",
                q.id
            )));
        }
        let block = crate::knowledge::generation::question_block_fragment(&raw, &q.id)
            .ok_or_else(|| refused("canonical question fragment is missing"))?;
        let marked = crate::formats::markers::Marked::parse(rel, &raw)?;
        let saved = marked
            .blocks()
            .find(|b| b.kind == "answer" && b.attr("id") == Some(&q.id))
            .ok_or_else(|| refused("canonical answer fragment is missing"))?;
        let answer_block = crate::formats::markers::Marked {
            segments: vec![crate::formats::markers::Segment::Block(saved.clone())],
        }
        .write();
        let answer_kind = match parsed_answer {
            Answer::Unanswered => "unanswered",
            Answer::Default => "default",
            Answer::Skip => "skipped",
            Answer::Option(_) => "option",
            Answer::Free(_) => "free",
        };
        current.push(serde_json::json!({"row":q,"canonical_block":block,"saved_answer":{"block":answer_block,"content":answer.content,"kind":answer_kind,"convention":"Exact saved block; content omits one structural trailing LF. This is a canonical projection, not the original submitted bytes."}}));
    }
    let target = names.into_iter().find(|name| {
        coverage
            .categories
            .iter()
            .find(|c| &c.name == name)
            .is_some_and(|c| {
                c.status == "unknown"
                    || (c.status == "assumed"
                        && !c.evidence.iter().any(|id| {
                            assumptions
                                .items
                                .iter()
                                .any(|a| &a.id == id && a.status == "active")
                        }))
            })
    });
    let intake = reader.required("docs/intake.md")?;
    let intake_hash = crate::hash::sha256_hex(intake.as_bytes());
    let generated_match = project
        .catalogue
        .as_ref()
        .and_then(|c| c.entry("docs/intake.md"))
        .and_then(|e| e.expected_hash.as_deref())
        == Some(intake_hash.as_str());
    let lessons = reader.read("lessons.md")?;
    let mut approved = Vec::new();
    for layer in Layer::ALL
        .into_iter()
        .filter(|l| project.layer_state(*l) == LayerState::Approved)
    {
        for file in crate::gates::layer_documents(project, layer) {
            approved.push(serde_json::json!({"path":file,"text":reader.required(&file)?}));
        }
    }
    let current_intake = config
        .get("intake")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| refused("current intake is missing"))?;
    if current_intake != &project.intake {
        return Err(refused("current intake changed from the loaded project"));
    }
    let effective_limit = |key: &str| {
        config
            .get("interview")
            .and_then(|v| v.get(key))
            .and_then(toml::Value::as_integer)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .unwrap_or(6)
    };
    Ok(Packet {
        kind: KIND.into(),
        run: run.into(),
        scope: "vision".into(),
        target,
        inputs: serde_json::json!({
            "current_intake":{"path":"qboot.toml","values":current_intake},
            "intake_document_view":{"path":"docs/intake.md","text":intake,"matches_registered_generation":generated_match,"status":"Retained intake document, separate from current configured intake. A matching registered projection is background; an edited or conflicting source may need clarification. Do not silently choose between conflicting owner statements."},
            "active_requirements":requirements.items.into_iter().filter(|r|r.status=="active").collect::<Vec<_>>(),
            "provisional_assumptions":assumptions.items.into_iter().filter(|a|a.status=="active").collect::<Vec<_>>(),
            "canonical_questions":current,"coverage":coverage,"approved_design":approved,"lessons":lessons,
            "limits":{"max_rounds":effective_limit("max_rounds"),"batch_size":effective_limit("batch_size")},
            "interpretation":"Intake may include defaults. Requirements are existing derived records. Assumptions and saved default/skip answers remain provisional. Legacy canonical entries may include directly entered category information; they are not generation receipts. An omitted person or action is not prohibited. Preserve imposed constraints; do not infer intent from the word pilot."
        }),
        metadata: reader.metadata,
    })
}

pub(super) fn prepare(
    project: &Project,
    scope: &str,
    run: &str,
    author: &mut Prompt,
    params: &Params,
    resume: Option<&Ledger>,
) -> Result<Option<Prepared>, CoreError> {
    prepare_with(project, scope, run, author, params, resume, |_| {})
}

fn prepare_with(
    project: &Project,
    scope: &str,
    run: &str,
    author: &mut Prompt,
    params: &Params,
    resume: Option<&Ledger>,
    after_freeze: impl FnOnce(&str),
) -> Result<Option<Prepared>, CoreError> {
    if scope != "vision" {
        return Ok(None);
    }
    let mut reader = Reader::new(project);
    let config: toml::Table = toml::from_str(&reader.required(crate::project::CONFIG)?)
        .map_err(|e| refused(e.to_string()))?;
    let enabled = match config
        .get("interview")
        .and_then(|v| v.get("vision_decision_packets"))
    {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => return Err(refused("vision_decision_packets must be a boolean")),
    };
    let path = path(run)?;
    let previous = resume.and_then(|l| l.metadata_inputs.get(&path));
    if !enabled {
        if previous.is_some() {
            return Err(refused(
                "this review is bound to Vision decision packet mode; restore its settings or discard it",
            ));
        }
        return Ok(None);
    }
    // Explicit resume never upgrades an older broad run or selects a new target.
    if resume.is_some() && previous.is_none() {
        return Ok(None);
    }
    configure(author)?;
    let mut packet = if let Some(expected) = previous {
        let file = confined::inspect(&project.root, &path, LIMIT)?
            .ok_or_else(|| refused("the original decision packet is missing"))?;
        if crate::execution::publication::metadata_token(&file) != *expected {
            return Err(refused("the original decision packet changed"));
        }
        let packet: Packet =
            serde_json::from_slice(&file.bytes).map_err(|e| refused(e.to_string()))?;
        if packet.kind != KIND
            || packet.run != run
            || packet.scope != scope
            || packet.metadata.len() > 4096
            || packet
                .target
                .as_ref()
                .is_some_and(|t| !context::categories(project, scope).contains(t))
        {
            return Err(refused("invalid original decision packet"));
        }
        crate::execution::publication::require_metadata(&project.root, &packet.metadata)?;
        packet
    } else {
        let mut packet = build(project, run, reader, &config)?;
        context::merge_inputs(
            &mut packet.metadata,
            context::declared_inputs(project, author, params)?,
        )?;
        for role in ["repairer", "reviewer"] {
            let template = Prompt::load(&project.root, role)?;
            context::merge_inputs(
                &mut packet.metadata,
                context::declared_inputs(project, &template, params)?,
            )?;
        }
        let bytes = serde_json::to_vec_pretty(&packet).map_err(|e| refused(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(refused(
                "decision packet exceeds its mandatory context budget; no sources were truncated",
            ));
        }
        crate::execution::publication::require_metadata(&project.root, &packet.metadata)?;
        confined::write_new(&project.root, &path, &bytes, 0o600, Some(0o600))?;
        packet
    };
    let expected_bytes = serde_json::to_vec_pretty(&packet).map_err(|e| refused(e.to_string()))?;
    after_freeze(&path);
    let file = confined::inspect(&project.root, &path, LIMIT)?
        .ok_or_else(|| refused("decision packet is missing"))?;
    let token = crate::execution::publication::metadata_token(&file);
    if file.bytes != expected_bytes
        || file.mode & 0o777 != 0o600
        || previous.is_some_and(|expected| expected != &token)
    {
        return Err(refused(
            "decision packet bytes or mode changed after freezing; no call was sent",
        ));
    }
    packet
        .metadata
        .insert(path.clone(), previous.cloned().unwrap_or(token));
    author.slots.push(crate::prompts::Slot {
        name: "Selected decision and frozen sources".into(),
        source: format!("file:{path}"),
        priority: 1,
        truncate: None,
    });
    author.system.push_str("\nUse the frozen decision packet. If target is present, ask at most one ordinary question about one unresolved matter in that category. Options must vary only that matter. Never re-ask settled facts or invent a question just because a category is unknown; return no new questions if no actual ambiguity is supported. Explain a proposed tradeoff without inventing owner intent. Keep each field short and complete. Report every genuine contradiction you discover through the normal contradiction fields; do not suppress conflicts to meet the ordinary-question limit, or duplicate them as ordinary questions. If target is null, perform the normal wider consistency/empty-round check. coverage_view is advisory and may be empty; an empty result cannot confirm coverage or approve the design.");
    Ok(Some(Prepared {
        target: packet.target,
        metadata: packet.metadata,
    }))
}

pub(super) fn check(project: &Project, value: &Value, target: Option<&str>) -> Vec<SemanticIssue> {
    let questions = value.get("questions").and_then(Value::as_array);
    let count = questions.map_or(0, Vec::len);
    let conflicts = value
        .get("contradictions")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let wrong = target.is_some_and(|t| {
        questions.is_some_and(|qs| {
            qs.iter().any(|q| {
                q.get("category")
                    .and_then(Value::as_str)
                    .is_none_or(|c| !c.trim().eq_ignore_ascii_case(t.trim()))
            })
        })
    });
    let mut issues = Vec::new();
    if count > 1 || wrong || (count > 0 && conflicts > 0) {
        issues.push(SemanticIssue {code:"question_batch.selected_decision".into(),path:"questions".into(),message:"Ask one ordinary decision in the selected category, or report genuine conflicts through contradictions; do not invent coverage or drop discovered conflicts.".into()});
    }
    for (i, q) in questions.into_iter().flatten().enumerate() {
        for (j, block) in q
            .get("blocks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let valid =
                block
                    .as_str()
                    .and_then(|s| s.rsplit_once(':'))
                    .is_some_and(|(scope, category)| {
                        let known_scope = Layer::ALL.into_iter().any(|l| layer_key(l) == scope)
                            || crate::planning::scope_story(scope).is_some_and(|id| {
                                project.backlog.stories.iter().any(|s| s.id == id)
                            });
                        known_scope
                            && context::categories(project, scope)
                                .iter()
                                .any(|c| c.trim().eq_ignore_ascii_case(category.trim()))
                    });
            if !valid {
                issues.push(SemanticIssue {code:"question_batch.invalid_block".into(),path:format!("/questions/{i}/blocks/{j}"),message:format!("{} does not name an existing scope/category. Use a canonical reference such as vision:goals or architecture:containers; do not invent a target or silently drop a real dependency.",block.as_str().unwrap_or("(invalid reference)"))});
            }
        }
    }
    issues
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    async fn started() -> (tempfile::TempDir, Engine) {
        let dir = tempfile::tempdir().unwrap();
        let resolved = crate::intake::resolve(
            &crate::intake::IntakeAnswers {
                purpose: Some("Track volunteer progress.".into()),
                users: vec!["Coordinator: reads progress".into()],
                project_type: Some("cli".into()),
                ..Default::default()
            },
            &crate::intake::IntakeDefaults::for_folder("packet"),
        )
        .unwrap();
        crate::init::init(dir.path(), &resolved, &crate::init::InitOptions::default()).unwrap();
        let config = dir.path().join("qboot.toml");
        let mut table: toml::Table = std::fs::read_to_string(&config).unwrap().parse().unwrap();
        table["interview"]
            .as_table_mut()
            .unwrap()
            .insert("vision_decision_packets".into(), true.into());
        std::fs::write(config, toml::to_string(&table).unwrap()).unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        engine
            .run(crate::engine::Command::StartLayer {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        (dir, engine)
    }
    #[tokio::test]
    async fn a_packet_edit_after_freezing_cannot_become_the_call_binding() {
        let (dir, _engine) = started().await;
        let project = Project::load(dir.path()).unwrap();
        let mut author = Prompt::load(dir.path(), "interviewer").unwrap();
        let result = prepare_with(
            &project,
            "vision",
            "packet-edit",
            &mut author,
            &Params::default(),
            None,
            |path| {
                std::fs::write(dir.path().join(path), b"foreign packet bytes").unwrap();
            },
        );
        assert!(
            matches!(result, Err(CoreError::Refused(_))),
            "a later private edit must not be adopted"
        );
        assert_eq!(
            std::fs::read(dir.path().join(path("packet-edit").unwrap())).unwrap(),
            b"foreign packet bytes"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut author = Prompt::load(dir.path(), "interviewer").unwrap();
            let result = prepare_with(
                &project,
                "vision",
                "packet-mode",
                &mut author,
                &Params::default(),
                None,
                |rel| {
                    std::fs::set_permissions(
                        dir.path().join(rel),
                        std::fs::Permissions::from_mode(0o644),
                    )
                    .unwrap();
                },
            );
            assert!(matches!(result, Err(CoreError::Refused(_))));
            assert_eq!(
                std::fs::metadata(dir.path().join(path("packet-mode").unwrap()))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o644
            );
        }
    }

    #[tokio::test]
    async fn resumed_packets_keep_the_original_token_after_a_late_edit() {
        use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
        use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
        let (dir, engine) = started().await;
        let value=serde_json::json!({"questions":[{"key":"tmp:1","category":"goals","question":"Who should be able to use the tool?","why":"It decides who uses the tool.","recommendation_reason":"This is a proposed starting point.","proposed_default":"Coordinators","options":["Coordinators","Everyone"],"blocks":[],"priority":1}],"contradictions":[],"coverage_view":[]}).to_string();
        let server = MockServer::start(Scenario::new(vec![
            ScriptedCall::new("interviewer", &value),
            ScriptedCall::new("repairer", &value),
        ]))
        .await
        .unwrap();
        engine.set_model(Some(Arc::new(
            Client::new(
                ModelConfig {
                    base_url: server.base_url(),
                    ..Default::default()
                },
                Capabilities::for_profile(ServerProfile::LlamaCpp),
                Arc::new(SchemaStore::builtin().unwrap()),
            )
            .unwrap(),
        )));
        let out = engine
            .run(crate::engine::Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let Outcome::Escalated { run_id, .. } = out else {
            panic!("{out:?}")
        };
        let ledger = review::load_ledger(dir.path(), &run_id).unwrap();
        let project = Project::load(dir.path()).unwrap();
        let mut author = Prompt::load(dir.path(), "interviewer").unwrap();
        let original = std::fs::read(dir.path().join(path(&run_id).unwrap())).unwrap();
        let mut foreign = original;
        foreign.push(b' ');
        let result = prepare_with(
            &project,
            "vision",
            &run_id,
            &mut author,
            &Params::default(),
            Some(&ledger),
            |rel| std::fs::write(dir.path().join(rel), &foreign).unwrap(),
        );
        assert!(matches!(result, Err(CoreError::Refused(_))));
        assert_eq!(
            std::fs::read(dir.path().join(path(&run_id).unwrap())).unwrap(),
            foreign
        );
        assert_eq!(
            server.requests().len(),
            2,
            "the late edit cannot cause another model call"
        );
    }
}
