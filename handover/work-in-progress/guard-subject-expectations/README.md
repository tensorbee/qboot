# Pending subject-expectation regression

Prepared while qualification-3 validates its frozen source population. No
production or integration-test file was changed, and this draft has not been
compiled or run.

`test-draft.rs` uses the existing guard integration suite's helpers. It proposes
two negative inputs in one complete production-shaped case: the synthetic checker
detects one and misses the other. Its overall result is Fail. The proposed oracle
requires the missing rejection to keep the fixture trial unsatisfied.

After the current qualification and checkpoint, integrate this test, retain its
actual red result, then implement exact subject-expectation comparison. Keep a
positive control in which every expected negative is detected, and a counterexample
in which the checker attributes the rejection to the wrong subject. Require the
actual classifications, not just counts. Keep expected roles out of checker input,
retain rejected raw results and leave semantic review/promotion authority separate.

This follow-up tightens finite fixture observations. It does not establish that a
fixture represents approved behaviour, replace independent review or supply an
approved feature plan. Current trial archives remain audit-only data.
