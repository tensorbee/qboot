#[path="primitive-candidate-2.rs"]
mod implementation;

#[test]
fn repeated_replacements_use_each_matched_length() {
    assert_eq!(implementation::reconstruct("a bcdef", &[("a", "XX"), ("bcdef", "XX")], 7).unwrap(), "XX XX");
}
