//! Internal read-only inspection; never run publication recovery or a model.
use super::*;
use crate::engine::Command;

impl Engine {
    pub(crate) fn prepare_feature_guard_inputs(
        &self,
        command: &Command,
    ) -> Result<Outcome, CoreError> {
        #[cfg(not(unix))]
        {
            let _ = command;
            Err(refused(
                "feature assurance source witnesses require a supported Unix platform",
            ))
        }
        #[cfg(unix)]
        {
            let Command::PrepareFeatureGuardInputs {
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
                token_budget,
            } = command
            else {
                return Err(refused("guard inspection requires its exact command"));
            };
            let _publication = self
                .inner
                .publication
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            // Loading files is deliberate. reload/recover would be a different,
            // potentially mutating operation, including in a writable window.
            let project = Project::load(self.root())?;
            if self.project().catalogue.is_some() && project.catalogue.is_none() {
                return Err(refused("active artefact catalogue authority disappeared"));
            }
            let owner = crate::feature_design::ApprovedStory::resolve(&project, story)?;
            let packet = owner.packet(12000)?;
            let design = packet.retained_draft(design_run_id, design_hash)?;
            let tasks = design.retained_tasks(tasks_run_id, tasks_hash)?;
            let inputs = tasks.assurance_inputs(6000)?;
            let classification =
                inputs.retained_classifications(classifications_run_id, classifications_hash)?;
            let surface = classification.surface_inputs(task_key, path, *token_budget)?;
            let focused = surface.guard_focus_inputs(guard_id, *token_budget)?;
            let body_json = focused.body().to_string();
            focused.require_current()?;
            Ok(Outcome::FeatureGuardInputsPrepared {
                story: story.clone(),
                task_key: task_key.clone(),
                path: path.clone(),
                guard_id: guard_id.clone(),
                packet_hash: crate::hash::sha256_hex(body_json.as_bytes()),
                body_json,
                packet_tokens: focused.tokens(),
                packet_budget: (*token_budget).min(6000),
            })
        }
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn guard_inspection_preserves_a_known_catalogue_authority_anchor() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        engine.inner.project.write().unwrap().catalogue =
            Some(crate::knowledge::catalogue::Catalogue::default());
        let state = std::fs::read(dir.path().join(STATE)).unwrap();
        let ids = std::fs::read(dir.path().join(crate::project::IDS)).unwrap();
        let error = engine
            .run(Command::PrepareFeatureGuardInputs {
                story: "STORY-001".into(),
                design_run_id: "missing".into(),
                design_hash: "0".repeat(64),
                tasks_run_id: "missing".into(),
                tasks_hash: "0".repeat(64),
                classifications_run_id: "missing".into(),
                classifications_hash: "0".repeat(64),
                task_key: "tmp:001".into(),
                path: "src/lib.rs".into(),
                guard_id: "missing".into(),
                token_budget: 6000,
            })
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("catalogue authority disappeared"),
            "{error}"
        );
        assert_eq!(std::fs::read(dir.path().join(STATE)).unwrap(), state);
        assert_eq!(
            std::fs::read(dir.path().join(crate::project::IDS)).unwrap(),
            ids
        );
    }
}
