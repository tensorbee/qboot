# Subject-expectation comparison — focused verification

Implemented after verified checkpoint `353dcda`. Both genuine red-first tests
compiled and failed against the previous implementation. Exact admitted per-subject
classifications are now retained and compared with every mapped fixture role.
Trials stop on a missing rejection or incorrect attribution and keep actual raw
process results. The later satisfaction check repeats the same comparison.

All 14 guard proof/audit tests passed, including two correctly detected negatives
and the two new rejection cases. All eight protocol/registry tests and strict
all-target Clippy passed. Disabling only the per-subject comparison makes precisely
the two new oracles fail while the other 12 controls pass; exact original source
bytes were restored and all 14 tests passed again.

See progress.json and the immutable raw logs. test-draft.rs records the initial
prepared test; it is now integrated in the real suite. This is focused evidence,
not renewed full-CI/native qualification. `353dcda` remains the latest complete
checkpoint. Fixture roles still need independent semantic review and applicability;
no guard promotion, plan approval or feature execution authority is created.
