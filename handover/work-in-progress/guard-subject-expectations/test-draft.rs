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
    inputs[1].subjects.insert(
        "src/extra.rs".into(),
        "proof/undetected-negative.rs".into(),
    );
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
