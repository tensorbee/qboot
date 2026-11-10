//! Actual Engine protocol with controlled replies; not live-Qwen qualification.
use super::*;
pub(super) fn candidate(root: &Path, expected: &Value) -> Value {
    let raw = fs::read_to_string(root.join(".qboot/guards/registry.toml")).unwrap();
    let table: toml::Value = toml::from_str(&raw).unwrap();
    let definition = serde_json::to_value(&table["guards"][0]).unwrap();
    json!({"guard_id":"arithmetic-contract",
        "definition_sha256":qboot_core::review::artifact_hash(&definition),
        "applicability":"applicable", "traces":["R-CON-001"],
        "reason":"The declared arithmetic guard is relevant to this planned production path.",
        "citations":[expected["surfaces"][0]["citations"][0],
            {"path":".qboot/guards/registry.toml", "sha256":qboot_core::hash::sha256_hex(raw.as_bytes()),
             "basis":"observed", "quote":"Check the approved arithmetic contract."}], "questions":[]})
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_guard_proposal_has_complete_sources_blind_reviews_and_field_meanings() {
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls.push(call("assurance-guard-planner", &chosen));
        for lens in ["faithfulness", "gaps", "scope", "testability", "prose"] {
            calls.push(call(
                "assurance-guard-reviewer",
                &json!({"lens":lens,"findings":[]}),
            ));
        }
        calls.extend(supported_meanings(&chosen));
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    assert_eq!(classified["reviewed"], true);
    let command: Command = serde_json::from_value(json!({
        "type":"propose_feature_guard_applicability", "story":"STORY-001",
        "designRunId":f.design_run,"designHash":f.design_hash,
        "tasksRunId":f.tasks_run,"tasksHash":f.tasks_hash,
        "classificationsRunId":classified["runId"],"classificationsHash":classified["hash"],
        "taskKey":"tmp:001","path":"src/lib.rs","guardId":"arithmetic-contract"
    }))
    .expect("The private guard applicability operation must exist at the typed Engine boundary.");
    let result = f.engine.run(command).await.unwrap();
    let outcome = serde_json::to_value(result).unwrap();
    assert_eq!(outcome["type"], "feature_guard_applicability_proposed");
    assert_eq!(outcome["reviewed"], true);
    let record = f.record(&outcome);
    assert_eq!(record["candidate"], candidate(f.dir.path(), &f.expected));
    assert!(
        record["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b.as_str().unwrap().contains("proof"))
    );
    let attempt = record["ledger"]["attempts"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(attempt["featureCritics"].as_array().unwrap().len(), 5);
    let meanings = attempt["meaningAssessments"].as_array().unwrap();
    assert_eq!(
        meanings
            .iter()
            .map(|m| m["field"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["/applicability", "/traces", "/reason", "/citations"]
    );
    let calls = f.server.requests();
    assert_eq!(calls.len(), 32);
    for request in &calls[18..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    assert_eq!(
        fs::metadata(f.dir.path().join(outcome["path"].as_str().unwrap()))
            .unwrap()
            .permissions()
            .mode()
            & 0o077,
        0
    );
    f.unchanged();
}

pub(super) fn complete_calls(expected: &Value, chosen: &Value) -> Vec<ScriptedCall> {
    let mut calls = vec![call("assurance-classifier", expected)];
    calls.extend(classification_critics());
    calls.push(call("assurance-guard-planner", chosen));
    for lens in ["faithfulness", "gaps", "scope", "testability", "prose"] {
        calls.push(call(
            "assurance-guard-reviewer",
            &json!({"lens":lens,"findings":[]}),
        ));
    }
    calls
}
pub(super) fn support_call(primary: &Value) -> ScriptedCall {
    call(
        "assurance-guard-evidence-reviewer",
        &json!({"field":primary["field"],"ruling":"supported",
        "explanation":"The selected original text supports this complete assessment.",
        "source_refs":primary["source_refs"]}),
    )
}
pub(super) fn supported_meanings(chosen: &Value) -> Vec<ScriptedCall> {
    ["/applicability", "/traces", "/reason", "/citations"].iter().flat_map(|field| {
        let primary = if *field == "/applicability" {
            json!({"field":field,"assessed_scope":chosen["applicability"],
                "explanation":"The complete original sources establish this guard scope.","source_refs":[0]})
        } else {
            json!({"field":field,"ruling":"supported",
                "explanation":"The complete original sources support this field.","source_refs":[0]})
        };
        vec![call(if *field == "/applicability" { "assurance-guard-scope-reviewer" } else { "assurance-guard-meaning-reviewer" }, &primary), support_call(&primary)]
    }).collect()
}

pub(super) fn command(f: &Fixture, classified: &Value) -> Command {
    Command::ProposeFeatureGuardApplicability {
        story: "STORY-001".into(),
        design_run_id: f.design_run.clone(),
        design_hash: f.design_hash.clone(),
        tasks_run_id: f.tasks_run.clone(),
        tasks_hash: f.tasks_hash.clone(),
        classifications_run_id: classified["runId"].as_str().unwrap().into(),
        classifications_hash: classified["hash"].as_str().unwrap().into(),
        task_key: "tmp:001".into(),
        path: "src/lib.rs".into(),
        guard_id: "arithmetic-contract".into(),
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions() {
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = complete_calls(&expected, &chosen);
        calls.extend(supported_meanings(&chosen));
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    let outcome =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(outcome["reviewed"], true);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let parent = inputs
        .retained_classifications(
            classified["runId"].as_str().unwrap(),
            classified["hash"].as_str().unwrap(),
        )
        .unwrap();
    let surface = parent
        .surface_inputs("tmp:001", "src/lib.rs", 6000)
        .unwrap();
    let guard = surface
        .guard_applicability_inputs("arithmetic-contract", 6000)
        .unwrap();
    let run = outcome["runId"].as_str().unwrap();
    let hash = outcome["hash"].as_str().unwrap();
    guard
        .retained(run, hash)
        .unwrap()
        .require_current()
        .unwrap();
    let path = f.dir.path().join(outcome["path"].as_str().unwrap());
    let original = fs::read(&path).unwrap();
    for case in 0..36 {
        let mut changed: qboot_core::feature_design::GuardApplicabilityProposal =
            serde_json::from_slice(&original).unwrap();
        let last = changed.ledger.attempts.last_mut().unwrap();
        match case {
            0 => changed.inputs["guard_focus"]["definition_sha256"] = json!("a".repeat(64)),
            1 => last.meaning_assessments.swap(0, 1),
            2 => last.meaning_assessments[1].schema_hash = "a".repeat(64),
            3 => last.feature_critics[0].call_id = last.feature_critics[1].call_id.clone(),
            4 => {
                let legacy = SchemaStore::builtin().unwrap();
                let record = &mut last.meaning_assessments[2];
                let mut response: Value = serde_json::from_str(&record.response_json).unwrap();
                response.as_object_mut().unwrap().remove("source_refs");
                response["citations"] =
                    serde_json::to_value(record.source_evidence.as_ref().unwrap()).unwrap();
                record.response_json = response.to_string();
                record.response_hash = qboot_core::review::artifact_hash(&response);
                assert!(
                    legacy
                        .validate("feature_applicability_meaning", &response)
                        .unwrap()
                        .is_empty()
                );
                assert!(
                    legacy
                        .validate("feature_guard_applicability_meaning", &response)
                        .unwrap()
                        .is_empty()
                );
                record.schema_hash = qboot_core::review::artifact_hash(
                    legacy.bundled("feature_applicability_meaning").unwrap(),
                );
                record.rule = "applicability-meaning-v1".into();
            }
            5 => changed.ledger.kind = "feature_skill_applicability".into(),
            6 => changed.meaning_inputs.push('\n'),
            7 => changed.version = 1,
            8 => last.meaning_assessments[2].rule = "guard-applicability-meaning-v1".into(),
            9 => {
                last.meaning_assessments[0]
                    .source_evidence
                    .as_mut()
                    .unwrap()[0]["quote"] = json!("forged evidence")
            }
            10 => changed.version = 2,
            11 => changed.version = 3,
            12 => changed.version = 4,
            13 => changed.version = 5,
            14 => last.meaning_assessments[0].derived_ruling = Some("unsupported".into()),
            15 => {
                let record = &mut last.meaning_assessments[0];
                let mut raw: Value = serde_json::from_str(&record.response_json).unwrap();
                raw["assessed_scope"] = "not_applicable".into();
                record.response_hash = qboot_core::review::artifact_hash(&raw);
                record.response_json = raw.to_string();
            }
            16 => changed.version = 6,
            17 => changed.version = 7,
            18 => last.meaning_assessments[0].evidence_review = None,
            19 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .call_id = last.meaning_assessments[0].call_id.clone()
            }
            20 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .call_id = last.meaning_assessments[1].call_id.clone()
            }
            21 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .primary_response_hash = "a".repeat(64)
            }
            22 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .primary_call_id = "another-primary-call".into()
            }
            23 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .artifact_hash = "a".repeat(64)
            }
            24 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .inputs_hash = "a".repeat(64)
            }
            25 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .schema_hash = "a".repeat(64)
            }
            26 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .rule = "legacy-support".into()
            }
            27 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .source_evidence[0]["quote"] = json!("forged evidence")
            }
            28..=31 => {
                let support = last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap();
                let mut raw: Value = serde_json::from_str(&support.response_json).unwrap();
                match case {
                    28 => raw["claim_quote"] = json!("original sources"),
                    29 => raw["field"] = json!("/reason"),
                    30 => raw["source_refs"] = json!([{ "first": 0, "last": 0 }]),
                    31 => raw["ruling"] = json!("unsupported"),
                    _ => unreachable!(),
                }
                support.response_hash = qboot_core::review::artifact_hash(&raw);
                support.response_json = raw.to_string();
            }
            32 => {
                let support = last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap();
                let mut raw: Value = serde_json::from_str(&support.response_json).unwrap();
                raw["explanation"] = json!("The explanation stops at docs/");
                support.response_hash = qboot_core::review::artifact_hash(&raw);
                support.response_json = raw.to_string();
            }
            33 => {
                let meaning = &mut last.meaning_assessments[0];
                let mut primary: Value = serde_json::from_str(&meaning.response_json).unwrap();
                primary["explanation"] = json!("The primary explanation stops at docs/");
                meaning.response_hash = qboot_core::review::artifact_hash(&primary);
                meaning.response_json = primary.to_string();
                let support = meaning.evidence_review.as_mut().unwrap();
                support.primary_response_hash = meaning.response_hash.clone();
                let raw: Value = serde_json::from_str(&support.response_json).unwrap();
                support.reviewed_claim = primary["explanation"].as_str().unwrap().into();
                support.response_hash = qboot_core::review::artifact_hash(&raw);
                support.response_json = raw.to_string();
            }
            34 => {
                last.meaning_assessments[0]
                    .evidence_review
                    .as_mut()
                    .unwrap()
                    .reviewed_claim = "A narrowed claim.".into()
            }
            35 => changed.version = 8,
            _ => unreachable!(),
        }
        let bytes = serde_json::to_vec_pretty(&changed).unwrap();
        let changed_hash = qboot_core::hash::sha256_hex(&bytes);
        fs::write(&path, &bytes).unwrap();
        assert!(
            guard.retained(run, &changed_hash).is_err(),
            "Refuse canonical rehashed case {case}."
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::write(&path, &original).unwrap();
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(guard.retained(run, hash).is_err());
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o644
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    guard
        .retained(run, hash)
        .unwrap()
        .require_current()
        .unwrap();
    assert_eq!(f.server.requests().len(), 32);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guard_meaning_uncertainty_cannot_pass_empty_blind_reviews() {
    let f=fixture(super::guard_budget::setup,|root,expected|{
        let chosen=candidate(root,&expected);let mut calls=complete_calls(&expected,&chosen);
        let mut meanings=supported_meanings(&chosen);
        meanings[0]=call("assurance-guard-scope-reviewer",&json!({"field":"/applicability","assessed_scope":"uncertain",
            "explanation":"The source declaration alone does not settle this relevance.","source_refs":[0]}));
        calls.push(meanings.remove(0));calls
    }).await;
    let classified = f.classify().await.unwrap();
    let outcome =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(outcome["reviewed"], false);
    let record = f.record(&outcome);
    assert_eq!(
        record["ledger"]["attempts"][0]["featureCritics"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        record["ledger"]["attempts"][0]["meaningAssessments"][0]["field"],
        "/applicability"
    );
    assert_eq!(f.server.requests().len(), 25);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[test]
fn guard_review_scopes_require_frozen_sources_without_execution_authority() {
    let valid = format!(
        "feature-guard-applicability:STORY-001/{}/arithmetic-contract",
        "a".repeat(64)
    );
    for kind in ["feature_guard_applicability", "feature_question_unit"] {
        assert!(qboot_core::execution::requires_frozen_inputs(kind, &valid).unwrap());
        for scope in [
            "vision".to_string(),
            valid.replace("STORY-001", "STORY-1"),
            valid.replace("arithmetic-contract", "../arithmetic-contract"),
            format!("{valid}/extra"),
            valid.replace(&"a".repeat(64), &"a".repeat(63)),
        ] {
            assert!(qboot_core::execution::requires_frozen_inputs(kind, &scope).is_err());
        }
    }
    for kind in [
        "code_change",
        "feature_skill_applicability",
        "feature_design",
        "review_findings",
    ] {
        assert!(qboot_core::execution::requires_frozen_inputs(kind, &valid).is_err());
    }
    assert!(!qboot_core::execution::execution_scope(&valid));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guard_source_mode_changes_during_author_critic_or_meaning_stop_publication() {
    for phase in ["author", "critic", "meaning", "evidence"] {
        let f = fixture(super::guard_budget::setup, |root, expected| {
            let chosen = candidate(root, &expected);
            let mut calls = vec![call("assurance-classifier", &expected)];
            calls.extend(classification_critics());
            let target = root.join("scripts/arithmetic_guard.py");
            let change =
                move || fs::set_permissions(&target, fs::Permissions::from_mode(0o444)).unwrap();
            if phase == "author" {
                calls.push(call("assurance-guard-planner", &chosen).before_reply(change));
            } else if phase == "critic" {
                calls.push(call("assurance-guard-planner", &chosen));
                calls.push(
                    call(
                        "assurance-guard-reviewer",
                        &json!({"lens":"faithfulness","findings":[]}),
                    )
                    .before_reply(change),
                );
            } else if phase == "evidence" {
                calls = complete_calls(&expected, &chosen);
                let primary = json!({"field":"/applicability","assessed_scope":"applicable",
                    "explanation":"The complete original sources establish this guard scope.","source_refs":[0]});
                calls.push(call("assurance-guard-scope-reviewer", &primary));
                calls.push(support_call(&primary).before_reply(change));
            } else {
                calls = complete_calls(&expected, &chosen);
                calls.push(
                    call(
                        "assurance-guard-scope-reviewer",
                        &json!({"field":"/applicability","assessed_scope":"applicable",
                    "explanation":"The original sources support this field.","source_refs":[0]}),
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
            .join(".qboot/features/STORY-001/guard-applicability");
        assert!(
            !target.exists() || fs::read_dir(target).unwrap().next().is_none(),
            "No stale guard record: {phase}"
        );
        assert_eq!(
            f.server.requests().len(),
            match phase {
                "author" => 19,
                "critic" => 20,
                "evidence" => 26,
                _ => 25,
            }
        );
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_invalid_guard_review_retry_stops_before_http_without_truncation() {
    let f=fixture(super::guard_budget::setup,|root,expected|{
        let chosen=candidate(root,&expected);let mut calls=vec![call("assurance-classifier",&expected)];calls.extend(classification_critics());
        calls.push(call("assurance-guard-planner",&chosen));
        let bad=json!({"lens":"faithfulness","findings":[{"severity":"major","claim":"An invented source defect.",
            "evidence":{"kind":"excerpt","doc":"guard applicability proposal","excerpt":"A statement absent from every candidate field."},"fix":"An unsupported fix."}]});
        calls.push(call("assurance-guard-reviewer",&bad));calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(result["reviewed"], false);
    assert_ne!(f.record(&result)["ledger"]["status"], "accepted");
    assert_eq!(f.server.requests().len(), 20);
    let logs = classification_call_logs(&f, "assurance-guard-reviewer");
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["error_code"], "model.input_budget");
    let attempts = logs[0]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2);
    let rejected = attempts.last().unwrap();
    assert_eq!(rejected["raw"], "");
    assert!(rejected["usage"].is_null());
    assert!(qboot_model::tokens::estimate(&rejected["request"].to_string()).tokens > 6000);
    let messages = rejected["request"]["messages"].as_array().unwrap();
    assert!(
        messages[1]["content"]
            .as_str()
            .unwrap()
            .contains(&f.record(&result)["model_inputs"].to_string())
    );
    assert!(messages.iter().any(|m| {
        m["role"] == "assistant"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.contains("A statement absent from every candidate field."))
    }));
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uncertain_guard_question_has_separate_option_and_prose_reviews_without_an_answer() {
    let purpose = "Check the approved arithmetic contract for library modules marked critical.";
    let question = json!({"question":"Should this path be classified as critical for this conditional guard?",
        "options":["Classify it as critical","Leave it undecided"],"proposed_default":"Leave it undecided",
        "recommendation_reason":"Approved design does not define critical paths; settle that classification before applying this conditional guard.",
        "why":"The guard applies only to critical paths, and this path has no approved critical classification."});
    let projection = json!({"question_checks":[{"question_path":"/questions/0","primary_axis":question["question"],
        "options":[{"index":0,"primary_answer":["Critical"],"extra_commitments":[]},{"index":1,"primary_answer":["Undecided"],"extra_commitments":[]}],
        "ruling":"pass","explanation":"Both options address critical classification only."}]});
    let f = fixture(
        |root| {
            super::guard_budget::setup(root);
            let file = root.join(".qboot/guards/registry.toml");
            let mut registry: toml::Value =
                toml::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
            registry["guards"][0]["purpose"] = toml::Value::String(purpose.into());
            fs::write(file, toml::to_string(&registry).unwrap()).unwrap();
        },
        |root, expected| {
            let mut chosen = candidate(root, &expected);
            chosen["applicability"] = json!("uncertain");
            chosen["traces"] = json!([]);
            chosen["reason"] =
                json!("Relevance depends on an undefined critical-path classification.");
            chosen["citations"][1]["quote"] = json!(purpose);
            chosen["questions"] = json!([question.clone()]);
            let mut calls = complete_calls(&expected, &chosen);
            calls.push(call("assurance-question-projector", &projection));
            calls.push(call(
                "assurance-guard-question-reviewer",
                &json!({"lens":"prose","findings":[]}),
            ));
            calls.extend(supported_meanings(&chosen));
            calls
        },
    )
    .await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    if let Some(directory) = std::env::var_os("QBOOT_GUARD_QUESTION_CAPTURE") {
        let directory = std::path::PathBuf::from(directory);
        fs::create_dir(&directory).unwrap();
        fs::write(
            directory.join("outcome.json"),
            serde_json::to_vec_pretty(&result).unwrap(),
        )
        .unwrap();
        fs::write(
            directory.join("record.json"),
            serde_json::to_vec_pretty(&f.record(&result)).unwrap(),
        )
        .unwrap();
        fs::create_dir(directory.join("calls")).unwrap();
        for file in fs::read_dir(f.dir.path().join(".qboot/log/calls")).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), directory.join("calls").join(file.file_name())).unwrap();
        }
    }
    assert_eq!(result["reviewed"], true);
    let record = f.record(&result);
    assert_eq!(record["candidate"]["questions"], json!([question.clone()]));
    assert!(record["candidate"]["questions"][0].get("answer").is_none());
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
    let requests = f.server.requests();
    assert_eq!(requests.len(), 34);
    let text = requests[25].body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains(&question.to_string()));
    assert!(!text.contains("Both options address critical classification only."));
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
