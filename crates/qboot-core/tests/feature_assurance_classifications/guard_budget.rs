//! A guard-bearing feature must keep full source meaning under actual call caps.
use super::*;
pub(super) fn setup(root: &Path) {
    fs::create_dir_all(root.join("scripts")).unwrap();
    fs::create_dir_all(root.join("fixtures/guard")).unwrap();
    let checker = "# Observed fixture checker; not executed or qualified by inspection.\n";
    fs::write(root.join("scripts/arithmetic_guard.py"), checker).unwrap();
    fs::write(
        root.join("fixtures/guard/positive.txt"),
        "positive fixture\n",
    )
    .unwrap();
    fs::write(
        root.join("fixtures/guard/negative.txt"),
        "negative fixture\n",
    )
    .unwrap();
    let definition = json!({"id":"arithmetic-contract","purpose":"Check the approved arithmetic contract.",
        "domains":["quality"],"traces":["R-CON-001"],
        "checker_files":[{"path":"scripts/arithmetic_guard.py","sha256":qboot_core::hash::sha256_hex(checker.as_bytes())}],
        "command":["python3","scripts/arithmetic_guard.py","@subjects"],
        "self_test":["python3","scripts/arithmetic_guard.py","--self-test"],
        "subjects":["src/lib.rs"],"positive_inputs":["fixtures/guard/positive.txt"],
        "negative_inputs":["fixtures/guard/negative.txt"],"trigger_inputs":["docs/contracts/arithmetic.md"]});
    fs::write(
        root.join(".qboot/guards/registry.toml"),
        toml::to_string(&json!({"version":1,"guards":[definition]})).unwrap(),
    )
    .unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_guard_keeps_complete_classification_inputs_within_each_request_limit() {
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let result = f.classify().await;
    if let Ok(path) = std::env::var("QBOOT_CAPTURE_GUARD_CLASSIFICATION") {
        fs::write(
            path,
            serde_json::to_vec_pretty(&classification_call_logs(&f, "assurance-classifier"))
                .unwrap(),
        )
        .unwrap();
    }
    let result=result.expect("The complete original guard-bearing classification must fit without truncation or a higher cap.");
    assert_eq!(result["reviewed"], true);
    let record = f.record(&result);
    assert_eq!(record["candidate"], f.expected);
    // Invert only the enumerated engine annotations/producer handles. Any lost
    // source string, declaration, task field or observed population still fails
    // the final whole-value comparison; no domain field is restored here.
    let original = &record["inputs"];
    let mut restored = record["model_inputs"].clone();
    assert_eq!(restored["protocol"], "qboot-assurance-model-inputs-v3");
    assert!(restored.get("original_inputs_sha256").is_none());
    restored["protocol"] = original["protocol"].clone();
    for field in [
        "task_source",
        "design_source",
        "scope",
        "missing_registries",
    ] {
        assert!(restored.get(field).is_none(), "{field}");
        restored[field] = original[field].clone();
    }
    for (n, row) in restored["planned_surfaces"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        for field in ["kind", "classification"] {
            assert!(row.get(field).is_none());
            row[field] = original["planned_surfaces"][n][field].clone();
        }
    }
    for (n, guard) in restored["guards"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        assert_eq!(guard["proof"], "not_established");
        guard["proof"] = original["guards"][n]["proof"].clone();
    }
    let sources = &mut restored["feature_sources"];
    let original_sources = &original["feature_sources"];
    for field in [
        "scope",
        "protocol",
        "question_provenance",
        "sources",
        "approved_versions",
    ] {
        assert!(sources.get(field).is_none(), "{field}");
        sources[field] = original_sources[field].clone();
    }
    assert_eq!(
        sources["approved_story_source"]["path"],
        "backlog/stories/STORY-001.md"
    );
    assert_eq!(
        sources["approved_story_source"]["sha256"],
        qboot_core::hash::sha256_hex(
            original_sources["approved_story"]
                .as_str()
                .unwrap()
                .as_bytes()
        )
    );
    assert_eq!(sources["approved_story_source"]["basis"], "approved");
    sources
        .as_object_mut()
        .unwrap()
        .remove("approved_story_source");
    for field in [
        "approved_documents",
        "repository_sources",
        "manifest_declarations",
        "guidance",
        "assurance_registries",
    ] {
        assert_eq!(
            sources[field].as_array().unwrap().len(),
            original_sources[field].as_array().unwrap().len()
        );
        for (n, row) in sources[field]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            let before = &original_sources[field][n];
            if let Some(text) = before["text"].as_str() {
                assert_eq!(row["sha256"], qboot_core::hash::sha256_hex(text.as_bytes()));
                assert_eq!(
                    row["basis"],
                    if field == "approved_documents" {
                        "approved"
                    } else {
                        "observed"
                    }
                );
                for added in ["sha256", "basis"] {
                    if let Some(value) = before.get(added) {
                        row[added] = value.clone();
                    } else {
                        row.as_object_mut().unwrap().remove(added);
                    }
                }
            }
            if field == "assurance_registries" {
                assert!(row.get("evidence").is_none());
                row["evidence"] = before["evidence"].clone();
                assert!(row.get("classification").is_none());
                row["classification"] = before["classification"].clone();
            }
        }
    }
    assert_eq!(
        &restored, original,
        "No normative or observed data may be lost or rewritten."
    );
    for request in &f.server.requests()[12..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn held_guard_focus_obeys_its_own_bound_and_refuses_byte_or_mode_rebasing() {
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let classification = f.classify().await.unwrap();
    assert_eq!(classification["reviewed"], true);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let classified = inputs
        .retained_classifications(
            classification["runId"].as_str().unwrap(),
            classification["hash"].as_str().unwrap(),
        )
        .unwrap();
    let surface = classified
        .surface_inputs("tmp:001", "src/lib.rs", 6000)
        .unwrap();
    let focused = surface
        .guard_focus_inputs("arithmetic-contract", 6000)
        .unwrap();
    assert!(focused.tokens() > surface.tokens());
    assert!(
        surface
            .guard_focus_inputs("arithmetic-contract", focused.tokens() - 1)
            .is_err()
    );
    assert_eq!(
        surface
            .guard_focus_inputs("arithmetic-contract", focused.tokens())
            .unwrap()
            .body(),
        focused.body()
    );
    let original = focused.body().clone();
    for name in [
        "scripts/arithmetic_guard.py",
        "fixtures/guard/negative.txt",
        ".qboot/guards/registry.toml",
    ] {
        let path = f.dir.path().join(name);
        let before = fs::read(&path).unwrap();
        fs::write(&path, [before.as_slice(), b"\n# outside change\n"].concat()).unwrap();
        assert!(focused.require_current().is_err(), "{name}");
        assert!(
            surface
                .guard_focus_inputs("arithmetic-contract", 6000)
                .is_err(),
            "No fresh rebase: {name}"
        );
        assert_eq!(focused.body(), &original);
        fs::write(path, before).unwrap();
        focused.require_current().unwrap();
    }
    let path = f.dir.path().join("scripts/arithmetic_guard.py");
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode ^ 0o100)).unwrap();
    assert!(focused.require_current().is_err());
    assert!(
        surface
            .guard_focus_inputs("arithmetic-contract", 6000)
            .is_err()
    );
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    focused.require_current().unwrap();
    assert_eq!(focused.body(), &original);
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
