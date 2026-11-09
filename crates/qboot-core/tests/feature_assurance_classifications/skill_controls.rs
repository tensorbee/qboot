//! New-stage controls; real Engine/model protocol, controlled replies only.
use super::*;

fn setup(root: &Path) {
    let skill =
        "# Rust arithmetic\n\nKeep the exact add signature and both approved overflow modes.\n";
    let hash = qboot_core::hash::sha256_hex(skill.as_bytes());
    fs::write(root.join(".qboot/skills/rust.md"), skill).unwrap();
    fs::write(root.join(".qboot/skills/registry.toml"), toml::to_string(&json!({
        "version":1,"skills":[{"id":"rust-boundary","path":".qboot/skills/rust.md","sha256":hash,"technology":"rust","traces":["R-CON-001"]}]
    })).unwrap()).unwrap();
}
fn choice() -> Value {
    let skill =
        "# Rust arithmetic\n\nKeep the exact add signature and both approved overflow modes.\n";
    json!({"skill_id":"rust-boundary","sha256":qboot_core::hash::sha256_hex(skill.as_bytes()),
        "applicability":"not_applicable","clauses":[],"reason":"No clauses are selected in this controlled proposal.",
        "citations":[input_fixture()["design"]["citations"][0]],"questions":[]})
}
fn whole_reviews() -> Vec<ScriptedCall> {
    ["faithfulness", "gaps", "scope", "testability", "prose"]
        .iter()
        .map(|lens| {
            call(
                "assurance-skill-reviewer",
                &json!({"lens":lens,"findings":[]}),
            )
        })
        .collect()
}
fn command(f: &Fixture, classification: &Value) -> Command {
    Command::ProposeFeatureSkillApplicability {
        story: "STORY-001".into(),
        design_run_id: f.design_run.clone(),
        design_hash: f.design_hash.clone(),
        tasks_run_id: f.tasks_run.clone(),
        tasks_hash: f.tasks_hash.clone(),
        classifications_run_id: classification["runId"].as_str().unwrap().into(),
        classifications_hash: classification["hash"].as_str().unwrap().into(),
        task_key: "tmp:001".into(),
        path: "src/lib.rs".into(),
        skill_id: "rust-boundary".into(),
    }
}

