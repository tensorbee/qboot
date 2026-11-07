//! Feature LLD proposals use their own private immutable records. The existing
//! story-refinement path writes backlog and is deliberately not used here.
use super::*;

impl Engine {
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
