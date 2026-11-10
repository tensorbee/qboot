//! Source-bound mechanical admission only; scripted parent reviews are controls.
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guard_relevance_binds_the_selected_definition_sources_and_status() {
    let f = fixture(super::guard_budget::setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let outcome = f.classify().await.unwrap();
    assert_eq!(outcome["reviewed"], true);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let retained = inputs
        .retained_classifications(
            outcome["runId"].as_str().unwrap(),
            outcome["hash"].as_str().unwrap(),
        )
        .unwrap();
    let surface = retained
        .surface_inputs("tmp:001", "src/lib.rs", 6000)
        .unwrap();
    let guard = surface
        .guard_focus_inputs("arithmetic-contract", 6000)
        .unwrap();
    let base = json!({"guard_id":"arithmetic-contract",
        "definition_sha256":guard.body()["guard_focus"]["definition_sha256"],
        "applicability":"applicable", "traces":["R-CON-001"],
        "reason":"The declared arithmetic guard is relevant to this production path.",
        "citations":f.expected["surfaces"][0]["citations"], "questions":[]});
    assert!(guard.check(&base).is_empty());
    let mut wrong = base.clone();
    wrong["guard_id"] = json!("another-guard");
    assert!(
        !guard.check(&wrong).is_empty(),
        "A valid shape cannot borrow another guard identity."
    );
    let question = json!({
        "question":"Should the declared guard scope include this path?",
        "options":["Keep the declared scope", "Propose a reviewed scope change"],
        "proposed_default":"Keep the declared scope",
        "recommendation_reason":"Preserve the declaration until the scope change is reviewed.",
        "why":"The proposal cannot establish whether the additional scope is intended."});
    let mut no = base.clone();
    no["applicability"] = json!("not_applicable");
    no["traces"] = json!([]);
    assert!(guard.check(&no).is_empty());
    let mut uncertain = no.clone();
    uncertain["applicability"] = json!("uncertain");
    uncertain["questions"] = json!([question.clone()]);
    assert!(guard.check(&uncertain).is_empty());
    let checker_hash =
        guard.body()["inputs"]["guards"][0]["definition"]["checker_files"][0]["sha256"].clone();
    assert_ne!(checker_hash, base["definition_sha256"]);
    for (pointer, value) in [
        ("/definition_sha256", json!("a".repeat(64))),
        ("/definition_sha256", checker_hash),
        ("/traces", json!([])),
        ("/traces", json!(["R-CON-999"])),
        ("/traces", json!(["A-STY-001"])),
        ("/traces", json!(["R-CON-001", "R-CON-001"])),
        ("/questions", json!([question.clone()])),
        ("/reason", json!("   ")),
        ("/citations/0/sha256", json!("a".repeat(64))),
        ("/citations/0/basis", json!("observed")),
        (
            "/citations/0/quote",
            json!("Invented source permission that is absent."),
        ),
    ] {
        let mut invalid = base.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(
            !guard.check(&invalid).is_empty(),
            "Refuse the changed binding at {pointer}."
        );
    }
    for status in ["not_applicable", "uncertain"] {
        let mut invalid = base.clone();
        invalid["applicability"] = json!(status);
        assert!(
            !guard.check(&invalid).is_empty(),
            "Non-applicable statuses cannot retain selected traces."
        );
    }
    let mut unanswered = uncertain.clone();
    unanswered["questions"] = json!([]);
    assert!(!guard.check(&unanswered).is_empty());
    let mut invented_default = uncertain;
    invented_default["questions"][0]["proposed_default"] = json!("Use an unoffered policy");
    assert!(!guard.check(&invented_default).is_empty());
    let mut authority = base;
    authority["promoted"] = json!(true);
    assert!(!guard.check(&authority).is_empty());
    guard.require_current().unwrap();
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
