# Fifth Qwen helper: typed-input evidence version

The fifth isolated helper passed the real qboot pipeline on the exact retained extraction checkpoint. It derives a bound evidence version from validated digest fields; **this does not claim full typed intake is shipped**. The accepted candidate is ready for independent parent inspection before integration. No live Rust/app source was edited and the stopped pilot remains untouched.

## Exact result

- Source: `/tmp/qboot-qwen-dev-20261106-evidence.8m4wsg1j/project/src/lib.rs` (36 lines including imports).
- Source-file SHA-256: `b70534396f2d7bd0fd3503efd93d1d160b33692d46ab697c6281709f5a25f1b9`.
- Extracted function SHA-256, signature through final newline: `7d2fad1f33fda4925f5189e0513e421c38c3a645d3bae8be3199b27024c717c9`.
- Brace-inclusive body SHA-256: `424a6c018e5250e1f3536bde63212884420ef14f7d7c299c128c509e0345ac18`.
- Read-only independent oracle SHA-256: `7578ac5d2da132796d0a21844da359bffda672fa826452b965229ccc6c94b408`; mode 0444 and unchanged after execution.
- Approved fixture task: `TASK-002`; plan `e7f642da13125bd007cbdcd9d4b51170b10bbd46dee10ba34d5fbbca82e09891`.
- Test run: `20261106130640-test-code-5efb`; code run: `20261106130818-implementation-3fde`.

The function calls existing frozen `valid_sha256` for all required/present optional digests, preserves the exact six-tuple/domain/order and JSON null, converts serialization failure to None, and calls existing `sha256_hex`. It has no I/O or side effects. Root integration may adapt imports while preserving its function body.

Actual stages were reviewed planning, inspected fixture-plan approval, independent Qwen test generation, executable failure of both tests against real stubs, blind contract review/freeze, implementation, compiler/all tests/strict Clippy, separate blind specification and edge review, and accepted publication. A reopened pinned Engine returned accepted=true/redFirst=true. A separate final offline CI passed four developer oracle tests and two generated tests plus strict Clippy. Maximum observed input was 5,435 tokens, below 6,000.

The developer oracle fixes independently computed Python SHA256/compact-JSON vectors for None and Some, checks changes to every field and optional presence/value, and rejects invalid lengths, case, Unicode, controls and whitespace in every parameter. None is valid; Some(empty) is invalid. Exact vector bytes/hashes are retained separately.

## Preserved failures and review limits

The first plan omitted the prototype semicolon. `sprint0::check`, its empty verify hook and blind completeness missed this. The blind review produced two unrelated findings that evidence checks dropped. Manual preview review rejected the plan before approval; a separately labelled rustc check confirmed invalid syntax. One normal parent-authorised regeneration corrected it without editing the preview, prompts or guards. IDs were not reused: the new plan allocated TASK-002. An old harness shortcut attempted TASK-001 and was safely refused before a model call; the actual task then ran through the same pinned binary's typed command interface.

Implementation attempt 1 passed functional tests but Clippy rejected a collapsible optional-digest if. Normal bounded repair passed. Final edge review completed in 3,927 of the unchanged 4,000 tokens and reported an excerpt-only concern assuming edition 2021. Evidence requirements dropped it; actual fixture/root edition 2024 and successful compiler/Clippy contradict its premise. This is recorded as a dropped finding, not an empty review. All ten real calls, ledgers, refusals and failures remain in the archive. There were no weakened guards, prompt overrides, fabricated records or acceptance overrides.

## Reproducibility and authority

New archive: `typed-evidence-version-20261106.tar.gz` (17,846,549 bytes), SHA-256:

`9946058ddcd9fd5f52d46b1a5d0bf04d12486d349834aa1c1cfb105353366904`

It preserves 100 verified evidence files and the exact original 672-source checkpoint archive, SHA-256 `42fbd29787b9f08e90e0350e6e620623b4eca3985e835bfe435b7d879d7a432f`. All 672 extracted source hashes were checked against the original manifest and checked unchanged after execution. No source/Cargo adaptations were made; only write bits were removed in the extracted tree. The pinned harness SHA-256 is `a6942176d949af9ed38298986ea7e690d046f78d4401cf51ca395424d6067eac`. Default prompt hashes, expanded requests, exact receipts, harness source/Cargo files and model discovery are included. Its private build cache and executable payload are excluded.

Before copying, outer manifest hashes, tar paths/types/exclusions, nested source hashes, oracle permissions and zero credential scan findings were verified. No credential values were printed; scanning is not proof of absence. No user configuration/environment or .git/.aws data is included. Unpack and run `verify_manifest.py`; the inner README gives fresh replay instructions. Earlier retained archives are unchanged.

Initial approved design states were **synthetic Codex testkit fixtures, not human approval or real design-review evidence**. The exact plan approval was a parent-authorised Codex development-orchestrator act. The retained base's CI evidence concerns that captured extraction checkpoint, not later live intake work. Model digest discovery is not a cryptographic binding to generation time. This tiny observational run is not a causal A/B proof or a general reliability benchmark.
