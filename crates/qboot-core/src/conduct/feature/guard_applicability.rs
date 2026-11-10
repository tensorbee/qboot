//! Reviewed single-guard relevance; private records only, no registry or plan writes.
use super::*;
use crate::engine::Command;

impl Engine {
    pub(crate) async fn propose_feature_guard_applicability(
        &self,
        command: &Command,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        #[cfg(not(unix))]
        {
            let _ = command;
            Err(refused(
                "guard applicability witnesses require a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let Command::ProposeFeatureGuardApplicability {
                story,
                design_run_id,
                design_hash,
                tasks_run_id,
                tasks_hash,
                classifications_run_id,
                classifications_hash,
                task_key,
                path,
                guard_id,
            } = command
            else {
                return Err(refused("guard applicability requires its exact command"));
            };
            let operation = self.begin()?;
            let known_catalogue = self.project().catalogue.is_some();
            self.reload();
            let project = self.project().clone();
            if known_catalogue && project.catalogue.is_none() {
                return Err(refused("active artefact catalogue authority disappeared"));
            }
            let owner = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let packet = owner.packet(12000)?;
            let design = packet.retained_draft(design_run_id, design_hash)?;
            let tasks = design.retained_tasks(tasks_run_id, tasks_hash)?;
            let inputs = tasks.assurance_inputs(6000)?;
            let classification =
                inputs.retained_classifications(classifications_run_id, classifications_hash)?;
            let surface = classification.surface_inputs(task_key, path, 6000)?;
            let guard = surface.guard_applicability_inputs(guard_id, 6000)?;
            let client = self.client()?;
            let run_id = review::new_run_id("feature_guard_applicability");
            let spec = guard.review_spec(&client, run_id.clone())?;
            let review_budget = spec.critique.as_ref().map_or(0, |c| c.budget);
            let (sink, pump) = self.sink((spec.budget, spec.repair_budget, review_budget));
            let engine = self.clone();
            let progress = move |p| engine.emit(Event::Review { progress: p });
            let end = review::run(&client, spec, &sink, operation.token.clone(), &progress).await;
            drop(sink);
            let _ = pump.await;
            let _publication = self
                .inner
                .publication
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            self.writable()?;
            let (path, hash, reviewed) = guard.save_review(end?)?;
            self.emit(Event::Notice {level:if reviewed {NoticeLevel::Info}else{NoticeLevel::Warning},
                text:if reviewed {"Reviewed guard relevance draft saved. Coverage, promotion, proof and plan approval remain separate.".into()}
                    else {"Guard relevance draft saved unreviewed; resolve its findings before using it.".into()}});
            Ok(Outcome::FeatureGuardApplicabilityProposed {
                story: story.clone(),
                run_id,
                path,
                hash,
                reviewed,
            })
        }
    }
}
