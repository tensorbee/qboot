#![allow(clippy::unwrap_used)]
#[path = "../src/code_loop/exact/reconstruct.rs"]
mod implementation;
use implementation::reconstruct;

#[test]
fn exact_change_preserves_unrelated_bytes() {
    assert_eq!(
        reconstruct("alpha\r\nbeta\r\n", &[("beta", "BETA")], 100).unwrap(),
        "alpha\r\nBETA\r\n"
    );
}

#[test]
fn edits_use_original_coordinates_and_ignore_request_order() {
    assert_eq!(
        reconstruct("one two three", &[("three", "3"), ("one", "1")], 100).unwrap(),
        "1 two 3"
    );
    assert_eq!(
        reconstruct("ab", &[("a", "A"), ("b", "B")], 100).unwrap(),
        "AB"
    );
    assert!(reconstruct("one", &[("one", "two"), ("two", "three")], 100).is_err());
}

#[test]
fn empty_missing_unchanged_and_duplicate_edits_refuse() {
    assert!(reconstruct("abc", &[], 100).is_err());
    assert!(reconstruct("abc", &[("", "x")], 100).is_err());
    assert!(reconstruct("abc", &[("missing", "x")], 100).is_err());
    assert!(reconstruct("abc", &[("a", "a")], 100).is_err());
    assert!(reconstruct("abc", &[("a", "x"), ("a", "y")], 100).is_err());
}

#[test]
fn ambiguous_matches_include_overlapping_occurrences() {
    for (text, old) in [("abc abc", "abc"), ("aaa", "aa"), ("ééé", "éé")] {
        assert!(
            reconstruct(text, &[(old, "x")], 100).is_err(),
            "{text:?} {old:?}"
        );
    }
}

#[test]
fn intersecting_source_ranges_refuse() {
    assert!(reconstruct("abcd", &[("abc", "x"), ("bc", "y")], 100).is_err());
    assert!(reconstruct("abcd", &[("ab", "x"), ("bc", "y")], 100).is_err());
}

#[test]
fn unicode_is_exact_and_never_normalized() {
    assert_eq!(
        reconstruct("α café ω", &[("café", "茶")], 100).unwrap(),
        "α 茶 ω"
    );
    assert!(reconstruct("café", &[("cafe\u{301}", "x")], 100).is_err());
    assert_eq!(reconstruct("αβγ", &[("β", "")], 100).unwrap(), "αγ");
}

#[test]
fn size_limits_count_utf8_bytes_for_source_and_result() {
    assert!(reconstruct("é", &[("é", "a")], 1).is_err());
    assert!(reconstruct("a", &[("a", "é")], 1).is_err());
    assert_eq!(reconstruct("a", &[("a", "é")], 2).unwrap(), "é");
    assert!(reconstruct("abc", &[("a", "0123456789")], 8).is_err());
}

#[test]
fn edit_population_is_bounded() {
    let olds: Vec<_> = (0..33).map(|n| format!("<{n}>")).collect();
    let source = olds.join(" ");
    let edits: Vec<_> = olds.iter().map(|old| (old.as_str(), "x")).collect();
    assert!(reconstruct(&source, &edits, 1000).is_err());
    assert!(reconstruct(&source, &edits[..32], 1000).is_ok());
}

#[test]
fn a_small_change_can_reconstruct_a_large_file() {
    let prefix = "unchanged context\r\n".repeat(5000);
    let source = format!("{prefix}UNIQUE_TARGET\r\n{prefix}");
    assert!(source.len() > 60000);
    let result = reconstruct(
        &source,
        &[("UNIQUE_TARGET", "reviewed replacement")],
        source.len() + 100,
    )
    .unwrap();
    assert_eq!(result, format!("{prefix}reviewed replacement\r\n{prefix}"));
}

#[test]
fn identical_replacements_keep_their_own_removed_lengths() {
    assert_eq!(
        reconstruct("a bc", &[("a", "X"), ("bc", "X")], 4).unwrap(),
        "X X"
    );
    assert!(
        reconstruct("a bc", &[("a", "X"), ("bc", "X")], 3).is_err(),
        "the source itself exceeds the byte bound"
    );
    assert!(reconstruct("a bc", &[("a", "XX"), ("bc", "XX")], 4).is_err());
}