fn projection() -> Value {
    json!({"question_checks":[{"question_path":"/questions/0","primary_axis":"Apply this skill?",
        "options":[{"index":0,"primary_answer":["Apply it"],"extra_commitments":[]},{"index":1,"primary_answer":["Leave it unused"],"extra_commitments":[]}],
        "ruling":"pass","explanation":"Each choice answers whether this skill applies."}]})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uncertain_skill_has_two_independent_question_reviews_and_no_inferred_answer() {
    let question = json!({"question":"Apply this skill?","why":"It adds task guidance.",
        "options":["Apply it","Leave it unused"],"proposed_default":"Apply it",
        "recommendation_reason":"It covers this Rust task."});
    let mut candidate = choice();
    candidate["applicability"] = "uncertain".into();
    candidate["questions"] = json!([question.clone()]);
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner", &candidate));
        calls.extend(whole_reviews());
        calls.push(call("assurance-question-projector", &projection()));
        calls.push(call(
            "assurance-skill-question-reviewer",
            &json!({"lens":"prose","findings":[]}),
        ));
        calls.extend(skill_meaning_calls());
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let record = f.record(&result);
    assert_eq!(
        result["reviewed"],
        true,
        "{}; {:?}",
        record["ledger"]["notes"],
        f.server.failures()
    );
    assert_eq!(record["candidate"], candidate);
    assert!(record["blockers"].as_array().unwrap().iter().any(|b| {
        b.as_str()
            .unwrap()
            .contains("Settle the proposed owner question")
    }));
    let assessment = &record["ledger"]["attempts"][0]["questionAssessments"][0];
    assert_eq!(assessment["questionPath"], "/questions/0");
    assert_ne!(
        assessment["callId"],
        assessment["splitReview"]["prose"]["callId"]
    );
    assert_eq!(
        serde_json::from_str::<Value>(assessment["responseJson"].as_str().unwrap()).unwrap(),
        projection()
    );
    let requests = f.server.requests();
    assert_eq!(requests.len(), 30);
    let prose = &requests[25].body;
    let text = prose["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains(&question.to_string()));
    assert!(text.contains(&record["model_inputs"].to_string()));
    assert!(
        !text.contains("Each choice answers whether this skill applies."),
        "The prose critic must be blind to the projection verdict."
    );
    for request in &requests[18..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_skill_critics_receive_exact_lenses_and_original_sources() {
    let candidate = choice();
    let f = fixture(|root| {
        setup(root);
        fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        fs::write(root.join(".qboot/prompts/assurance-skill-reviewer.md"),"+++\nrole='assurance-skill-reviewer'\nschema='feature_skill_findings'\nmax_tokens=1800\n+++\nReview carefully.\n=== TASK ===\nReturn JSON.\n").unwrap();
    },|_,expected| {
        let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner",&candidate));calls.extend(whole_reviews());calls.extend(skill_meaning_calls());calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let record = f.record(&result);
    assert_eq!(result["reviewed"], true, "{}", record["ledger"]["notes"]);
    let requests = f.server.requests();
    for (request, lens) in
        requests[19..]
            .iter()
            .zip(["faithfulness", "gaps", "scope", "testability", "prose"])
    {
        let text = request_text(&request.body);
        assert!(
            text.contains(&format!("Required skill applicability lens: {lens}")),
            "Custom prompt lost the requested {lens} lens: {text}"
        );
        assert!(text.contains(&record["model_inputs"].to_string()));
        assert!(text.contains("whole task"));
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    assert_eq!(requests.len(), 28);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_skill_evidence_exhausts_bounded_review_without_author_repair() {
    let f=fixture(setup,|_,expected| {
        let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner",&choice()));
        let invalid=json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"A claimed defect.",
            "evidence":{"kind":"excerpt","doc":"skill applicability proposal","excerpt":"Words never present in this candidate."},"fix":"A source-supported fix."}]});
        calls.extend([call("assurance-skill-reviewer",&invalid),call("assurance-skill-reviewer",&invalid)]);calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let record = f.record(&result);
    assert_eq!(result["reviewed"], false);
    assert_eq!(record["ledger"]["stop"], "model_failure");
    assert_eq!(record["ledger"]["attempts"].as_array().unwrap().len(), 1);
    assert_eq!(
        classification_call_logs(&f, "assurance-skill-reviewer").len(),
        1,
        "Two output attempts belong to one actual logical call."
    );
    let logs = classification_call_logs(&f, "assurance-skill-reviewer");
    assert_eq!(logs[0]["attempts"].as_array().unwrap().len(), 2);
    assert!(classification_call_logs(&f, "assurance-skill-repairer").is_empty());
    assert_eq!(f.server.requests().len(), 21);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_valid_skill_owner_finding_keeps_severity_and_stops_without_inferred_policy() {
    let candidate = choice();
    let question = json!({"question":"Apply this skill?","why":"It adds task guidance.","options":["Apply it","Leave it unused"],
        "proposed_default":"Apply it","recommendation_reason":"It covers this Rust task."});
    let f=fixture(setup,|_,expected| {
        let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner",&candidate));
        calls.push(call("assurance-skill-reviewer",&json!({"lens":"faithfulness","findings":[{
            "severity":"major","claim":"The owner must settle the guidance boundary.",
            "evidence":{"kind":"excerpt","doc":"skill applicability proposal","excerpt":candidate["reason"]},"question_for_user":question}]})));
        calls.extend(whole_reviews().into_iter().skip(1));calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let record = f.record(&result);
    assert_eq!(result["reviewed"], false);
    assert_eq!(record["ledger"]["stop"], "operator_decision");
    let finding = &record["ledger"]["attempts"][0]["findings"][0];
    assert_eq!(finding["severity"], "major");
    assert_eq!(finding["questionPrompt"], question);
    assert!(classification_call_logs(&f, "assurance-skill-repairer").is_empty());
    assert_eq!(f.server.requests().len(), 24);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn source_changes_during_skill_author_or_review_prevent_publication() {
    for phase in ["author", "critic"] {
        let f = fixture(setup, |root, expected| {
            let mut calls = vec![call("assurance-classifier", &expected)];
            calls.extend(classification_critics());
            let target = root.join(".qboot/skills/rust.md");
            let change = move || fs::write(&target, "An outside skill edit.\n").unwrap();
            if phase == "author" {
                calls.push(call("assurance-skill-planner", &choice()).before_reply(change));
            } else {
                calls.push(call("assurance-skill-planner", &choice()));
                calls.push(
                    call(
                        "assurance-skill-reviewer",
                        &json!({"lens":"faithfulness","findings":[]}),
                    )
                    .before_reply(change),
                );
            }
            calls
        })
        .await;
        let classified = f.classify().await.unwrap();
        assert!(
            f.engine.run(command(&f, &classified)).await.is_err(),
            "{phase}"
        );
        let target = f
            .dir
            .path()
            .join(".qboot/features/STORY-001/skill-applicability");
        assert!(
            !target.exists() || fs::read_dir(target).unwrap().next().is_none(),
            "No stale proposal is published: {phase}"
        );
        assert_eq!(
            f.server.requests().len(),
            if phase == "author" { 19 } else { 20 }
        );
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}

#[test]
fn skill_scopes_require_original_witnesses_without_granting_execution() {
    let valid = format!(
        "feature-skill-applicability:STORY-001/{}/rust-boundary",
        "a".repeat(64)
    );
    for kind in ["feature_skill_applicability", "feature_question_unit"] {
        assert!(qboot_core::execution::requires_frozen_inputs(kind, &valid).unwrap());
        for scope in [
            "vision".to_string(),
            valid.replace("STORY-001", "STORY-1"),
            valid.replace("rust-boundary", "../rust-boundary"),
            format!("{valid}/extra"),
            valid.replace(&"a".repeat(64), &"a".repeat(63)),
        ] {
            assert!(
                qboot_core::execution::requires_frozen_inputs(kind, &scope).is_err(),
                "{kind}: {scope}"
            );
        }
    }
    for kind in ["code_change", "feature_design", "review_findings"] {
        assert!(qboot_core::execution::requires_frozen_inputs(kind, &valid).is_err());
    }
    assert!(
        !qboot_core::execution::execution_scope(&valid),
        "Review scope must not become execution permission."
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn independent_meaning_uncertainty_cannot_be_accepted_after_empty_blind_reviews() {
    let f = fixture(setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner", &choice()));
        calls.extend(whole_reviews());
        calls.push(call("assurance-skill-meaning-reviewer", &json!({
            "field":"/applicability","ruling":"uncertain",
            "explanation":"The supplied sources do not establish whether this proposed choice is justified.",
            "citations":[]
        })));
        calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(
        result["reviewed"], false,
        "Empty blind reviews cannot replace the independent meaning gate."
    );
    assert_eq!(f.record(&result)["candidate"], choice());
    assert_eq!(f.record(&result)["ledger"]["stop"], "meaning_uncertain");
    assert!(
        classification_call_logs(&f, "assurance-skill-repairer").is_empty(),
        "Uncertainty must stop, not invite a policy guess."
    );
    assert_eq!(f.server.requests().len(), 25);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unsupported_meaning_repairs_without_regrading_major_findings() {
    let good = choice();
    let mut bad = good.clone();
    bad["reason"] = "The skill authorizes sending add inputs to a remote service.".into();
    let f=fixture(setup,|_,expected| {
        let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner",&bad));
        calls.push(call("assurance-skill-reviewer",&json!({"lens":"faithfulness","findings":[{
            "severity":"major","claim":"The proposed permission contradicts the approved no-I/O contract.",
            "evidence":{"kind":"excerpt","doc":"skill applicability proposal","excerpt":bad["reason"]}
        }]})));
        calls.extend(whole_reviews().into_iter().skip(1));
        for field in ["/applicability","/clauses","/reason","/citations"] {
            calls.push(call("assurance-skill-meaning-reviewer",&json!({"field":field,
                "ruling":if field=="/reason" {"unsupported"}else{"supported"},
                "explanation":"The original no-I/O contract determines whether this field is justified.",
                "citations":[input_fixture()["design"]["citations"][0]]})));
        }
        calls.push(call("assurance-skill-repairer",&good));calls.extend(whole_reviews());calls.extend(skill_meaning_calls());calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let record = f.record(&result);
    assert_eq!(
        result["reviewed"],
        true,
        "{}; {:?}",
        record["ledger"]["notes"],
        f.server.failures()
    );
    assert_eq!(record["candidate"], good);
    let attempts = record["ledger"]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0]["findings"][0]["severity"], "major");
    assert_eq!(attempts[0]["passed"], false);
    assert!(
        attempts[0]["digest"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap().contains("applicability.unsupported"))
    );
    assert_eq!(
        attempts[0]["meaningAssessments"].as_array().unwrap().len(),
        4
    );
    assert_eq!(
        attempts[1]["meaningAssessments"].as_array().unwrap().len(),
        4
    );
    assert_eq!(f.server.requests().len(), 38);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_meaning_field_or_evidence_exhausts_without_author_repair() {
    for fault in [
        "field",
        "hash",
        "basis",
        "missing_citation",
        "blank_explanation",
        "pass_flag",
    ] {
        let f=fixture(setup,|_,expected| {
            let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
            calls.push(call("assurance-skill-planner",&choice()));calls.extend(whole_reviews());
            let mut value=json!({"field":"/applicability","ruling":"supported","explanation":"The approved source supports this decision.","citations":[input_fixture()["design"]["citations"][0]]});
            match fault {
                "field"=>value["field"]="/reason".into(),
                "hash"=>value["citations"][0]["sha256"]="0".repeat(64).into(),
                "basis"=>value["citations"][0]["basis"]="observed".into(),
                "missing_citation"=>value["citations"]=json!([]),
                "blank_explanation"=>value["explanation"]="   ".into(),
                "pass_flag"=>value["passed"]=true.into(),
                _=>unreachable!(),
            }
            calls.extend([call("assurance-skill-meaning-reviewer",&value),call("assurance-skill-meaning-reviewer",&value)]);calls
        }).await;
        let classified = f.classify().await.unwrap();
        let result =
            serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
        assert_eq!(result["reviewed"], false, "{fault}");
        assert_eq!(
            f.record(&result)["ledger"]["stop"],
            "model_failure",
            "{fault}"
        );
        assert!(classification_call_logs(&f, "assurance-skill-repairer").is_empty());
        assert_eq!(f.server.requests().len(), 26, "{fault}");
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changing_a_source_during_meaning_review_prevents_publication() {
    let f = fixture(setup, |root, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner", &choice()));
        calls.extend(whole_reviews());
        let target = root.join(".qboot/skills/rust.md");
        calls.push(
            skill_meaning_calls()
                .remove(0)
                .before_reply(move || fs::write(&target, "Outside source edit.\n").unwrap()),
        );
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    assert!(f.engine.run(command(&f, &classified)).await.is_err());
    let private = f
        .dir
        .path()
        .join(".qboot/features/STORY-001/skill-applicability");
    assert!(!private.exists() || fs::read_dir(private).unwrap().next().is_none());
    assert_eq!(f.server.requests().len(), 25);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_meaning_prompt_retains_each_fixed_field_and_complete_inputs() {
    let f=fixture(|root| {
        setup(root);fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        fs::write(root.join(".qboot/prompts/assurance-skill-meaning-reviewer.md"),"+++\nrole='assurance-skill-meaning-reviewer'\nschema='feature_applicability_meaning'\nmax_tokens=1800\n+++\nAssess carefully.\n=== TASK ===\nReturn JSON.\n").unwrap();
    },|_,expected| {
        let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner",&choice()));calls.extend(whole_reviews());calls.extend(skill_meaning_calls());calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let record = f.record(&result);
    assert_eq!(result["reviewed"], true, "{}", record["ledger"]["notes"]);
    let requests = f.server.requests();
    for (request, field) in
        requests[24..]
            .iter()
            .zip(["/applicability", "/clauses", "/reason", "/citations"])
    {
        let text = request_text(&request.body);
        assert!(text.contains(&format!("Assess only {field}.")));
        assert!(text.contains(&record["model_inputs"].to_string()));
        assert!(text.contains(&record["candidate"].to_string()));
        assert!(text.contains("not style or reviewer severity"));
        assert!(text.contains("never guess policy or an owner answer"));
        assert!(text.contains("complete sentence under 180 characters"));
        if field == "/reason" {
            assert!(text.contains("Check every factual file reference"));
            assert!(text.contains("damaged or clipped reference"));
        }
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    assert_eq!(requests.len(), 28);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_meaning_prompt_stops_before_http_without_truncation() {
    let f = fixture(|root| {
        setup(root);
        fs::create_dir_all(root.join(".qboot/prompts")).unwrap();
        fs::write(root.join(".qboot/prompts/assurance-skill-meaning-reviewer.md"),
            format!("+++\nrole='assurance-skill-meaning-reviewer'\nschema='feature_applicability_meaning'\nmax_tokens=1800\n+++\n{}\n=== TASK ===\nReturn JSON.\n", "Required additional meaning guidance. ".repeat(650))).unwrap();
    }, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls.push(call("assurance-skill-planner", &choice()));
        calls.extend(whole_reviews());
        calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(result["reviewed"], false);
    let record = f.record(&result);
    assert!(record["ledger"]["notes"].to_string().contains("6000"));
    assert_eq!(record["candidate"], choice());
    let refused = classification_call_logs(&f, "assurance-skill-meaning-reviewer");
    assert_eq!(
        refused.len(),
        1,
        "Keep the refused request in the audit log."
    );
    assert_eq!(refused[0]["status"], "failed");
    assert_eq!(refused[0]["error_code"], "model.input_budget");
    let attempt = &refused[0]["attempts"][0];
    assert_eq!(attempt["raw"], "");
    assert_eq!(attempt["usage"], Value::Null);
    assert!(qboot_model::tokens::estimate(&attempt["request"].to_string()).tokens > 6000);
    let rejected_text = request_text(&attempt["request"]);
    assert_eq!(
        rejected_text
            .matches("Required additional meaning guidance.")
            .count(),
        650
    );
    assert!(rejected_text.contains(&record["model_inputs"].to_string()));
    assert!(rejected_text.contains(&record["candidate"].to_string()));
    assert!(classification_call_logs(&f, "assurance-skill-repairer").is_empty());
    assert_eq!(
        f.server.requests().len(),
        24,
        "No oversized request reaches HTTP."
    );
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
