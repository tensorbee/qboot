<!-- qboot:doc layer=contracts form=module version=1 -->
# Exact edit reconstruction contract

## Types
Strings contain UTF-8. An edit is (old text, replacement text). [R-CON-001]

## Interfaces
```rust
pub fn reconstruct(source: &str, edits: &[(&str, &str)], max_bytes: usize) -> Result<String, String>;
```
The result reconstructs a source string without file or tool operations. [R-CON-001]

## Invariants
- Use between one and 32 edits. Reject an empty list or more than 32. [R-CON-001]
- Each old text is nonempty, occurs exactly once in the ORIGINAL source, and differs from its replacement. Count overlapping occurrences too: old "aa" in "aaa" is ambiguous, as is old "éé" in "ééé". [R-CON-001]
- Every edit is matched against the original string, never against intermediate results. Request order cannot change the result. Reject intersecting source byte ranges; adjacent ranges are allowed. [R-CON-001]
- Preserve every byte outside the edit ranges, including CRLF, whitespace and Unicode. Never normalize, trim, approximate a match or split UTF-8. A replacement may be empty (deletion). An insertion is represented by replacing a nonempty exact anchor while retaining that anchor in the replacement. [R-CON-001]
- Both the original and reconstructed string must fit max_bytes counted as UTF-8 bytes. Reject a bound violation or arithmetic overflow before allocating an oversized result. [R-CON-001]
- The implementation is at most 150 lines. No dependencies or extra exported functions. Filesystem paths, whole-file hashes, source versions, approvals, frozen-test ownership and publication are separate caller guards; this pure primitive grants none of those authorities. [R-CON-001]

## Error behaviour
Return Err with a descriptive string for any violated rule. Do not panic or return a partial result. [R-CON-001]

## Required generated tests
Use exactly two generated tests named generated_reconstructs_exact_edits and generated_rejects_invalid_edits. They must cover valid reconstruction and the declared refusals without editing the independent acceptance tests. [R-CON-001]
