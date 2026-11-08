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

#[test]
fn audit_archives_keep_complete_attempt_bytes_and_remain_readable_after_source_edits() {
    use qboot_core::assurance::{ScanAudit, SelfTestAudit, read_guard_audit};
    let root = tempfile::tempdir().expect("project");
    let binary_checker = CHECKER.replace(
        "print('self-test completed');sys.exit(0)",
        "sys.stdout.buffer.write(b'\\x1b[31m\\x00\\xff\\r\\nunterminated');sys.exit(0)",
    );
    let project = project(root.path(), &binary_checker);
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
        .expect("trial");
    let saved = trial.persist_audit().expect("archive");
    let view =
        read_guard_audit(&project, saved.id(), saved.sha256()).expect("unverified audit history");
    view.require_sources_current(&project)
        .expect("current source witnesses");
    assert!(
        trial
            .proofs_satisfied()
            .expect("private archive does not change observed source")
    );
    assert_eq!(view.record().guard_id, "arithmetic");
    assert_eq!(view.record().cases.len(), 2);
    assert!(view.record().not_run_cases.is_empty());
    let SelfTestAudit::Attempted { invocation } = &view.record().self_test else {
        panic!("self-test must be retained")
    };
    assert_eq!(
        invocation.raw.stdout().expect("raw stdout"),
        trial.self_test().expect("actual self-test").raw.stdout
    );
    assert_eq!(
        invocation.raw.stdout().expect("exact binary bytes"),
        b"\x1b[31m\x00\xff\r\nunterminated"
    );
    for (archived, original) in view.record().scans.iter().zip(trial.scans()) {
        let ScanAudit::ProtocolAdmitted {
            manifest_hex,
            invocation,
            ..
        } = archived
        else {
            panic!("scan expected")
        };
        let original = original.as_ref().expect("actual completed scan");
        assert_eq!(hex_for_test(original.manifest_bytes()), *manifest_hex);
        assert_eq!(
            invocation.raw.stdout().expect("raw bytes"),
            original.raw().stdout
        );
        assert_eq!(
            invocation.raw.stderr().expect("raw bytes"),
            original.raw().stderr
        );
    }
    fs::write(root.path().join("proof/negative.rs"), "outside change\n").expect("outside edit");
    assert!(view.require_sources_current(&project).is_err());
    let stale = trial
        .persist_audit()
        .expect("failed/stale observations must still be archivable");
    assert_ne!(stale.id(), saved.id());
    let stale = read_guard_audit(&project, stale.id(), stale.sha256())
        .expect("stale history still readable");
    assert!(stale.record().source_error_at_save.is_some());
    assert_eq!(stale.record().scans.len(), 2);
}
fn hex_for_test(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn failed_or_unrun_guard_work_is_archived_without_inventing_completed_cases() {
    use qboot_core::assurance::{SelfTestAudit, read_guard_audit};
    let root = tempfile::tempdir().expect("project");
    let checker = CHECKER.replace(
        "print('self-test completed');sys.exit(0)",
        "print('failed self-test');sys.exit(1)",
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
        .expect("failed trial retained");
    let saved = trial.persist_audit().expect("archive failed trial");
    let view = read_guard_audit(&project, saved.id(), saved.sha256()).expect("history");
    assert!(view.record().scans.is_empty());
    assert_eq!(view.record().not_run_cases, vec!["positive", "negative"]);
    let SelfTestAudit::Attempted { invocation } = &view.record().self_test else {
        panic!("actual failed self-test")
    };
    assert_eq!(invocation.raw.exit_code, Some(1));
    assert_eq!(
        invocation.raw.stdout().expect("raw output"),
        b"failed self-test\n"
    );
    assert!(
        view.record()
            .stopped_reason
            .as_deref()
            .expect("stopped")
            .contains("not run")
    );
}

#[test]
fn audit_writes_refuse_redirected_directories_and_retry_without_repeating_checks() {
    use qboot_core::assurance::read_guard_audit;
    let root = tempfile::tempdir().expect("project");
    let outside = tempfile::tempdir().expect("owned outside directory");
    let project = project(root.path(), CHECKER);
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
        .expect("trial");
    let target = root.path().join(".qboot/guards/trial-audits");
    std::os::unix::fs::symlink(outside.path(), &target).expect("hostile directory replacement");
    assert!(trial.persist_audit().is_err());
    assert_eq!(
        fs::read_dir(outside.path())
            .expect("outside untouched")
            .count(),
        0
    );
    fs::remove_file(target).expect("remove owned symlink");
    let saved = trial.persist_audit().expect("retry retained data");
    let view = read_guard_audit(&project, saved.id(), saved.sha256()).expect("read retry");
    assert_eq!(view.record().scans.len(), 2);
    assert_eq!(
        trial.scans()[0]
            .as_ref()
            .expect("retained actual invocation")
            .manifest_bytes(),
        match &view.record().scans[0] {
            qboot_core::assurance::ScanAudit::ProtocolAdmitted { manifest_hex, .. } =>
                decode_hex_test(manifest_hex),
            _ => panic!("completed scan expected"),
        }
    );
}
fn decode_hex_test(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|n| u8::from_str_radix(&s[n..n + 2], 16).expect("hex fixture"))
        .collect()
}

#[test]
fn changed_archive_bytes_permissions_identities_and_rehashed_flags_are_refused() {
    use qboot_core::assurance::{GuardTrialAudit, SelfTestAudit, read_guard_audit};
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().expect("project");
    let project = project(root.path(), CHECKER);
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
        .expect("trial");
    let saved = trial.persist_audit().expect("archive");
    let path = root.path().join(saved.path());
    let original = fs::read(&path).expect("saved");
    assert_eq!(
        fs::metadata(&path).expect("metadata").permissions().mode() & 0o777,
        0o600
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("permission edit");
    assert!(read_guard_audit(&project, saved.id(), saved.sha256()).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("restore");
    let mut data: GuardTrialAudit = serde_json::from_slice(&original).expect("archive data");
    let SelfTestAudit::Attempted { invocation } = &mut data.self_test else {
        panic!("actual self-test")
    };
    invocation.raw.stdout_hex = "zz".into();
    let changed = serde_json::to_vec_pretty(&data).expect("canonical corrupted data");
    fs::write(&path, &changed).expect("outside edit");
    assert!(read_guard_audit(&project, saved.id(), saved.sha256()).is_err());
    assert!(
        read_guard_audit(&project, saved.id(), &sha256_hex(&changed))
            .err()
            .expect("bad raw evidence")
            .to_string()
            .contains("invalid archived process bytes")
    );
    let mut flagged = String::from_utf8(original.clone()).expect("JSON");
    let closing = flagged.rfind('}').expect("object end");
    flagged.insert_str(closing, ",\n  \"approved\": true\n");
    fs::write(&path, &flagged).expect("flag injection");
    assert!(read_guard_audit(&project, saved.id(), &sha256_hex(flagged.as_bytes())).is_err());
    fs::write(&path, &original).expect("restore original audit");
    assert!(read_guard_audit(&project, "../../outside", saved.sha256()).is_err());
}

#[test]
fn an_unavailable_self_test_does_not_invent_raw_process_output() {
    use qboot_core::assurance::{SelfTestAudit, read_guard_audit};
    let root = tempfile::tempdir().expect("project");
    let project = project(root.path(), CHECKER);
    let observed = ObservedAssurance::inspect(&project).expect("observe");
    let runtime = runtime();
    let launcher = launcher();
    let cancelled = CancellationToken::new();
    cancelled.cancel();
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
            &cancelled,
        )
        .expect("unavailable trial retained");
    let saved = trial.persist_audit().expect("audit unavailable work");
    let view = read_guard_audit(&project, saved.id(), saved.sha256()).expect("history");
    let SelfTestAudit::Unavailable { reason } = &view.record().self_test else {
        panic!("no raw process result exists")
    };
    assert!(reason.contains("cancelled"));
    assert!(view.record().scans.is_empty());
    assert_eq!(view.record().not_run_cases, vec!["positive", "negative"]);
}

// Pending regression to append to guard_proofs.rs AFTER qualification-3 ends.
// Not compiled or run. Uses that integration suite's existing helpers.
#[test]
fn a_detected_negative_cannot_hide_a_second_undetected_negative() {
    let root = tempfile::tempdir().expect("project");
    let _initial = project(root.path(), CHECKER);
    fs::write(
        root.path().join("src/extra.rs"),
        "pub fn add(a:i64,b:i64)->i64 { a+b }\n",
    )
    .expect("second production subject");
    fs::write(
        root.path().join("proof/undetected-negative.rs"),
        "pub fn add(a:i64,b:i64)->i64 { a+b } // declared negative not detected\n",
    )
    .expect("second declared negative");
    let path = root.path().join(".qboot/guards/registry.toml");
    let mut registry: toml::Value =
        toml::from_str(&fs::read_to_string(&path).expect("registry")).expect("parse");
    registry["guards"][0]["negative_inputs"]
        .as_array_mut()
        .expect("negative selectors")
        .push(toml::Value::String("proof/undetected-negative.rs".into()));
    fs::write(path, toml::to_string(&registry).expect("registry")).expect("registry");
    let project = Project::load(root.path()).expect("reload");
    let observed = ObservedAssurance::inspect(&project).expect("observation");
    let runtime = runtime();
    let launcher = launcher();
    let mut inputs = cases();
    inputs[0]
        .subjects
        .insert("src/extra.rs".into(), "proof/positive.rs".into());
    inputs[1]
        .subjects
        .insert("src/extra.rs".into(), "proof/undetected-negative.rs".into());
    let trial = observed
        .trial_python_guard(
            "arithmetic",
            inputs,
            GuardTrialRuntime {
                python: &runtime,
                launcher: &launcher,
                services: &[],
            },
            Duration::from_secs(30),
            &CancellationToken::new(),
        )
        .expect("retain the actual failed fixture expectations");
    let scan = trial.scans()[1].as_ref().expect("protocol-admitted scan");
    assert_eq!(scan.admitted().outcome, GuardVerdict::Fail);
    assert_eq!(scan.admitted().failed_subjects, 1);
    assert_eq!(scan.admitted().passed_subjects, 1);
    assert!(
        !trial.proofs_satisfied().expect("current observations"),
        "one detected negative must not count as detecting both negative fixtures"
    );
}

#[test]
fn a_guard_must_reject_the_expected_subject_instead_of_another_one() {
    let checker = CHECKER.replace(
        "outcome='pass' if all(row['outcome']=='pass' for row in rows) else 'fail'",
        "if any(row['outcome']=='fail' for row in rows):\n rows[0]['outcome'],rows[1]['outcome']=rows[1]['outcome'],rows[0]['outcome']\noutcome='pass' if all(row['outcome']=='pass' for row in rows) else 'fail'",
    );
    let root = tempfile::tempdir().expect("project");
    let _initial = project(root.path(), &checker);
    fs::write(root.path().join("src/extra.rs"), "// second subject\n").expect("second subject");
    let project = Project::load(root.path()).expect("reload");
    let observed = ObservedAssurance::inspect(&project).expect("observe");
    let runtime = runtime();
    let launcher = launcher();
    let mut inputs = cases();
    for case in &mut inputs {
        case.subjects
            .insert("src/extra.rs".into(), "proof/positive.rs".into());
    }
    let trial = observed
        .trial_python_guard(
            "arithmetic",
            inputs,
            GuardTrialRuntime {
                python: &runtime,
                launcher: &launcher,
                services: &[],
            },
            Duration::from_secs(30),
            &CancellationToken::new(),
        )
        .expect("retain actual results");
    let scan = trial.scans()[1].as_ref().expect("protocol-admitted scan");
    assert_eq!(scan.admitted().outcome, GuardVerdict::Fail);
    assert_eq!(scan.admitted().failed_subjects, 1);
    assert_eq!(scan.admitted().passed_subjects, 1);
    let raw: serde_json::Value = serde_json::from_slice(&scan.raw().stdout).expect("response");
    let rows = raw["subjects"].as_array().expect("rows");
    assert!(
        rows.iter()
            .any(|r| r["path"] == "src/lib.rs" && r["outcome"] == "pass")
    );
    assert!(
        rows.iter()
            .any(|r| r["path"] == "src/extra.rs" && r["outcome"] == "fail")
    );
    assert!(
        !trial.proofs_satisfied().expect("current observations"),
        "the same totals with the wrong subject rejected cannot satisfy fixture expectations"
    );
}

#[test]
fn complete_subject_expectations_accept_two_actually_detected_negative_fixtures() {
    let root = tempfile::tempdir().expect("project");
    let _initial = project(root.path(), CHECKER);
    fs::write(root.path().join("src/extra.rs"), "// second subject\n").expect("second subject");
    fs::write(
        root.path().join("proof/second-negative.rs"),
        "// a different rejected fixture\n",
    )
    .expect("second negative");
    let path = root.path().join(".qboot/guards/registry.toml");
    let mut registry: toml::Value =
        toml::from_str(&fs::read_to_string(&path).expect("registry")).expect("parse");
    registry["guards"][0]["negative_inputs"]
        .as_array_mut()
        .expect("negative selectors")
        .push(toml::Value::String("proof/second-negative.rs".into()));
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
        .insert("src/extra.rs".into(), "proof/second-negative.rs".into());
    let trial = observed
        .trial_python_guard(
            "arithmetic",
            inputs,
            GuardTrialRuntime {
                python: &runtime,
                launcher: &launcher,
                services: &[],
            },
            Duration::from_secs(30),
            &CancellationToken::new(),
        )
        .expect("trial");
    assert!(trial.proofs_satisfied().expect("current observations"));
    assert!(trial.stopped_reason().is_none());
    assert_eq!(trial.scans().len(), 2);
    let scan = trial.scans()[1].as_ref().expect("protocol-admitted scan");
    assert_eq!(scan.admitted().outcome, GuardVerdict::Fail);
    assert_eq!(scan.admitted().failed_subjects, 2);
    assert_eq!(scan.admitted().passed_subjects, 0);
}
