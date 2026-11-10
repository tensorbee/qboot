//! Source selection is engine-derived evidence, never a normalized model response.
#![allow(clippy::unwrap_used)]
use super::{binding_tests::original, resolve};
use serde_json::{Value, json};
fn response(first: usize, last: usize) -> Value {
    json!({"field":"/reason","ruling":"unsupported","explanation":"The selected original source supports this assessment.","source_refs": if first == last { json!([first]) } else { json!([{ "first":first,"last":last }]) }})
}
#[test]
fn references_derive_exact_original_identity_and_literal_span() {
    let input = original();
    let doc = &input["inputs"]["feature_sources"]["approved_documents"][0];
    let text = doc["text"].as_str().unwrap();
    let first = text.split_inclusive("\n\n").next().unwrap();
    let selected = resolve(&input, &response(0, 0)).unwrap();
    assert_eq!(
        selected,
        json!([{"path":doc["path"],"sha256":doc["sha256"],"basis":doc["basis"],"quote":first}])
            .as_array()
            .unwrap()
            .clone()
    );
    let n = text.split_inclusive("\n\n").count().max(1);
    let all = resolve(
        &input,
        &json!({"ruling":"supported","source_refs":(0..n).collect::<Vec<_>>()}),
    )
    .unwrap();
    assert_eq!(
        all.iter()
            .map(|r| r["quote"].as_str().unwrap())
            .collect::<String>(),
        text
    );
}
#[test]
fn source_spans_refuse_unknown_reversed_cross_file_and_forged_identity() {
    let input = original();
    let text = input["inputs"]["feature_sources"]["approved_documents"][0]["text"]
        .as_str()
        .unwrap();
    let n = text.split_inclusive("\n\n").count().max(1);
    for bad in [
        response(4095, 4095),
        response(1, 0),
        response(0, n),
        json!({"field":"/reason","ruling":"unsupported","source_refs":[{"first":0,"last":0,"path":"guard_observations"}]}),
        json!({"field":"/reason","ruling":"unsupported","source_refs":[]}),
        json!({"field":"/reason","ruling":"supported","citations":[]}),
    ] {
        assert!(resolve(&input, &bad).is_err(), "{bad}");
    }
    let uncertain = json!({"field":"/reason","ruling":"uncertain","source_refs":[]});
    assert!(resolve(&input, &uncertain).unwrap().is_empty());
}
#[test]
fn empty_only_original_source_is_not_supporting_evidence() {
    let mut input = original();
    let doc = &mut input["inputs"]["feature_sources"]["approved_documents"][0];
    doc["text"] = "".into();
    doc["sha256"] = crate::hash::sha256_hex(b"").into();
    assert!(resolve(&input, &response(0, 0)).is_err());
}

#[test]
fn long_unicode_paragraphs_keep_every_byte_and_bound_selected_quotes() {
    let mut input = original();
    let text = "界".repeat(1400) + "\r\n@source:0 3\nend";
    let doc = &mut input["inputs"]["feature_sources"]["approved_documents"][0];
    doc["text"] = text.clone().into();
    doc["sha256"] = crate::hash::sha256_hex(text.as_bytes()).into();
    let mut reconstructed = String::new();
    for id in 0..3 {
        let evidence = resolve(&input, &response(id, id)).unwrap();
        let quote = evidence[0]["quote"].as_str().unwrap();
        assert!(quote.chars().count() <= 600);
        reconstructed.push_str(quote);
    }
    assert_eq!(reconstructed, text);
    assert!(resolve(&input, &response(0, 1)).is_err());
}

#[test]
fn selected_evidence_preserves_the_existing_citation_path_bound() {
    let mut input = original();
    let path = "a/".repeat(260) + "source.md";
    input["inputs"]["feature_sources"]["approved_documents"][0]["path"] = path.into();
    assert!(resolve(&input, &response(0, 0)).is_err());
}
