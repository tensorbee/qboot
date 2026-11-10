//! Complete Engine-derived population inspection; no applicability or authority.
use super::*;
use std::collections::BTreeMap;
const SKILL: &str = "# Rust arithmetic\n\nKeep the exact add interface and both overflow modes.\n";
fn setup(root: &Path) {
    super::guard_budget::setup(root);
    fs::write(root.join(".qboot/skills/rust.md"), SKILL).unwrap();
    fs::write(root.join(".qboot/skills/registry.toml"), toml::to_string(&json!({
        "version":1,"skills":[{"id":"rust-boundary","path":".qboot/skills/rust.md",
        "sha256":qboot_core::hash::sha256_hex(SKILL.as_bytes()),"technology":"rust","traces":["R-CON-001"]}]
    })).unwrap()).unwrap();
}
fn request(f: &Fixture, classified: &Value, limit: u32) -> Value {
    json!({"type":"prepare_feature_applicability_population","story":"STORY-001",
    "designRunId":f.design_run,"designHash":f.design_hash,
    "tasksRunId":f.tasks_run,"tasksHash":f.tasks_hash,
    "classificationsRunId":classified["runId"],"classificationsHash":classified["hash"],"unitLimit":limit})
}
fn tree(root: &Path, at: &Path, out: &mut BTreeMap<String, (Vec<u8>, u32)>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        let m = fs::symlink_metadata(&path).unwrap();
        assert!(!m.is_symlink());
        let key = path
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        if m.is_dir() {
            out.insert(format!("{key}/"), (vec![], m.permissions().mode()));
            tree(root, &path, out);
        } else {
            out.insert(key, (fs::read(&path).unwrap(), m.permissions().mode()));
        }
    }
}
fn body(outcome: &Value) -> Value {
    assert_eq!(outcome["type"], "feature_applicability_population_prepared");
    let raw = outcome["bodyJson"].as_str().unwrap();
    assert_eq!(
        outcome["populationHash"],
        qboot_core::hash::sha256_hex(raw.as_bytes())
    );
    serde_json::from_str(raw).unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_original_surface_and_observed_registry_entry_is_bound_without_writes() {
    let f = fixture(setup, |_, mut expected| {
        // Model ordering must not redefine the original required population.
        expected["surfaces"].as_array_mut().unwrap().reverse();
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    assert_eq!(classified["reviewed"], true);
    let original = f.record(&classified);
    let inspector = Engine::open(f.dir.path(), true).unwrap();
    inspector.set_model(None);
    f.engine.set_model(None);
    let mut before = BTreeMap::new();
    tree(f.dir.path(), f.dir.path(), &mut before);
    for engine in [&inspector, &f.engine] {
        let command: Command = serde_json::from_value(request(&f, &classified, u32::MAX))
            .expect("A pure complete-population inspection must exist.");
        let outcome = serde_json::to_value(engine.run(command).await.unwrap()).unwrap();
        let data = body(&outcome);
        assert_eq!(data["protocol"], "qboot-applicability-population-v1");
        assert_eq!(data["authority"], "inspection_only");
        assert_eq!(outcome["unitLimit"], 4096);
        assert_eq!(outcome["unitCount"], 4);
        assert_eq!(
            data["source"],
            json!({"path":classified["path"],"sha256":classified["hash"]})
        );
        let units = data["units"].as_array().unwrap();
        let actual: Vec<_> = units
            .iter()
            .map(|r| {
                (
                    r["task_key"].as_str().unwrap(),
                    r["path"].as_str().unwrap(),
                    r["kind"].as_str().unwrap(),
                    r["id"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            actual,
            vec![
                ("tmp:001", "src/lib.rs", "skill", "rust-boundary"),
                ("tmp:001", "src/lib.rs", "guard", "arithmetic-contract"),
                ("tmp:001", "tests/arithmetic.rs", "skill", "rust-boundary"),
                (
                    "tmp:001",
                    "tests/arithmetic.rs",
                    "guard",
                    "arithmetic-contract"
                ),
            ]
        );
        assert!(data["missing_registries"].as_array().unwrap().is_empty());
        assert!(data["unresolved_questions"].as_array().unwrap().is_empty());
        assert!(!data["blockers"].as_array().unwrap().is_empty());
        for row in units {
            assert_eq!(row["status"], "unreviewed");
            for field in ["task", "classification", "registry"] {
                let reference = &row[field];
                let value = original
                    .pointer(reference["pointer"].as_str().unwrap())
                    .unwrap();
                assert_eq!(
                    reference["value_sha256"],
                    qboot_core::review::artifact_hash(value)
                );
                if field == "task" {
                    assert_eq!(reference["pointer"], "/inputs/tasks/tasks/0");
                    assert_eq!(value, &input_fixture()["tasks"]["tasks"][0]);
                } else if field == "classification" {
                    assert_eq!(value["task_key"], row["task_key"]);
                    assert_eq!(value["path"], row["path"]);
                } else {
                    assert_eq!(value["definition"]["id"], row["id"]);
                }
            }
        }
        let lower: Command = serde_json::from_value(request(&f, &classified, 3)).unwrap();
        assert!(
            engine.run(lower).await.is_err(),
            "Never return a partial population for a lower limit."
        );
    }
    let mut after = BTreeMap::new();
    tree(f.dir.path(), f.dir.path(), &mut after);
    assert_eq!(
        before, after,
        "No recovery, permission repair, models, identities or writes in either window."
    );
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn empty_and_missing_registries_remain_distinct_without_any_coverage_claim() {
    for missing in [false, true] {
        let f = fixture(
            |root| {
                if missing {
                    for name in ["skills", "guards"] {
                        fs::remove_file(root.join(format!(".qboot/{name}/registry.toml"))).unwrap();
                    }
                }
            },
            |_, expected| {
                let mut calls = vec![call("assurance-classifier", &expected)];
                calls.extend(classification_critics());
                calls
            },
        )
        .await;
        let classified = f.classify().await.unwrap();
        let original = f.record(&classified);
        f.engine.set_model(None);
        let command: Command = serde_json::from_value(request(&f, &classified, 0))
            .expect("Population inspection exists.");
        let outcome = serde_json::to_value(f.engine.run(command).await.unwrap()).unwrap();
        let data = body(&outcome);
        assert_eq!(outcome["unitCount"], 0);
        assert_eq!(data["authority"], "inspection_only");
        assert!(data["units"].as_array().unwrap().is_empty());
        assert_eq!(
            data["missing_registries"],
            original["inputs"]["missing_registries"]
        );
        assert_eq!(
            data["missing_registries"].as_array().unwrap().len(),
            if missing { 2 } else { 0 }
        );
        assert!(!data["blockers"].as_array().unwrap().is_empty());
        assert!(data.get("approved").is_none());
        assert!(data.get("complete").is_none());
        assert!(data.get("proof").is_none());
        assert_eq!(f.server.requests().len(), 18);
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unanswered_classification_questions_keep_exact_source_identity_and_no_answer() {
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &question_candidate(expected))];
        calls.extend(classification_critics());
        calls.push(call("assurance-question-projector", &passing_projection()));
        calls.push(call(
            "assurance-classification-question-reviewer",
            &json!({"lens":"prose","findings":[]}),
        ));
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    if let Some(path) = std::env::var_os("QBOOT_POPULATION_QUESTION_CAPTURE") {
        let path = std::path::PathBuf::from(path);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("outcome.json"),
            serde_json::to_vec_pretty(&classified).unwrap(),
        )
        .unwrap();
        fs::write(
            path.join("record.json"),
            serde_json::to_vec_pretty(&f.record(&classified)).unwrap(),
        )
        .unwrap();
        for entry in fs::read_dir(f.dir.path().join(".qboot/log/calls")).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), path.join(entry.file_name())).unwrap();
        }
    }
    assert_eq!(classified["reviewed"], true);
    let original = f.record(&classified);
    f.engine.set_model(None);
    let command: Command = serde_json::from_value(request(&f, &classified, 4096))
        .expect("Population inspection exists.");
    let outcome = serde_json::to_value(f.engine.run(command).await.unwrap()).unwrap();
    let data = body(&outcome);
    let refs = data["unresolved_questions"].as_array().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0]["pointer"], "/candidate/questions/0");
    assert_eq!(
        refs[0]["value_sha256"],
        qboot_core::review::artifact_hash(&original["candidate"]["questions"][0])
    );
    assert_eq!(data["surfaces"][0]["domains"], json!(["unknown"]));
    assert!(data["blockers"].as_array().unwrap().len() > 1);
    assert!(data.get("answer").is_none());
    assert_eq!(f.server.requests().len(), 20);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn held_population_refuses_outside_bytes_and_modes_without_rebasing_source_values() {
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    assert_eq!(classified["reviewed"], true);
    f.engine.set_model(None);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let classified_inputs = inputs
        .retained_classifications(
            classified["runId"].as_str().unwrap(),
            classified["hash"].as_str().unwrap(),
        )
        .unwrap();
    let population = classified_inputs.applicability_population(4096).unwrap();
    population.require_current().unwrap();
    let original = population.body().clone();
    let source = serde_json::to_value(population.source_record()).unwrap();
    assert_eq!(source, f.record(&classified));
    for (relative, mode_only) in [
        (classified["path"].as_str().unwrap(), false),
        (classified["path"].as_str().unwrap(), true),
        (".qboot/skills/rust.md", false),
        (".qboot/skills/rust.md", true),
        (".qboot/guards/registry.toml", false),
        (".qboot/guards/registry.toml", true),
        ("src/lib.rs", false),
        ("src/lib.rs", true),
    ] {
        let path = f.dir.path().join(relative);
        let bytes = fs::read(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        let changed_mode = (mode & 0o777) ^ 0o040;
        if mode_only {
            fs::set_permissions(&path, fs::Permissions::from_mode(changed_mode)).unwrap();
        } else {
            let mut changed = bytes.clone();
            changed.extend_from_slice(b"\nAn outside change.\n");
            fs::write(&path, &changed).unwrap();
        }
        assert!(
            population.require_current().is_err(),
            "{relative}, mode_only={mode_only}"
        );
        assert_eq!(
            population.body(),
            &original,
            "Never silently rebase a held population."
        );
        assert_eq!(
            serde_json::to_value(population.source_record()).unwrap(),
            source
        );
        if mode_only {
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                changed_mode,
                "Never repair permissions during inspection."
            );
        }
        fs::write(&path, &bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        population.require_current().unwrap();
    }
    assert_eq!(f.server.requests().len(), 18);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
