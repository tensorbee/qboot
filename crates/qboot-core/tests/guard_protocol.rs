//! Process-protocol admission only; no guard/plan approval is manufactured.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    assurance::{GuardVerdict, ObservedAssurance},
    project::Project,
    runner::process::{Ending, RawStepResult},
};
use serde_json::{Value, json};
use std::{fs, path::Path, time::Duration};
fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn project(root: &Path) -> Project {
    project_with_checker(
        root,
        "#!/usr/bin/env python3\n# Unreviewed protocol fixture, not an accepted guard.\n",
        false,
    )
}
fn project_with_checker(root: &Path, checker: &str, negative: bool) -> Project {
    qboot_testkit::sprint0::write_project(root).unwrap();
    if negative {
        put(
            root,
            "src/lib.rs",
            "// This protocol fixture lacks the named library entry.\n",
        );
    }
    put(root, "scripts/check.py", checker);
    put(root, "guard-fixtures/positive/example.txt", "positive");
    put(root, "guard-fixtures/negative/example.txt", "negative");
    let registry = json!({"version":1,"guards":[{"id":"arithmetic","purpose":"Check the declared arithmetic boundary.","domains":["quality"],"traces":["R-CON-001"],"checker_files":[{"path":"scripts/check.py","sha256":qboot_core::hash::sha256_hex(checker.as_bytes())}],"command":["python3","scripts/check.py","@subjects"],"self_test":["python3","scripts/check.py","--self-test"],"subjects":["src/"],"positive_inputs":["guard-fixtures/positive/"],"negative_inputs":["guard-fixtures/negative/"],"trigger_inputs":[]}]});
    put(
        root,
        ".qboot/guards/registry.toml",
        &toml::to_string(&registry).unwrap(),
    );
    put(
        root,
        ".qboot/skills/registry.toml",
        "version=1\nskills=[]\n",
    );
    Project::load(root).unwrap()
}
fn step(value: &Value, exit: i32) -> RawStepResult {
    RawStepResult {
        ending: Ending::Exited,
        exit_code: Some(exit),
        stdout: serde_json::to_vec(value).unwrap(),
        stderr: vec![],
        truncated: false,
        elapsed: Duration::from_millis(1),
    }
}
#[test]
fn a_response_is_bound_to_the_original_nonempty_manifest_and_derived_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path());
    let observed = ObservedAssurance::inspect(&project).unwrap();
    let manifest = observed.scan_manifest("arithmetic").unwrap();
    let input: Value = serde_json::from_slice(manifest.bytes()).unwrap();
    assert!(!input.to_string().contains("expected"));
    assert!(!input.to_string().contains("negative"));
    let source = &input["subjects"][0];
    let valid = json!({"version":1,"guard_id":"arithmetic","nonce":input["nonce"],"manifest_sha256":manifest.sha256(),"outcome":"pass","subjects":[{"path":source["path"],"sha256":source["sha256"],"checks":1,"outcome":"pass"}]});
    let admitted = manifest.admit(&step(&valid, 0)).unwrap();
    assert_eq!(admitted.outcome, GuardVerdict::Pass);
    assert_eq!(admitted.checked_subjects, 1);
    for fault in [
        "nonce",
        "manifest",
        "guard",
        "source",
        "zero",
        "missing",
        "duplicate",
        "unclassified",
        "disagree",
        "extra",
    ] {
        let mut v = valid.clone();
        match fault {
            "nonce" => v["nonce"] = "another-run".into(),
            "manifest" => v["manifest_sha256"] = "0".repeat(64).into(),
            "guard" => v["guard_id"] = "another-guard".into(),
            "source" => v["subjects"][0]["sha256"] = "0".repeat(64).into(),
            "zero" => v["subjects"][0]["checks"] = 0.into(),
            "missing" => v["subjects"] = json!([]),
            "duplicate" => {
                let row = v["subjects"][0].clone();
                v["subjects"].as_array_mut().unwrap().push(row);
            }
            "unclassified" => v["subjects"][0]["outcome"] = "unclassified".into(),
            "disagree" => v["outcome"] = "fail".into(),
            "extra" => v["passed"] = true.into(),
            _ => unreachable!(),
        };
        assert!(manifest.admit(&step(&v, 0)).is_err(), "{fault}");
    }
    let mut failed = valid.clone();
    failed["outcome"] = "fail".into();
    failed["subjects"][0]["outcome"] = "fail".into();
    assert_eq!(
        manifest.admit(&step(&failed, 1)).unwrap().outcome,
        GuardVerdict::Fail
    );
    assert!(manifest.admit(&step(&failed, 0)).is_err());
    assert!(manifest.admit(&step(&valid, 1)).is_err());
    for ending in [Ending::FailedToStart, Ending::TimedOut, Ending::Cancelled] {
        let mut r = step(&failed, 1);
        r.ending = ending;
        assert!(manifest.admit(&r).is_err());
    }
    let mut truncated = step(&valid, 0);
    truncated.truncated = true;
    assert!(manifest.admit(&truncated).is_err());
    let mut crash = step(&failed, 1);
    crash.stdout = b"Traceback: checker crashed".to_vec();
    assert!(
        manifest.admit(&crash).is_err(),
        "a checker failure is not a valid negative proof"
    );
    put(dir.path(), "src/lib.rs", "// changed input\n");
    assert!(manifest.admit(&step(&valid, 0)).is_err());
}

