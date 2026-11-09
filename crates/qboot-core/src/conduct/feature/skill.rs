//! Reviewed single-skill relevance; private records only, no registry or plan writes.
use super::*;
use crate::engine::Command;

impl Engine {
    pub(crate) async fn propose_feature_skill_applicability(
        &self,
        command: &Command,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        #[cfg(not(unix))]
        {
            let _ = command;
            Err(refused(
                "skill applicability witnesses require a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let Command::ProposeFeatureSkillApplicability {
                story,
                design_run_id,
                design_hash,
                tasks_run_id,
                tasks_hash,
                classifications_run_id,
                classifications_hash,
                task_key,
                path,
                skill_id,
            } = command
            else {
                return Err(refused("skill applicability requires its exact command"));
            };
            let guard = self.begin()?;
            self.reload();
            let project = self.project().clone();
            let owner = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let packet = owner.packet(12000)?;
            let design = packet.retained_draft(design_run_id, design_hash)?;
            let tasks = design.retained_tasks(tasks_run_id, tasks_hash)?;
            let inputs = tasks.assurance_inputs(6000)?;
            let classification =
                inputs.retained_classifications(classifications_run_id, classifications_hash)?;
            let surface = classification.surface_inputs(task_key, path, 6000)?;
            let skill = surface.skill_applicability_inputs(skill_id, 6000)?;
            let client = self.client()?;
            let run_id = review::new_run_id("feature_skill_applicability");
            let spec = skill.review_spec(&client, run_id.clone())?;
            let review_budget = spec.critique.as_ref().map_or(0, |c| c.budget);
            let (sink, pump) = self.sink((spec.budget, spec.repair_budget, review_budget));
            let engine = self.clone();
            let progress = move |p| engine.emit(Event::Review { progress: p });
            let end = review::run(&client, spec, &sink, guard.token.clone(), &progress).await;
            drop(sink);
            let _ = pump.await;
            let _publication = self
                .inner
                .publication
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            self.writable()?;
            let (path, hash, reviewed) = skill.save_review(end?)?;
            self.emit(Event::Notice {level:if reviewed {NoticeLevel::Info}else{NoticeLevel::Warning},
                text:if reviewed {"Reviewed skill relevance draft saved. Coverage, promotion, proof and plan approval remain separate.".into()}
                    else {"Skill relevance draft saved unreviewed; resolve its findings before using it.".into()}});
            Ok(Outcome::FeatureSkillApplicabilityProposed {
                story: story.clone(),
                run_id,
                path,
                hash,
                reviewed,
            })
        }
    }
}
