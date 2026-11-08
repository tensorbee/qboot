//! Synthetic unreviewed checker trials, not production guard qualification.
#![cfg(target_os = "macos")]
#![allow(clippy::expect_used)]
use qboot_core::{
    assurance::{GuardProofCase, GuardTrialRuntime, GuardVerdict, ObservedAssurance},
    hash::sha256_hex,
    project::Project,
    runner::isolation::{PinnedCheckLauncher, PythonRuntime},
};
use std::{collections::BTreeMap, fs, path::Path, process::Command, time::Duration};
use tokio_util::sync::CancellationToken;
const CHECKER: &str = r#"import hashlib,json,pathlib,sys
if sys.argv[1]=='--self-test':
 print('self-test completed');sys.exit(0)
raw=pathlib.Path(sys.argv[1]).read_bytes();m=json.loads(raw);rows=[]
for source in m['subjects']:
 data=pathlib.Path(source['path']).read_bytes()
 outcome='pass' if data.startswith(b'pub fn add(') else 'fail'
 rows.append(dict(path=source['path'],sha256=hashlib.sha256(data).hexdigest(),checks=1,outcome=outcome))
outcome='pass' if all(row['outcome']=='pass' for row in rows) else 'fail'
print(json.dumps(dict(version=1,guard_id=m['guard_id'],nonce=m['nonce'],manifest_sha256=hashlib.sha256(raw).hexdigest(),outcome=outcome,subjects=rows)))
sys.exit(0 if outcome=='pass' else 1)
"#;
fn runtime() -> PythonRuntime {
    let r = Command::new("python3")
        .args([
            "-I",
            "-S",
            "-c",
            "import os,sys;print(os.path.realpath(sys.executable))",
        ])
        .output()
        .expect("developer runtime");
    assert!(r.status.success());
    PythonRuntime::from_trusted_installation(Path::new(
        String::from_utf8(r.stdout).expect("UTF-8").trim(),
    ))
    .expect("supported trusted runtime")
}
fn launcher() -> PinnedCheckLauncher {
    let bytes = fs::read(env!("CARGO_BIN_EXE_qboot-check-launcher")).expect("compiled bootstrap");
    PinnedCheckLauncher::from_bundled_bytes(&bytes, &sha256_hex(&bytes)).expect("pin")
}
fn project(root: &Path, checker: &str) -> Project {
    qboot_testkit::sprint0::write_project(root).expect("project");
    for (path, body) in [
        ("scripts/check.py", checker),
        (
            "proof/positive.rs",
            "pub fn add(a:i64,b:i64)->i64 { a+b }\n",
        ),
        ("proof/negative.rs", "// missing named library entry\n"),
    ] {
        let p = root.join(path);
        fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        fs::write(p, body).expect("input");
    }
    let registry = serde_json::json!({"version":1,"guards":[{"id":"arithmetic","purpose":"Synthetic protocol fixture, not a reviewed production guard.","domains":["quality"],"traces":["R-CON-001"],"checker_files":[{"path":"scripts/check.py","sha256":sha256_hex(checker.as_bytes())}],"command":["python3","scripts/check.py","@subjects"],"self_test":["python3","scripts/check.py","--self-test"],"subjects":["src/"],"positive_inputs":["proof/positive.rs"],"negative_inputs":["proof/negative.rs"],"trigger_inputs":[]}]});
    fs::create_dir_all(root.join(".qboot/guards")).expect("mkdir");
    fs::create_dir_all(root.join(".qboot/skills")).expect("mkdir");
    fs::write(
        root.join(".qboot/guards/registry.toml"),
        toml::to_string(&registry).expect("registry"),
    )
    .expect("registry");
    fs::write(
        root.join(".qboot/skills/registry.toml"),
        "version=1\nskills=[]\n",
    )
    .expect("registry");
    Project::load(root).expect("load")
}
fn cases() -> Vec<GuardProofCase> {
    vec![
        GuardProofCase {
            id: "positive".into(),
            expected: GuardVerdict::Pass,
            subjects: BTreeMap::from([("src/lib.rs".into(), "proof/positive.rs".into())]),
        },
        GuardProofCase {
            id: "negative".into(),
            expected: GuardVerdict::Fail,
            subjects: BTreeMap::from([("src/lib.rs".into(), "proof/negative.rs".into())]),
        },
    ]
}
#[test]
fn fixture_trials_use_production_paths_and_commands_and_never_expose_expected_roles() {
    let root = tempfile::tempdir().expect("source project");
    let project = project(root.path(), CHECKER);
    let observed = ObservedAssurance::inspect(&project).expect("observation");
    let before = fs::read(root.path().join("src/lib.rs")).expect("source");
    let runtime = runtime();
    let launcher = launcher();
    let trial = observed
        .trial_python_guard(
            "arithmetic",
            cases(),
            GuardTrialRuntime {
                python: &runtime,
                launcher: &launcher,
                services: &[],
            },
            Duration::from_secs(30),
            &CancellationToken::new(),
        )
        .expect("trial");
    assert!(
        trial.proofs_satisfied().expect("current"),
        "{:?}",
        trial.stopped_reason()
    );
    assert_eq!(trial.scans().len(), 2);
    assert!(trial.self_test().expect("self test").raw.passed());
    let mut commands = vec![];
    let mut contexts = vec![];
    let mut nonces = vec![];
    for scan in trial.scans() {
        let scan = scan.as_ref().expect("admitted scan");
        let manifest: serde_json::Value =
            serde_json::from_slice(scan.manifest_bytes()).expect("manifest");
        assert_eq!(manifest["subjects"][0]["path"], "src/lib.rs");
        assert!(!manifest.to_string().contains("expected"));
        assert!(!manifest.to_string().contains("proof/"));
        assert!(!manifest.to_string().contains("positive"));
        assert!(!manifest.to_string().contains("negative"));
        assert!(
            !scan
                .isolation()
                .copy_inputs
                .keys()
                .any(|p| p.starts_with("proof/"))
        );
        commands.push(scan.isolation().command.clone());
        contexts.push(manifest["source_context_sha256"].clone());
        nonces.push(manifest["nonce"].clone());
    }
    assert_eq!(commands[0], commands[1]);
    assert_eq!(contexts[0], contexts[1]);
    assert_ne!(nonces[0], nonces[1]);
    assert_eq!(
        fs::read(root.path().join("src/lib.rs")).expect("original source"),
        before
    );
    fs::write(root.path().join("proof/negative.rs"), "outside edit\n").expect("edit");
    assert!(trial.proofs_satisfied().is_err());
}
#[test]
fn an_always_passing_or_crashing_checker_cannot_satisfy_negative_proof() {
    let runtime = runtime();
    let launcher = launcher();
    for crash in [false, true] {
        let checker = if crash {
            CHECKER.replace(" outcome='pass' if data.startswith(b'pub fn add(') else 'fail'"," if not data.startswith(b'pub fn add('):raise RuntimeError('crashed on negative')\n outcome='pass'")
        } else {
            CHECKER.replace(
                "outcome='pass' if data.startswith(b'pub fn add(') else 'fail'",
                "outcome='pass'",
            )
        };
        let root = tempfile::tempdir().expect("source project");
        let project = project(root.path(), &checker);
        let observed = ObservedAssurance::inspect(&project).expect("observe");
        let trial = observed
            .trial_python_guard(
                "arithmetic",
                cases(),
                GuardTrialRuntime {
                    python: &runtime,
                    launcher: &launcher,
                    services: &[],
                },
                Duration::from_secs(30),
                &CancellationToken::new(),
            )
            .expect("trial retains failures");
        assert!(trial.self_test().expect("self-test").raw.passed());
        assert!(!trial.proofs_satisfied().expect("current"));
        assert!(
            trial
                .stopped_reason()
                .expect("stopped")
                .contains("negative")
        );
        assert_eq!(trial.scans().len(), 2);
        if crash {
            let failure = trial.scans()[1].as_ref().err().expect("invalid response");
            assert!(
                String::from_utf8_lossy(
                    &failure
                        .invocation()
                        .expect("raw rejected process")
                        .raw
                        .stderr
                )
                .contains("crashed on negative")
            );
        } else {
            assert_eq!(
                trial.scans()[1]
                    .as_ref()
                    .expect("valid pass, invalid negative proof")
                    .admitted()
                    .outcome,
                GuardVerdict::Pass
            );
        }
    }
}
#[test]
fn incomplete_or_mislabelled_proof_populations_are_refused_before_execution() {
    let root = tempfile::tempdir().expect("project");
    let project = project(root.path(), CHECKER);
    let observed = ObservedAssurance::inspect(&project).expect("observe");
    let runtime = runtime();
    let launcher = launcher();
    for bad in [
        vec![],
        vec![cases().remove(0)],
        {
            let mut c = cases();
            c[1].subjects
                .insert("src/lib.rs".into(), "proof/positive.rs".into());
            c
        },
        {
            let mut c = cases();
            c[0].subjects
                .insert("src/extra.rs".into(), "proof/positive.rs".into());
            c
        },
    ] {
        assert!(
            observed
                .trial_python_guard(
                    "arithmetic",
                    bad,
                    GuardTrialRuntime {
                        python: &runtime,
                        launcher: &launcher,
                        services: &[]
                    },
                    Duration::from_secs(30),
                    &CancellationToken::new()
                )
                .is_err()
        );
    }
}