#[test]
fn actual_script_responses_use_literal_argv_raw_capture_and_the_exact_manifest() {
    // A deliberately small protocol fixture, not production guard qualification.
    let checker = r#"import hashlib,json,pathlib,sys
raw=pathlib.Path(sys.argv[1]).read_bytes()
m=json.loads(raw)
rows=[]
for source in m['subjects']:
    data=pathlib.Path(source['path']).read_bytes()
    outcome='pass' if data.startswith(b'pub fn add(') else 'fail'
    rows.append(dict(path=source['path'],sha256=hashlib.sha256(data).hexdigest(),checks=1,outcome=outcome))
outcome='pass' if all(row['outcome']=='pass' for row in rows) else 'fail'
print(json.dumps(dict(version=1,guard_id=m['guard_id'],nonce=m['nonce'],manifest_sha256=hashlib.sha256(raw).hexdigest(),outcome=outcome,subjects=rows)))
sys.exit(0 if outcome=='pass' else 1)
"#;
    for negative in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let project = project_with_checker(dir.path(), checker, negative);
        let observed = ObservedAssurance::inspect(&project).unwrap();
        let manifest = observed.scan_manifest("arithmetic").unwrap();
        let scratch = tempfile::tempdir().unwrap();
        for path in ["scripts/check.py", "src/lib.rs"] {
            let text = fs::read_to_string(dir.path().join(path)).unwrap();
            put(scratch.path(), path, &text);
        }
        fs::write(scratch.path().join(".guard-inputs.json"), manifest.bytes()).unwrap();
        let result = qboot_core::runner::process::run_argv_raw(
            &[
                "python3".into(),
                "scripts/check.py".into(),
                ".guard-inputs.json".into(),
            ],
            scratch.path(),
            Duration::from_secs(5),
            &tokio_util::sync::CancellationToken::new(),
        );
        let admitted = manifest.admit(&result).unwrap();
        assert_eq!(
            admitted.outcome,
            if negative {
                GuardVerdict::Fail
            } else {
                GuardVerdict::Pass
            }
        );
        assert_eq!(admitted.checked_subjects, 1);
        assert_eq!(
            admitted.stdout_sha256,
            qboot_core::hash::sha256_hex(&result.stdout)
        );
        let later = observed.scan_manifest("arithmetic").unwrap();
        assert!(
            later.admit(&result).is_err(),
            "old output cannot be reused for a new invocation"
        );
        observed.require_current().unwrap();
        assert!(!dir.path().join(".guard-inputs.json").exists());
    }
}
#[test]
fn duplicate_rows_cannot_replace_another_required_subject() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path());
    put(dir.path(), "src/second.rs", "// second inspected input\n");
    let observed = ObservedAssurance::inspect(&project).unwrap();
    let manifest = observed.scan_manifest("arithmetic").unwrap();
    let input: Value = serde_json::from_slice(manifest.bytes()).unwrap();
    assert_eq!(input["subjects"].as_array().unwrap().len(), 2);
    let rows: Vec<_> = input["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|row| json!({"path":row["path"],"sha256":row["sha256"],"checks":1,"outcome":"pass"}))
        .collect();
    let mut valid = json!({"version":1,"guard_id":"arithmetic","nonce":input["nonce"],"manifest_sha256":manifest.sha256(),"outcome":"pass","subjects":rows});
    assert_eq!(
        manifest.admit(&step(&valid, 0)).unwrap().checked_subjects,
        2
    );
    valid["subjects"][1] = valid["subjects"][0].clone();
    assert!(
        manifest.admit(&step(&valid, 0)).is_err(),
        "two reports for one path do not cover two files"
    );
}
