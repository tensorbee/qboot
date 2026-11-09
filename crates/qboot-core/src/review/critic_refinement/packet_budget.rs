//! Actual refused complete request, not a synthetic shortened candidate.
use super::*;

const RAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../qboot-testkit/fixtures/feature_tasks/guard-critic-correction-call.json"
));
const MARKER: &str = "## Exact candidate and selected critic field\n";
const CAPTION: &str = "one current finding, not a complete actual response";
const RETRY: &str = " Use exact text from this unit or a permitted active ID/current check. Preserve valid findings and their severity; this retry requests admissible evidence, not a passing verdict.";

#[test]
fn real_guard_critic_request_fits_without_losing_sources_candidate_or_finding() {
    assert_eq!(
        crate::hash::sha256_hex(RAW.as_bytes()),
        "27becd483fe0eca62f5e5f8153f00bcc9cd38fdf41a13f9df45c292a1c263105"
    );
    let log: Value = serde_json::from_str(RAW).unwrap();
    assert_eq!(log["role"], ROLE);
    assert_eq!(log["attempts"][0]["error_code"], "model.input_budget");
    assert_eq!(log["attempts"][0]["raw"], "");
    let mut request = log["attempts"][0]["request"].clone();
    assert_eq!(
        qboot_model::tokens::estimate(&request.to_string()).tokens,
        6070
    );
    let user = request["messages"][1]["content"]
        .as_str()
        .unwrap()
        .to_owned();
    let (before, rest) = user.split_once(MARKER).unwrap();
    let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    let original = stream.next().unwrap().unwrap();
    let after = &rest[stream.byte_offset()..];
    let field = &original["selected_field"];
    let response = json!({"lens":original["lens"],"findings":[field["finding"]]});
    let issues: Vec<_> = field["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| Issue::new(field["path"].as_str().unwrap(), s.as_str().unwrap()))
        .collect();
    let plan = edits::Plan::build(&response, &issues).unwrap().first();
    assert_eq!(
        plan.field_view(&response).unwrap(),
        *field,
        "The original full private view must remain reconstructable."
    );
    let compact = packet(
        original["lens"].as_str().unwrap(),
        &original["candidate"],
        &response,
        &plan,
    )
    .unwrap();
    request["messages"][1]["content"] = format!("{before}{MARKER}{compact}{after}").into();
    let tokens = qboot_model::tokens::estimate(&request.to_string()).tokens;
    assert!(
        tokens <= 6000,
        "Complete actual guard correction needs {tokens}; cap stays 6000."
    );
    assert_eq!(compact["candidate"], original["candidate"]);
    assert_eq!(compact["lens"], original["lens"]);
    assert_eq!(
        request["messages"][0],
        log["attempts"][0]["request"]["messages"][0]
    );
    let (preserved, _) = request["messages"][1]["content"]
        .as_str()
        .unwrap()
        .split_once(MARKER)
        .unwrap();
    assert_eq!(
        preserved, before,
        "All complete original source text stays byte-exact."
    );
    let mut restored = compact["selected_field"].clone();
    assert!(restored.get("current_value").is_none());
    assert!(restored.get("view").is_none());
    let full_path = restored["path"].as_str().unwrap();
    let relative = full_path.strip_prefix("/findings/0").unwrap();
    let selected = restored["finding"].pointer(relative).unwrap().clone();
    restored["current_value"] = selected;
    restored["view"] = CAPTION.into();
    let rows = restored["errors"].as_array_mut().unwrap();
    assert_eq!(rows.len(), field["errors"].as_array().unwrap().len());
    for (row, old) in rows.iter_mut().zip(field["errors"].as_array().unwrap()) {
        let old = old.as_str().unwrap();
        if let Some(fact) = old.strip_suffix(RETRY) {
            assert_eq!(row.as_str().unwrap(), fact);
            *row = format!("{}{RETRY}", row.as_str().unwrap()).into();
        } else {
            assert_eq!(row.as_str().unwrap(), old);
        }
    }
    assert_eq!(
        restored, *field,
        "No original finding, error fact or action may disappear or change."
    );
}
