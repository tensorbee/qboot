//! M1 acceptance (spec/12, spec/13 §5 step 9): every schema compiles, and the
//! sample instances in `crates/qboot-testkit/fixtures/schemas/<schema>/` validate.
//! Run by `cargo xtask schemas --check`.

// Test helpers may panic on setup failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use qboot_model::SchemaStore;
use serde_json::Value;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../qboot-testkit/fixtures/schemas")
}

fn store() -> SchemaStore {
    SchemaStore::builtin().unwrap_or_else(|e| panic!("schemas do not compile: {e}"))
}

#[test]
fn every_schema_compiles() {
    let s = store();
    assert!(s.names().count() >= 11);
}

#[test]
fn every_output_schema_has_a_valid_sample() {
    let s = store();
    let mut checked = 0;
    for name in s.names().filter(|n| *n != "common") {
        let dir = fixtures().join(name);
        let entries = fs::read_dir(&dir)
            .unwrap_or_else(|_| panic!("no sample instances in {}", dir.display()));
        let mut count = 0;
        for entry in entries {
            let path = entry.expect("dir entry").path();
            let text = fs::read_to_string(&path).expect("read sample");
            let value: Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let issues = s.validate(name, &value).expect("known schema");
            assert!(issues.is_empty(), "{}: {issues:#?}", path.display());
            count += 1;
        }
        assert!(count > 0, "{name}: needs at least one sample");
        checked += count;
    }
    assert!(checked >= 10);
}

#[test]
fn samples_with_a_broken_field_are_rejected() {
    let s = store();
    let text = fs::read_to_string(fixtures().join("question_batch/round-architecture.json"))
        .expect("sample");
    let mut value: Value = serde_json::from_str(&text).expect("json");
    value["questions"][0]["priority"] = Value::from(9);
    value["questions"][1]["key"] = Value::from("Q-ARC-001");
    let issues = s.validate("question_batch", &value).expect("known schema");
    let paths: Vec<&str> = issues.iter().map(|i| i.path.as_str()).collect();
    assert!(paths.contains(&"/questions/0/priority"), "{issues:?}");
    assert!(paths.contains(&"/questions/1/key"), "{issues:?}");
}
