//! Source-boundary controls, not generated feature/LLD qualification.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{feature_design::ApprovedStory, planning::StoryDoc, project::Project};
use std::fs;

#[test]
fn classification_and_nested_question_scopes_require_original_frozen_inputs() {
    use qboot_core::execution::requires_frozen_inputs;
    for kind in ["feature_assurance_classification", "feature_question_unit"] {
        assert!(
            requires_frozen_inputs(kind, "feature-assurance-classification:STORY-001").unwrap(),
            "{kind}"
        );
        for wrong in [
            "sprint0",
            "feature-assurance:STORY-001",
            "feature-design:STORY-001",
            "feature-assurance-classification:STORY-01",
            "feature-assurance-classification:../STORY-001",
        ] {
            assert!(
                requires_frozen_inputs(kind, wrong).is_err(),
                "{kind}: {wrong}"
            );
        }
    }
    assert!(
        requires_frozen_inputs(
            "feature_design",
            "feature-assurance-classification:STORY-001"
        )
        .is_err()
    );
}

fn setup() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let project = Project::load(dir.path()).unwrap();
    (dir, project)
}

#[test]
fn an_approved_story_is_parsed_from_its_pinned_bytes_without_writes() {
    let (dir, project) = setup();
    let text = fs::read_to_string(dir.path().join("backlog/stories/STORY-001.md")).unwrap();
    let state = fs::read(dir.path().join(qboot_core::project::STATE)).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    assert_eq!(story.story().text, text);
    assert_eq!(story.story().acceptance[0].id, "AC1");
    assert_eq!(
        story.story(),
        &StoryDoc::read(&project, "STORY-001").unwrap()
    );
    assert_eq!(story.metadata_inputs().len(), 4);
    assert!(story.inputs().matches_fresh(dir.path()));
    story.require_current().unwrap();
    assert_eq!(
        fs::read(dir.path().join(qboot_core::project::STATE)).unwrap(),
        state
    );
}

#[test]
fn fresh_workspace_equality_cannot_admit_stale_loaded_intake() {
    let (dir, project) = setup();
    let path = dir.path().join(qboot_core::project::CONFIG);
    let mut table: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
    table["intake"]["name"] = "changed-after-loading".into();
    fs::write(path, toml::to_string(&table).unwrap()).unwrap();
    // This is the independently observed counterexample: StageInputs describes
    // current files but cannot bind the old Project's parsed intake/name.
    let naive = qboot_core::execution::StageInputs::capture(&project).unwrap();
    assert!(naive.matches_fresh(dir.path()));
    assert_ne!(project.name, Project::load(dir.path()).unwrap().name);
    assert!(ApprovedStory::resolve(&project, "STORY-001").is_err());
}

#[test]
fn even_semantically_unchanged_config_bytes_must_match_the_loaded_version() {
    let (dir, project) = setup();
    let path = dir.path().join(qboot_core::project::CONFIG);
    let text = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        format!("{text}\n# a different raw configuration version\n"),
    )
    .unwrap();
    let naive = qboot_core::execution::StageInputs::capture(&project).unwrap();
    assert!(naive.matches_fresh(dir.path()));
    assert_eq!(project.name, Project::load(dir.path()).unwrap().name);
    assert!(
        ApprovedStory::resolve(&project, "STORY-001").is_err(),
        "a canonicalized workspace token must not replace a mandatory loaded raw hash"
    );
}

#[test]
fn membership_approval_and_loaded_hashes_are_required() {
    for change in [
        "nonmember",
        "duplicate",
        "approval",
        "loaded",
        "parsed_name",
        "parsed_state",
    ] {
        let (_dir, mut project) = setup();
        let path = "backlog/stories/STORY-001.md";
        match change {
            "nonmember" => project.backlog.stories.clear(),
            "duplicate" => project
                .backlog
                .stories
                .push(project.backlog.stories[0].clone()),
            "approval" => {
                project
                    .state
                    .get_mut(qboot_core::Layer::Backlog)
                    .artifact_hashes
                    .remove(path);
            }
            "loaded" => {
                project.hashes.remove(path);
            }
            "parsed_name" => project.name = "a different in-memory name".into(),
            "parsed_state" => project.state.project.phase = "a different in-memory phase".into(),
            _ => unreachable!(),
        }
        assert!(
            ApprovedStory::resolve(&project, "STORY-001").is_err(),
            "{change}"
        );
    }
}

#[test]
fn retained_story_and_private_metadata_edits_refuse_without_recapture() {
    for rel in [
        "backlog/stories/STORY-001.md",
        qboot_core::project::CONFIG,
        qboot_core::project::STATE,
    ] {
        let (dir, project) = setup();
        let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        let path = dir.path().join(rel);
        let original = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{original}\n# outside edit\n")).unwrap();
        assert!(story.require_current().is_err(), "{rel}");
        assert!(
            fs::read_to_string(path)
                .unwrap()
                .ends_with("# outside edit\n")
        );
    }
}

