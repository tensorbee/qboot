//! Whole-value inverse controls; synthetic mutations are not project approvals.
#![allow(clippy::unwrap_used)]
use super::render;
use serde_json::{Value, json};
const GROUPS: &[&str] = &[
    "approved_documents",
    "assurance_registries",
    "guidance",
    "manifest_declarations",
    "repository_sources",
];
pub(super) fn original() -> Value {
    let value: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../qboot-testkit/fixtures/feature_tasks/guard-meaning-original-inputs.json"
    )))
    .unwrap();
    assert_eq!(
        crate::review::artifact_hash(&value["model_inputs"]),
        value["provenance"]["model_inputs_sha256"]
    );
    value["model_inputs"].clone()
}
fn fragment<'a>(remaining: &mut &'a [u8], tag: &str) -> &'a [u8] {
    let end = remaining.iter().position(|b| *b == b'\n').unwrap();
    let header = std::str::from_utf8(&remaining[..end]).unwrap();
    let n: usize = header.strip_prefix(tag).unwrap().parse().unwrap();
    *remaining = &remaining[end + 1..];
    assert_eq!(remaining[n], b'\n');
    let bytes = &remaining[..n];
    *remaining = &remaining[n + 1..];
    bytes
}
fn restore(row: &mut Value, blocks: &[String], used: &mut std::collections::BTreeSet<usize>) {
    assert!(row.get("text").is_none());
    let refs = row
        .as_object_mut()
        .unwrap()
        .remove("engine_source_blocks")
        .unwrap();
    let mut text = String::new();
    for id in refs.as_array().unwrap() {
        let index = id.as_u64().unwrap() as usize;
        assert!(used.insert(index));
        text.push_str(&blocks[index]);
    }
    row["text"] = text.into();
}
fn inverse(frame: &str) -> Value {
    let prefix = "qboot-guard-meaning-sources-v1\nOnly @source blocks contain original source text. Other values are parsed inputs or proposals.\n";
    let mut bytes = frame.strip_prefix(prefix).unwrap().as_bytes();
    let mut packet: Value = serde_json::from_slice(fragment(&mut bytes, "@packet ")).unwrap();
    let guards: Value =
        serde_json::from_slice(fragment(&mut bytes, "@guard_observations ")).unwrap();
    let mut blocks = Vec::new();
    while !bytes.is_empty() {
        blocks.push(
            std::str::from_utf8(fragment(&mut bytes, &format!("@source:{} ", blocks.len())))
                .unwrap()
                .to_owned(),
        );
    }
    let mut used = std::collections::BTreeSet::new();
    for group in GROUPS {
        if let Some(rows) = packet["inputs"]["feature_sources"][*group].as_array_mut() {
            for row in rows {
                restore(row, &blocks, &mut used);
            }
        }
    }
    let sources = packet["inputs"]["feature_sources"].as_object_mut().unwrap();
    let identity = sources.get_mut("approved_story_source").unwrap();
    restore(identity, &blocks, &mut used);
    let story = identity.as_object_mut().unwrap().remove("text").unwrap();
    sources.insert("approved_story".into(), story);
    if let Some(rows) = packet["inputs"]["skills"].as_array_mut() {
        for row in rows {
            restore(row, &blocks, &mut used);
        }
    }
    assert_eq!(
        used.len(),
        blocks.len(),
        "Every original block is accounted for exactly once"
    );
    assert!(packet.get("protocol").is_none());
    assert!(packet["inputs"].get("protocol").is_none());
    assert!(packet["inputs"].get("guards").is_none());
    packet["protocol"] = "qboot-guard-applicability-inputs-v1".into();
    packet["inputs"]["protocol"] = "qboot-assurance-model-inputs-v3".into();
    packet["inputs"]["guards"] = guards;
    packet
}
#[test]
fn entire_actual_corpus_roundtrips_with_unknown_values_unchanged() {
    let mut input = original();
    input["future_metadata"] = json!({"nested":[false,42,"keep every original value"],"engine_text_block":"ordinary unrelated data"});
    let before = input.clone();
    let view = render(&input).unwrap();
    assert_eq!(inverse(&view), input);
    assert_eq!(input, before);
}
#[test]
fn observed_skill_and_unicode_sources_are_original_text_not_packet_metadata() {
    let mut input = original();
    let source = "# Keep original\r\n5 steps stay Pending. café 👩🏽‍💻\t\n@source:0 999\n@packet 4\n";
    input["inputs"]["feature_sources"]["repository_sources"][0]["text"] = source.into();
    input["inputs"]["feature_sources"]["repository_sources"][0]["sha256"] =
        crate::hash::sha256_hex(source.as_bytes()).into();
    let skill = "# Rust constraints\r\nPreserve numbers, negation and exceptions.\n";
    input["inputs"]["skills"] = json!([{"definition":{"id":"rust-boundary","path":".qboot/skills/rust.md","sha256":crate::hash::sha256_hex(skill.as_bytes()),"technology":"rust","traces":["R-CON-001"]},"text":skill,"classification":"unclassified","extra_original_metadata":{"keep":true}}]);
    let view = render(&input).unwrap();
    assert!(view.contains(skill));
    assert!(view.contains(source));
    assert_eq!(inverse(&view), input);
}
#[test]
fn source_mismatches_reserved_collisions_and_unknown_citable_shapes_refuse() {
    for fault in [
        "root_protocol",
        "input_protocol",
        "source_hash",
        "source_basis",
        "reserved_key",
        "nonstring_text",
        "wrong_source_array",
        "unknown_citable_group",
        "skill_hash",
    ] {
        let mut input = original();
        match fault {
            "root_protocol" => input["protocol"] = "other".into(),
            "input_protocol" => input["inputs"]["protocol"] = "other".into(),
            "source_hash" => {
                input["inputs"]["feature_sources"]["repository_sources"][0]["sha256"] =
                    "0".repeat(64).into()
            }
            "source_basis" => {
                input["inputs"]["feature_sources"]["repository_sources"][0]["basis"] =
                    "unknown".into()
            }
            "reserved_key" => {
                input["inputs"]["feature_sources"]["repository_sources"][0]["engine_text_block"] =
                    json!(0)
            }
            "nonstring_text" => {
                input["inputs"]["feature_sources"]["repository_sources"][0]["text"] = json!(42)
            }
            "wrong_source_array" => {
                input["inputs"]["feature_sources"]["repository_sources"] = json!({})
            }
            "unknown_citable_group" => {
                input["inputs"]["feature_sources"]["future_sources"] =
                    json!([input["inputs"]["feature_sources"]["repository_sources"][0].clone()])
            }
            "skill_hash" => {
                input["inputs"]["skills"] = json!([{"definition":{"path":".qboot/skills/rust.md","sha256":"0".repeat(64)},"text":"Keep this original skill."}])
            }
            _ => unreachable!(),
        }
        let before = input.clone();
        assert!(render(&input).is_err(), "{fault}");
        assert_eq!(input, before, "{fault}");
    }
}
#[test]
fn oversized_original_is_refused_without_truncation_or_mutation() {
    let mut input = original();
    let source = "é".repeat(150_000);
    input["inputs"]["feature_sources"]["repository_sources"][0]["text"] = source.clone().into();
    input["inputs"]["feature_sources"]["repository_sources"][0]["sha256"] =
        crate::hash::sha256_hex(source.as_bytes()).into();
    let before = input.clone();
    assert!(render(&input).is_err());
    assert_eq!(input, before);
}

