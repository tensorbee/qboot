//! One observed skill, one planned path. Relevance is a reviewed proposal only.
use super::*;
mod records;
mod stage;
pub use records::{RetainedSkillApplicability, SkillApplicabilityProposal};

const RECORD_BYTES: usize = 4 * 1024 * 1024;
const KIND: &str = "feature_skill_applicability";
const SCHEMA: &str = "feature_skill_applicability";
const AUTHOR: &str = "assurance-skill-planner";
const REVIEWER: &str = "assurance-skill-reviewer";
const REPAIRER: &str = "assurance-skill-repairer";
const QUESTIONS: &str = "assurance-skill-question-reviewer";
const PROJECTOR: &str = "assurance-question-projector";
const FINDINGS: &str = "feature_assurance_findings";
const SKILL_FINDINGS: &str = "feature_skill_findings";
const LENSES: &[&str] = &["faithfulness", "gaps", "scope", "testability", "prose"];

#[derive(Serialize)]
struct SkillFocus<'a> {
    id: &'a str,
    pointer: String,
    value_sha256: String,
}
#[derive(Serialize)]
struct Original<'a> {
    #[serde(flatten)]
    surface: &'a Value,
    skill_focus: &'a SkillFocus<'a>,
}
#[derive(Serialize)]
struct ModelView<'a> {
    protocol: &'static str,
    inputs: &'a Value,
    focus: &'a Value,
    skill_id: &'a str,
}

pub struct SkillApplicabilityInputs<
    'surface,
    'classified,
    'inputs,
    'tasks,
    'design,
    'packet,
    'story,
    'project,
> {
    surface: &'surface SurfaceAssuranceInputs<
        'classified,
        'inputs,
        'tasks,
        'design,
        'packet,
        'story,
        'project,
    >,
    skill_index: usize,
    body: Value,
    model_inputs: Value,
    tokens: u32,
}
impl<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
    SurfaceAssuranceInputs<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn skill_applicability_inputs<'surface>(
        &'surface self,
        skill_id: &str,
        token_budget: u32,
    ) -> Result<
        SkillApplicabilityInputs<
            'surface,
            'classified,
            'inputs,
            'tasks,
            'design,
            'packet,
            'story,
            'project,
        >,
        CoreError,
    > {
        self.require_current()?;
        if !array(&self.body["classification"]["candidate"], "questions").is_empty() {
            return Err(fail(
                "settle classification questions before proposing skill applicability",
            ));
        }
        if self.body.get("skill_focus").is_some() {
            return Err(fail("surface input namespace differs"));
        }
        let (index, skill) = array(&self.body["inputs"], "skills")
            .iter()
            .enumerate()
            .find(|(_, s)| text(&s["definition"], "id") == skill_id)
            .ok_or_else(|| {
                fail("select one exact observed skill; missing guidance needs a separate proposal")
            })?;
        let focus = SkillFocus {
            id: text(&skill["definition"], "id"),
            pointer: format!("/inputs/skills/{index}"),
            value_sha256: review::artifact_hash(skill),
        };
        let (body, _) = bounded_json(
            &Original {
                surface: &self.body,
                skill_focus: &focus,
            },
            token_budget,
        )?;
        check_obligations(&body)?;
        // Opaque publication/witness tokens stay engine-held, not repeated on
        // every model wire. Preserve all original normative inputs and the
        // entire selected derived row; its task key selects the unchanged task.
        let view = ModelView {
            protocol: "qboot-skill-applicability-inputs-v2",
            inputs: &self.body["inputs"],
            focus: &self.body["focus"],
            skill_id: focus.id,
        };
        let (model_inputs, tokens) = bounded_json(&view, token_budget)?;
        if model_inputs["inputs"] != body["inputs"]
            || model_inputs["focus"] != body["focus"]
            || model_inputs["skill_id"] != body["skill_focus"]["id"]
        {
            return Err(fail("skill model view lost original source values"));
        }
        self.require_current()?;
        Ok(SkillApplicabilityInputs {
            surface: self,
            skill_index: index,
            body,
            model_inputs,
            tokens,
        })
    }
}
impl SkillApplicabilityInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    pub fn body(&self) -> &Value {
        &self.body
    }
    pub fn model_inputs(&self) -> &Value {
        &self.model_inputs
    }
    /// Packet estimate only. Every serialized model request still enforces6000.
    pub fn tokens(&self) -> u32 {
        self.tokens
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.surface.require_current()
    }
    fn assurance(&self) -> &AssuranceInputs<'_, '_, '_, '_, '_> {
        self.surface.parent.assurance_inputs()
    }
    fn project(&self) -> &crate::project::Project {
        self.assurance().tasks.design.packet.owner().project
    }
    fn story(&self) -> &str {
        &self.assurance().tasks.design.packet.owner().id
    }
    fn skill(&self) -> &Value {
        &self.model_inputs["inputs"]["skills"][self.skill_index]
    }
    fn id(&self) -> &str {
        text(&self.skill()["definition"], "id")
    }
    fn pair_hash(&self) -> String {
        review::artifact_hash(&serde_json::json!([
            self.body["focus"]["task_key"],
            self.body["focus"]["path"]
        ]))
    }
    fn scope(&self) -> String {
        format!(
            "feature-skill-applicability:{}/{}/{}",
            self.story(),
            self.pair_hash(),
            self.id()
        )
    }
    fn record_path(&self, run: &str) -> Result<String, CoreError> {
        crate::feature_design::proposal::path(self.story(), run)?;
        if !valid_skill_id(self.id()) {
            return Err(fail("skill identity is not canonical"));
        }
        Ok(format!(
            ".qboot/features/{}/skill-applicability/{}/{}/{run}.json",
            self.story(),
            self.pair_hash(),
            self.id()
        ))
    }
    pub fn check(&self, value: &Value) -> Vec<SemanticIssue> {
        let mut issues = planning::artifacts::schema(SCHEMA, value);
        if !issues.is_empty() {
            return issues;
        }
        if text(value, "skill_id") != self.id()
            || value["sha256"] != self.skill()["definition"]["sha256"]
        {
            issues.push(issue(
                "/skill_id",
                "Retain the exact selected observed skill and its original file hash.",
            ));
        }
        let mut clauses = BTreeSet::new();
        for (n, clause) in array(value, "clauses").iter().enumerate() {
            let clause = clause.as_str().unwrap_or_default();
            if clause.trim().is_empty()
                || !text(self.skill(), "text").contains(clause)
                || !clauses.insert(clause)
            {
                issues.push(issue(format!("/clauses/{n}"),"Select distinct complete literal clauses from this exact skill; preserve whitespace, qualifications and meaning."));
            }
        }
        let questions = array(value, "questions");
        let valid = match text(value, "applicability") {
            "applicable" => !clauses.is_empty() && questions.is_empty(),
            "not_applicable" => clauses.is_empty() && questions.is_empty(),
            "uncertain" => clauses.is_empty() && questions.len() == 1,
            _ => false,
        };
        if !valid {
            issues.push(issue("/applicability","Applicable needs literal clauses and no unresolved question; not applicable needs neither; uncertain needs one complete question and no selected clauses."));
        }
        self.assurance()
            .citations(array(value, "citations"), "/citations", &mut issues);
        issues.extend(crate::operator_question::check_array(value, "questions"));
        issues
    }
}

fn valid_skill_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}
