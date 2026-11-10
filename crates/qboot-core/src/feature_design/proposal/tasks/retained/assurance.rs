//! Read-only inputs for assurance planning, bound to exact retained tasks.
//! This does not classify duties, select skills, review checkers or grant approval.
use super::*;
use crate::assurance::ObservedAssurance;
mod proposal;
pub use proposal::{
    ApplicabilityPopulation, AssuranceClassificationProposal, GuardApplicabilityInputs,
    GuardApplicabilityProposal, GuardFocusInputs, RetainedClassifications,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};
pub use proposal::{AssuranceProposal, RetainedAssurance};

const MAX_TOKENS: u32 = 6000;
const MAX_BYTES: usize = 256 * 1024;

fn count_bytes(total: &mut usize, value: &impl serde::Serialize) -> Result<(), CoreError> {
    let bytes = serde_json::to_vec(value).map_err(|e| fail(e.to_string()))?;
    *total = total.saturating_add(bytes.len());
    if *total > MAX_BYTES {
        return Err(fail(
            "complete assurance-planning inputs exceed 256 KiB; split the proposal instead of truncating sources",
        ));
    }
    Ok(())
}

pub struct AssuranceInputs<'tasks, 'design, 'packet, 'story, 'project> {
    tasks: &'tasks RetainedTasks<'design, 'packet, 'story, 'project>,
    observation: ObservedAssurance<'project>,
    body: Value,
    tokens: u32,
}
impl<'design, 'packet, 'story, 'project> RetainedTasks<'design, 'packet, 'story, 'project> {
    /// Prepare complete literal planning inputs. The final serialized author,
    /// reviewer and repair calls still need their own compulsory budget checks.
    pub fn assurance_inputs<'tasks>(
        &'tasks self,
        token_budget: u32,
    ) -> Result<AssuranceInputs<'tasks, 'design, 'packet, 'story, 'project>, CoreError> {
        self.require_current()?;
        let project = self.design.packet.owner().project;
        let observation = ObservedAssurance::inspect(project)?;
        let candidate = self
            .proposal
            .candidate
            .as_ref()
            .ok_or_else(|| fail("the retained tasks have no reviewed candidate"))?;
        // Count borrowed populations before cloning their maps into JSON. The
        // same subjects can appear in many guards; the registry's read quota
        // alone does not bound that repeated context population.
        let mut bytes = 0;
        count_bytes(
            &mut bytes,
            &(
                self.design.packet.body(),
                &self.design.proposal.candidate,
                candidate,
            ),
        )?;
        for skill in observation.skills() {
            count_bytes(&mut bytes, &(&skill.definition, &skill.text))?;
        }
        for guard in observation.guards() {
            count_bytes(
                &mut bytes,
                &(
                    &guard.definition,
                    &guard.subjects,
                    &guard.positive_inputs,
                    &guard.negative_inputs,
                    &guard.checker_inputs,
                    &guard.trigger_inputs,
                ),
            )?;
        }
        let cards: TaskCards =
            serde_json::from_value(candidate.clone()).map_err(|e| fail(e.to_string()))?;
        let surfaces = cards
            .tasks
            .iter()
            .flat_map(|task| {
                task.files.iter().map(|file| {
                    serde_json::json!({
                        "task_key":task.key,
                        "path":file.strip_prefix("new:").unwrap_or(file),
                        "kind":"planned_write",
                        "new_file":file.starts_with("new:"),
                        "classification":"unclassified"
                    })
                })
            })
            .collect::<Vec<_>>();
        let skills = observation
            .skills()
            .iter()
            .map(|skill| {
                serde_json::json!({"definition":&skill.definition,"text":skill.text,"classification":"unclassified"})
            })
            .collect::<Vec<_>>();
        let guards = observation
            .guards()
            .iter()
            .map(|guard| {
                serde_json::json!({
                    "definition":&guard.definition,
                    "observed_subjects":guard.subjects,
                    "positive_inputs":guard.positive_inputs,
                    "negative_inputs":guard.negative_inputs,
                    "checker_inputs":guard.checker_inputs,
                    "trigger_inputs":guard.trigger_inputs,
                    "classification":"unclassified",
                    "proof":"Not established. Source witnesses are observations, not reviewed fixture expectations or executed checks."
                })
            })
            .collect::<Vec<_>>();
        let body = serde_json::json!({
            "protocol":"qboot-assurance-planning-inputs-v1",
            "task_source":{"path":self.path(),"sha256":self.hash(),"run_id":self.proposal.ledger.run_id},
            "design_source":{"path":self.design.path(),"sha256":self.design.hash()},
            "design":self.design.proposal.candidate,
            "tasks":candidate,
            "planned_surfaces":surfaces,
            "feature_sources":self.design.packet.body(),
            "skills":skills,
            "guards":guards,
            "missing_registries":observation.missing_registries(),
            "scope":"Inputs for an assurance proposal only. Planned writes are not observed production scan subjects. Skill and guard applicability, independent meaning/fixture review, runtime proof, policy decisions and exact plan approval remain unresolved. No selection, guard pass, approval or permission to execute is established. Prior critic verdicts are deliberately excluded."
        });
        let text = serde_json::to_string(&body).map_err(|e| fail(e.to_string()))?;
        if text.len() > MAX_BYTES {
            return Err(fail(
                "the complete rendered assurance-planning inputs exceed 256 KiB",
            ));
        }
        let tokens = qboot_model::tokens::estimate(&text).tokens;
        let budget = token_budget.min(MAX_TOKENS);
        if tokens > budget {
            return Err(CoreError::OverBudget {
                tokens,
                budget,
                slots: vec![crate::context::SlotUsage {
                    name: "Complete assurance-planning inputs".into(),
                    priority: 1,
                    tokens,
                    truncated: false,
                }],
            });
        }
        let result = AssuranceInputs {
            tasks: self,
            observation,
            body,
            tokens,
        };
        result.require_current()?;
        Ok(result)
    }
}
impl AssuranceInputs<'_, '_, '_, '_, '_> {
    pub fn body(&self) -> &Value {
        &self.body
    }
    /// Packet estimate only; not the size of a complete model request.
    pub fn tokens(&self) -> u32 {
        self.tokens
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.tasks.require_current()?;
        self.observation.require_current()?;
        self.tasks.require_current()
    }
}
