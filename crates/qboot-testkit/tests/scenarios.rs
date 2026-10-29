//! Scenario files load (spec/13 §3), including fault lists in TOML.

// Test helpers may panic on setup failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;

use qboot_testkit::mock::{Fault, Scenario};

#[test]
fn smoke_scenario_loads_with_faults_and_responses() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/scenarios/smoke");
    let scenario = Scenario::load(&dir).expect("load");
    assert_eq!(scenario.calls.len(), 2);
    assert_eq!(scenario.calls[0].faults, vec![Fault::SchemaInvalid]);
    assert_eq!(scenario.calls[1].faults, vec![Fault::ThinkInline]);
    assert_eq!(scenario.calls[1].chunk_size, 24);
    assert!(scenario.calls[1].output.contains("\"questions\""));
}

#[test]
fn table_faults_parse() {
    let scenario: Scenario = toml::from_str(
        "[[call]]\nrole = \"x\"\nfaults = [\"http_500\", { disconnect_after_bytes = 40 }]\n",
    )
    .expect("parse");
    assert_eq!(
        scenario.calls[0].faults,
        vec![Fault::Http500, Fault::DisconnectAfterBytes(40)]
    );
}
