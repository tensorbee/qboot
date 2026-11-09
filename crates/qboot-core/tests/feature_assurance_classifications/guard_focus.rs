//! Read-only guard focus is not applicability, proof, promotion or plan authority.
use super::*;

fn setup(root: &Path) {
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
fn tree(root: &Path, dir: &Path, result: &mut std::collections::BTreeMap<String, (Vec<u8>, u32)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let metadata = fs::symlink_metadata(&path).unwrap();
        assert!(!metadata.is_symlink());
        let key = path
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        if metadata.is_dir() {
            result.insert(
                format!("{key}/"),
                (Vec::new(), metadata.permissions().mode()),
            );
            tree(root, &path, result);
        } else {
            result.insert(
                key,
                (fs::read(path).unwrap(), metadata.permissions().mode()),
            );
        }
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inspection_keeps_the_whole_guard_and_task_without_model_or_writes() {
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    assert_eq!(classified["reviewed"], true);
    let inspector = Engine::open(f.dir.path(), true).unwrap();
    inspector.set_model(None);
    f.engine.set_model(None);
    let mut before = std::collections::BTreeMap::new();
    tree(f.dir.path(), f.dir.path(), &mut before);
    let request = json!({"type":"prepare_feature_guard_inputs","story":"STORY-001",
        "designRunId":f.design_run,"designHash":f.design_hash,"tasksRunId":f.tasks_run,"tasksHash":f.tasks_hash,
        "classificationsRunId":classified["runId"],"classificationsHash":classified["hash"],
        "taskKey":"tmp:001","path":"src/lib.rs","guardId":"arithmetic-contract","tokenBudget":u32::MAX});
    for engine in [&inspector, &f.engine] {
        let command: Command = serde_json::from_value(request.clone())
            .expect("The Engine must support pure guard input inspection.");
        let result = serde_json::to_value(engine.run(command).await.unwrap()).unwrap();
        assert_eq!(result["type"], "feature_guard_inputs_prepared");
        let body: Value = serde_json::from_str(result["bodyJson"].as_str().unwrap()).unwrap();
        assert_eq!(body["inputs"], f.record(&classified)["model_inputs"]);
        let focus = &body["guard_focus"];
        assert_eq!(focus["id"], "arithmetic-contract");
        let guard = body.pointer(focus["pointer"].as_str().unwrap()).unwrap();
        assert_eq!(guard, &body["inputs"]["guards"][0]);
        assert_eq!(
            focus["value_sha256"],
            qboot_core::review::artifact_hash(guard)
        );
        assert_eq!(
            focus["definition_sha256"],
            qboot_core::review::artifact_hash(&guard["definition"])
        );
        let task = body
            .pointer(body["task_obligations"]["pointer"].as_str().unwrap())
            .unwrap();
        assert_eq!(task, &input_fixture()["tasks"]["tasks"][0]);
        assert_eq!(
            body["task_obligations"]["value_sha256"],
            qboot_core::review::artifact_hash(task)
        );
        assert_eq!(body["authority"], "proposal_inputs_only");
        assert_eq!(result["packetBudget"], 6000);
        assert!(result["packetTokens"].as_u64().unwrap() <= 6000);
        assert_eq!(
            result["packetHash"],
            qboot_core::hash::sha256_hex(result["bodyJson"].as_str().unwrap().as_bytes())
        );
        for (key, value) in [
            ("guardId", json!("missing")),
            ("taskKey", json!("tmp:other")),
            ("path", json!("../src/lib.rs")),
            ("tokenBudget", json!(1)),
            ("classificationsHash", json!("0".repeat(64))),
        ] {
            let mut bad = request.clone();
            bad[key] = value;
            assert!(
                engine
                    .run(serde_json::from_value(bad).unwrap())
                    .await
                    .is_err(),
                "{key}"
            );
        }
    }
    let mut after = std::collections::BTreeMap::new();
    tree(f.dir.path(), f.dir.path(), &mut after);
    assert_eq!(
        before, after,
        "No recovery, writes, ID allocation or mode repair in either window."
    );
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_assurance_budget_uses_compact_json_without_losing_guard_sources() {
    let f = fixture(setup, |_, _| vec![]).await;
    let mut before = std::collections::BTreeMap::new();
    tree(f.dir.path(), f.dir.path(), &mut before);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks
        .assurance_inputs(6000)
        .expect("A complete compact guard packet must fit without increasing the hard limit.");
    let compact = inputs.body().to_string();
    assert_eq!(
        inputs.tokens(),
        qboot_model::tokens::estimate(&compact).tokens
    );
    assert!(inputs.tokens() <= 6000);
    assert!(
        qboot_model::tokens::estimate(&serde_json::to_string_pretty(inputs.body()).unwrap()).tokens
            > 6000
    );
    assert_eq!(inputs.body()["feature_sources"], *packet.body());
    assert_eq!(inputs.body()["tasks"], input_fixture()["tasks"]);
    assert_eq!(inputs.body()["design"], input_fixture()["design"]);
    let registry: Value = toml::from_str(
        &fs::read_to_string(f.dir.path().join(".qboot/guards/registry.toml")).unwrap(),
    )
    .unwrap();
    let guard = &inputs.body()["guards"][0];
    assert_eq!(guard["definition"], registry["guards"][0]);
    for field in [
        "observed_subjects",
        "positive_inputs",
        "negative_inputs",
        "checker_inputs",
        "trigger_inputs",
    ] {
        assert_eq!(guard[field].as_object().unwrap().len(), 1, "{field}");
    }
    assert_eq!(
        serde_json::from_str::<Value>(&compact).unwrap(),
        *inputs.body()
    );
    assert!(tasks.assurance_inputs(inputs.tokens() - 1).is_err());
    assert!(tasks.assurance_inputs(0).is_err());
    assert_eq!(
        tasks.assurance_inputs(inputs.tokens()).unwrap().body(),
        inputs.body()
    );
    assert!(tasks.assurance_inputs(u32::MAX).unwrap().tokens() <= 6000);
    let mut after = std::collections::BTreeMap::new();
    tree(f.dir.path(), f.dir.path(), &mut after);
    assert_eq!(before, after);
    assert_eq!(f.server.requests().len(), 12);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