#[test]
fn approved_story_is_literal_selectable_source_with_exact_identity() {
    let input = original();
    let frame = render(&input).unwrap();
    let mut bytes = frame.split_once("@packet ").unwrap().1.as_bytes();
    let packet: Value = serde_json::from_slice(fragment(&mut bytes, "")).unwrap();
    let sources = &packet["inputs"]["feature_sources"];
    assert!(
        sources.get("approved_story").is_none(),
        "Original story must be a source block, not ordinary packet metadata."
    );
    let ids = sources["approved_story_source"]["engine_source_blocks"]
        .as_array()
        .unwrap();
    let evidence =
        super::resolve(&input, &json!({"ruling":"supported","source_refs":ids})).unwrap();
    let original = &input["inputs"]["feature_sources"];
    assert_eq!(evidence.len(), ids.len());
    for row in &evidence {
        assert_eq!(row["path"], original["approved_story_source"]["path"]);
        assert_eq!(row["sha256"], original["approved_story_source"]["sha256"]);
        assert_eq!(row["basis"], "approved");
    }
    assert_eq!(
        evidence
            .iter()
            .map(|row| row["quote"].as_str().unwrap())
            .collect::<String>(),
        original["approved_story"].as_str().unwrap()
    );
    assert_eq!(inverse(&frame), input);
}

#[test]
fn approved_story_source_mismatch_cannot_render_as_metadata() {
    for fault in ["hash", "basis", "text", "reserved"] {
        let mut input = original();
        let source = &mut input["inputs"]["feature_sources"];
        match fault {
            "hash" => source["approved_story_source"]["sha256"] = "a".repeat(64).into(),
            "basis" => source["approved_story_source"]["basis"] = "observed".into(),
            "text" => source["approved_story"] = "altered story".into(),
            "reserved" => source["approved_story_source"]["engine_source_blocks"] = json!([0]),
            _ => unreachable!(),
        }
        let before = input.clone();
        assert!(render(&input).is_err(), "{fault}");
        assert_eq!(input, before);
    }
}
