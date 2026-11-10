//! Feature LLD proposals use their own private immutable records. The existing
//! story-refinement path writes backlog and is deliberately not used here.
use super::*;
mod guard_applicability;
mod guard_inputs;
mod population;
mod skill;
mod surface;

impl Engine {
    pub(crate) async fn propose_feature_assurance(
        &self,
        story: &str,
        design_run: &str,
        design_hash: &str,
        tasks_run: &str,
        tasks_hash: &str,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        #[cfg(not(unix))]
        {
            let _ = (story, design_run, design_hash, tasks_run, tasks_hash);
            Err(refused(
                "feature assurance source witnesses require a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let guard = self.begin()?;
            self.reload();
            let project = self.project().clone();
            let owner = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let client = self.client()?;
            let packet = owner.packet(client.config().prompt_budget(6000))?;
            let design = packet.retained_draft(design_run, design_hash)?;
            let tasks = design.retained_tasks(tasks_run, tasks_hash)?;
            let inputs = tasks.assurance_inputs(6000)?;
            let run_id = review::new_run_id("feature_assurance");
            let spec = inputs.assurance_review_spec(&client, run_id.clone())?;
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
            let (path, hash, reviewed) = inputs.save_assurance(end?)?;
            self.emit(Event::Notice {level:if reviewed {NoticeLevel::Info}else{NoticeLevel::Warning},text:if reviewed {"Reviewed assurance draft saved. Its proof, promotion and plan blockers remain unresolved.".into()}else{"Assurance draft saved with its review findings; it needs attention before plan approval.".into()}});
            Ok(Outcome::FeatureAssuranceProposed {
                story: story.into(),
                run_id,
                path,
                hash,
                reviewed,
            })
        }
    }

    pub(crate) async fn propose_feature_assurance_classifications(
        &self,
        story: &str,
        design_run: &str,
        design_hash: &str,
        tasks_run: &str,
        tasks_hash: &str,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        #[cfg(not(unix))]
        {
            let _ = (story, design_run, design_hash, tasks_run, tasks_hash);
            Err(refused(
                "feature assurance source witnesses require a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let guard = self.begin()?;
            self.reload();
            let project = self.project().clone();
            let owner = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let client = self.client()?;
            let packet = owner.packet(client.config().prompt_budget(6000))?;
            let design = packet.retained_draft(design_run, design_hash)?;
            let tasks = design.retained_tasks(tasks_run, tasks_hash)?;
            let inputs = tasks.assurance_inputs(6000)?;
            let run_id = review::new_run_id("feature_assurance_classification");
            let spec = inputs.classification_review_spec(&client, run_id.clone())?;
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
            let (path, hash, reviewed) = inputs.save_classifications(end?)?;
            self.emit(Event::Notice {level:if reviewed {NoticeLevel::Info}else{NoticeLevel::Warning},text:if reviewed {"Reviewed surface classifications saved. Skill/guard selection, proof and plan approval remain separate.".into()}else{"Surface classifications saved with review findings; complete assurance is still required.".into()}});
            Ok(Outcome::FeatureAssuranceClassificationsProposed {
                story: story.into(),
                run_id,
                path,
                hash,
                reviewed,
            })
        }
    }

    pub(crate) async fn propose_feature_design(&self, story: &str) -> Result<Outcome, CoreError> {
        self.writable()?;
        #[cfg(not(unix))]
        {
            let _ = story;
            Err(refused(
                "feature design source witnesses require a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let guard = self.begin()?;
            self.reload();
            let project = self.project().clone();
            let approved = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let client = self.client()?;
            let packet = approved.packet(client.config().prompt_budget(6000))?;
            let run_id = review::new_run_id("feature_design");
            let spec = packet.review_spec(&client, run_id.clone())?;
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
            let (path, hash, reviewed) = packet.save_review(end?)?;
            self.emit(Event::Notice {
                level: if reviewed { NoticeLevel::Info } else { NoticeLevel::Warning },
                    text: if reviewed { "Reviewed feature LLD draft saved. Resolve its recorded blockers before implementation.".into() } else { "Feature LLD draft saved with its review findings; it needs attention before planning.".into() },
            });
            Ok(Outcome::FeatureDesignProposed {
                story: story.into(),
                run_id,
                path,
                hash,
                reviewed,
            })
        }
    }
}

impl Engine {
    pub(crate) async fn propose_feature_tasks(
        &self,
        story: &str,
        design_run: &str,
        design_hash: &str,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        #[cfg(not(unix))]
        {
            let _ = (story, design_run, design_hash);
            Err(refused(
                "feature task planning requires a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let guard = self.begin()?;
            self.reload();
            let project = self.project().clone();
            let approved = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let client = self.client()?;
            let packet = approved.packet(client.config().prompt_budget(6000))?;
            let retained = packet.retained_draft(design_run, design_hash)?;
            let run_id = review::new_run_id("feature_tasks");
            let spec = retained.task_review_spec(&client, run_id.clone())?;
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
            let (path, hash, reviewed) = retained.save_tasks(end?)?;
            self.emit(Event::Notice{level: if reviewed {NoticeLevel::Info} else {NoticeLevel::Warning}, text: if reviewed {"Reviewed feature task draft saved. Plan approval and assurance checks are still required.".into()} else {"Feature task draft needs attention before plan approval.".into()}});
            Ok(Outcome::FeatureTasksProposed {
                story: story.into(),
                run_id,
                path,
                hash,
                reviewed,
            })
        }
    }
}
