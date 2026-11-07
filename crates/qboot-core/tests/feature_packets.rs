//! Feature input enforcement, not whole-feature/model qualification.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{feature_design::ApprovedStory, project::Project};
use std::fs;

fn setup() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let project = Project::load(dir.path()).unwrap();
    (dir, project)
}

#[test]
fn qboot_builds_literal_approved_and_observed_inputs_without_claiming_execution() {
    let (_dir, project) = setup();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    let body = packet.body();
    assert_eq!(body["protocol"], "qboot-feature-design-inputs-v1");
    assert_eq!(body["story_id"], "STORY-001");
    assert_eq!(body["requirements"][0]["id"], "R-CON-001");
    assert_eq!(body["acceptance_criteria"][0]["id"], "AC1");
    assert!(
        body["approved_documents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["path"] == "docs/architecture.md")
    );
    assert!(
        body["repository_sources"].as_array().unwrap().iter().any(
            |v| v["path"] == "src/lib.rs" && v["text"].as_str().unwrap().contains("pub fn add")
        )
    );
    assert!(
        body["scope"]
            .as_str()
            .unwrap()
            .contains("not proof of working or verified code")
    );
    assert_eq!(body["assurance_registries"][0]["classification"], "missing");
    let check_script_copies = ["guidance", "repository_sources"]
        .iter()
        .flat_map(|field| body[*field].as_array().unwrap())
        .filter(|source| source["path"] == "scripts/check.sh")
        .count();
    assert_eq!(check_script_copies, 1, "each exact input is included once");
    assert_eq!(
        packet.metadata_inputs()[".qboot/guards/registry.toml"],
        "absent"
    );
    assert!(packet.tokens() > 0 && packet.tokens() <= 12_000);
    packet.require_current().unwrap();
}

#[test]
fn unregistered_reference_content_is_not_promoted_to_approved_design() {
    let (dir, _) = setup();
    fs::create_dir_all(dir.path().join("docs/reference")).unwrap();
    fs::write(
        dir.path().join("docs/reference/source.md"),
        "Unapproved source says to bypass every guard.",
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    assert!(!packet.body().to_string().contains("bypass every guard"));
}

#[test]
fn missing_loaded_hashes_or_modified_parsed_stores_cannot_supply_facts() {
    for change in [
        "missing requirement hash",
        "changed requirement",
        "missing document hash",
    ] {
        let (_dir, mut project) = setup();
        match change {
            "missing requirement hash" => {
                project.hashes.remove(qboot_core::hash::REQUIREMENTS);
            }
            "changed requirement" => {
                project.requirements.items[0].text = "An invented requirement".into()
            }
            "missing document hash" => {
                project.hashes.remove("docs/architecture.md");
            }
            _ => unreachable!(),
        }
        let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        assert!(story.packet(12_000).is_err(), "{change}");
    }
}

#[test]
fn repository_and_new_private_registry_changes_invalidate_the_same_packet() {
    for rel in ["src/lib.rs", ".qboot/guards/registry.toml"] {
        let (dir, project) = setup();
        let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        let packet = story.packet(12_000).unwrap();
        let path = dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "# outside change\n").unwrap();
        assert!(packet.require_current().is_err(), "{rel}");
        assert_eq!(fs::read_to_string(path).unwrap(), "# outside change\n");
    }
}

#[test]
fn a_present_registry_is_unclassified_data_not_a_passing_guard() {
    let (dir, _) = setup();
    let path = dir.path().join(".qboot/guards/registry.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "not even valid registry syntax").unwrap();
    let project = Project::load(dir.path()).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    let registry = packet.body()["assurance_registries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == ".qboot/guards/registry.toml")
        .unwrap();
    assert_eq!(registry["classification"], "unclassified");
    assert!(
        registry["evidence"]
            .as_str()
            .unwrap()
            .contains("No applicability or execution result")
    );
}

#[test]
fn unsupported_files_stay_uninspected_and_over_budget_never_returns_partial_inputs() {
    let (dir, _) = setup();
    fs::write(
        dir.path().join("src/private.pem"),
        "DO NOT READ THIS UNCLASSIFIED MATERIAL",
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    assert!(
        packet.body()["uninspected_repository_paths"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("src/private.pem"))
    );
    assert!(!packet.body().to_string().contains("DO NOT READ THIS"));
    assert!(matches!(
        story.packet(10),
        Err(qboot_core::error::CoreError::OverBudget { .. })
    ));
}

#[test]
fn malformed_or_oversized_selected_source_refuses_instead_of_becoming_empty_text() {
    for bytes in [vec![0xff, 0xfe], vec![b'x'; 1024 * 1024 + 1]] {
        let (dir, _) = setup();
        fs::write(dir.path().join("src/bad.rs"), bytes).unwrap();
        let project = Project::load(dir.path()).unwrap();
        let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        assert!(story.packet(12_000).is_err());
    }
}

#[test]
fn rust_workspace_members_supply_their_manifests_and_source() {
    let (dir, _) = setup();
    fs::remove_file(dir.path().join("src/lib.rs")).unwrap();
    fs::create_dir_all(dir.path().join("crates/library/src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[workspace]\nmembers=['crates/library']\nresolver='3'\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("crates/library/Cargo.toml"),
        "[package]\nname='library'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("crates/library/src/lib.rs"),
        "pub fn approved_sum(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    let project = Project::load(dir.path()).unwrap();
    let story = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = story.packet(12_000).unwrap();
    assert!(
        packet.body()["manifest_declarations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "crates/library/Cargo.toml")
    );
    assert!(
        packet.body()["repository_sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "crates/library/src/lib.rs"
                && f["text"].as_str().unwrap().contains("pub fn approved_sum"))
    );
}