#[test]
fn failed_self_test_retains_output_and_marks_all_fixture_scans_not_run() {
    let root = tempfile::tempdir().expect("project");
    let checker = CHECKER.replace(
        "print('self-test completed');sys.exit(0)",
        "print('self-test failed');sys.exit(1)",
    );
    let project = project(root.path(), &checker);
    let observed = ObservedAssurance::inspect(&project).expect("observe");
    let runtime = runtime();
    let launcher = launcher();
    let trial = observed
        .trial_python_guard(
            "arithmetic",
            cases(),
            GuardTrialRuntime {
                python: &runtime,
                launcher: &launcher,
                services: &[],
            },
            Duration::from_secs(30),
            &CancellationToken::new(),
        )
        .expect("retained failed trial");
    assert!(!trial.proofs_satisfied().expect("current"));
    assert!(trial.scans().is_empty());
    assert_eq!(
        trial
            .self_test()
            .expect("actual rejected self-test")
            .raw
            .stdout,
        b"self-test failed\n"
    );
    assert!(
        trial
            .stopped_reason()
            .expect("explicit not run")
            .contains("not run")
    );
}

#[test]
fn a_positive_fixture_used_only_in_a_failing_case_is_not_positive_proof() {
    let root = tempfile::tempdir().expect("project");
    let _initial = project(root.path(), CHECKER);
    fs::write(
        root.path().join("src/extra.rs"),
        "pub fn add(a:i64,b:i64)->i64 { a+b }\n",
    )
    .expect("second production subject");
    fs::write(
        root.path().join("proof/unproved-positive.rs"),
        "// actually rejected by the checker\n",
    )
    .expect("unproved positive declaration");
    let path = root.path().join(".qboot/guards/registry.toml");
    let mut registry: toml::Value =
        toml::from_str(&fs::read_to_string(&path).expect("registry")).expect("parse");
    registry["guards"][0]["positive_inputs"]
        .as_array_mut()
        .expect("positive selectors")
        .push(toml::Value::String("proof/unproved-positive.rs".into()));
    fs::write(path, toml::to_string(&registry).expect("registry")).expect("registry");
    let project = Project::load(root.path()).expect("reload");
    let observed = ObservedAssurance::inspect(&project).expect("observe");
    let runtime = runtime();
    let launcher = launcher();
    let mut inputs = cases();
    inputs[0]
        .subjects
        .insert("src/extra.rs".into(), "proof/positive.rs".into());
    inputs[1]
        .subjects
        .insert("src/extra.rs".into(), "proof/unproved-positive.rs".into());
    let result = observed.trial_python_guard(
        "arithmetic",
        inputs,
        GuardTrialRuntime {
            python: &runtime,
            launcher: &launcher,
            services: &[],
        },
        Duration::from_secs(30),
        &CancellationToken::new(),
    );
    assert!(
        result.is_err(),
        "a positive fixture must be exercised in a Pass-expected case, not merely inside an overall failing case"
    );
}