#[test]
fn parsing_an_exact_buffer_preserves_crlf_and_does_not_read_current_disk() {
    let (dir, project) = setup();
    let path = dir.path().join("backlog/stories/STORY-001.md");
    let text = fs::read_to_string(&path).unwrap().replace('\n', "\r\n");
    let parsed = StoryDoc::parse("STORY-001", &text).unwrap();
    fs::write(path, "outside bytes, not a story").unwrap();
    assert_eq!(parsed.text, text);
    assert_eq!(parsed.acceptance[0].id, "AC1");
    assert!(StoryDoc::read(&project, "STORY-001").is_none());
    assert!(StoryDoc::parse("STORY-002", &text).is_none());
}

fn guard_spec(project: &Project) -> qboot_core::review::Spec<'_> {
    use qboot_model::ChatRequest;
    qboot_core::review::Spec {
        project,
        frozen_inputs: None,
        metadata_inputs: Default::default(),
        run_id: "feature-unbound".into(),
        kind: "feature_design",
        kind_text: "feature design",
        artifact: ".qboot/features/STORY-001/proposal.json".into(),
        author_role: "interviewer".into(),
        scope: "feature-design:STORY-001".into(),
        project_name: project.name.clone(),
        max_attempts: 2,
        author: ChatRequest {
            role: "interviewer".into(),
            system: "Propose a design.".into(),
            user: "Approved story.".into(),
            schema: Some("question_batch".into()),
            temperature: 0.2,
            max_tokens: 1000,
        },
        repairer: qboot_core::prompts::Prompt::parse(
            "repairer.md",
            "+++\nrole='repairer'\n+++\nRepair.\n=== TASK ===\nRepair.\n",
        )
        .unwrap(),
        repair_temperature: 0.2,
        budget: 4000,
        repair_budget: 4000,
        input_limit: None,
        inputs: "Approved story.".into(),
        author_admission: None,
        precheck: Box::new(|_| vec![]),
        verify: Box::new(|_| vec![]),
        critique: None,
        resume: None,
        resume_by_user: false,
        repair_first: vec![],
        code_evidence: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unbound_feature_review_refuses_before_its_author_request() {
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario};
    use std::sync::Arc;
    let (_dir, project) = setup();
    let server = MockServer::start(Scenario::new(vec![])).await.unwrap();
    let client = Client::new(
        ModelConfig {
            base_url: server.base_url(),
            ..Default::default()
        },
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin().unwrap()),
    )
    .unwrap();
    let spec = guard_spec(&project);
    let out = qboot_core::review::run(
        &client,
        spec,
        &Default::default(),
        tokio_util::sync::CancellationToken::new(),
        &|_| {},
    )
    .await;
    assert!(
        matches!(out, Err(qboot_core::error::CoreError::Refused(_))),
        "an unwitnessed feature draft must refuse before contacting its author"
    );
    assert!(server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resumed_feature_reviews_cannot_change_their_identity_or_input_witnesses() {
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario};
    use std::sync::Arc;
    let (_dir, project) = setup();
    let server = MockServer::start(Scenario::new(vec![])).await.unwrap();
    let client = Client::new(
        ModelConfig {
            base_url: server.base_url(),
            ..Default::default()
        },
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin().unwrap()),
    )
    .unwrap();
    for change in [
        "namespace",
        "story",
        "artifact",
        "run",
        "metadata",
        "workspace",
        "author",
        "spec namespace",
        "unchanged",
    ] {
        let mut spec = guard_spec(&project);
        spec.frozen_inputs = Some(qboot_core::execution::StageInputs::capture(&project).unwrap());
        let mut ledger: qboot_core::review::Ledger = serde_json::from_value(serde_json::json!({
            "runId":spec.run_id, "artifact":spec.artifact, "kind":spec.kind,
            "authorRole":spec.author_role, "scope":spec.scope,
            "startedAt":"2026-11-07T00:00:00Z", "maxAttempts":2,
            "attempts":[], "status":"needs_human"
        }))
        .unwrap();
        ledger.frozen_inputs = spec.frozen_inputs.clone();
        match change {
            "namespace" => {
                ledger.kind = "question_batch".into();
                ledger.scope = "vision".into();
            }
            "story" => ledger.scope = "feature-design:STORY-002".into(),
            "artifact" => ledger.artifact = "docs/architecture.md".into(),
            "run" => ledger.run_id = "a-different-review".into(),
            "metadata" => {
                ledger
                    .metadata_inputs
                    .insert("docs/prior-input.md".into(), "absent".into());
            }
            "workspace" => ledger.frozen_inputs = None,
            "author" => ledger.author_role = "some-other-author".into(),
            "spec namespace" => {
                spec.kind = "question_batch";
                spec.scope = "vision".into();
            }
            "unchanged" => {}
            _ => unreachable!(),
        }
        spec.resume = Some((ledger, serde_json::json!({})));
        spec.resume_by_user = true;
        let out = qboot_core::review::run(
            &client,
            spec,
            &Default::default(),
            tokio_util::sync::CancellationToken::new(),
            &|_| {},
        )
        .await;
        if change == "unchanged" {
            assert!(matches!(out, Ok(qboot_core::review::End::Accepted { .. })));
        } else {
            assert!(
                matches!(out, Err(qboot_core::error::CoreError::Refused(_))),
                "{change}"
            );
        }
    }
    assert!(server.requests().is_empty());
}