#[test]
fn a_checker_cannot_rewrite_its_subjects_and_claim_the_original_hashes() {
    let checker=CHECKER.replace(" data=pathlib.Path(source['path']).read_bytes()"," data=pathlib.Path(source['path']).read_bytes()\n pathlib.Path(source['path']).write_bytes(b'changed subject in the copy')");
    let root = tempfile::tempdir().expect("source project");
    let project = project(root.path(), &checker);
    let observed = ObservedAssurance::inspect(&project).expect("observe");
    let runtime = runtime();
    let launcher = launcher();
    let source = fs::read(root.path().join("src/lib.rs")).expect("original source");
    let result = observed
        .scan_manifest("arithmetic")
        .expect("manifest")
        .run_isolated_python(
            &runtime,
            &launcher,
            &[],
            Duration::from_secs(10),
            &CancellationToken::new(),
        );
    assert!(
        result.is_err(),
        "a guard may not rewrite its own subjects and report a pass against the original source hashes"
    );
    let rejected = result.err().expect("rejected mutable checker");
    let invocation = rejected.invocation().expect("retain actual denied attempt");
    assert!(String::from_utf8_lossy(&invocation.raw.stderr).contains("PermissionError"));
    assert!(invocation.evidence.inputs_read_only);
    assert_eq!(
        fs::read(root.path().join("src/lib.rs")).expect("original source"),
        source
    );
}
