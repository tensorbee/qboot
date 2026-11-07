# Information-ID guard: current-default Qwen run

A fresh isolated fixture accepted `valid_information_id` through the current qboot pipeline and current default prompts, with no prompt override. All seven real Qwen calls passed on their first attempt; there were no schema retries, repairs or escalations. The stopped pilot and earlier experiments were not rerun or changed. This candidate was submitted for independent parent review before any production integration.

The nine-line function accepts exactly 1..=128 UTF-8 bytes containing ASCII letters/digits, hyphen or underscore. Manual inspection confirms equivalence to the existing `InputOrigin::Information` predicate and no trimming, normalisation, I/O or dependency changes.

- Accepted source: `/tmp/qboot-qwen-dev-20261106-info.bcxcgyzr/project/src/lib.rs`.
- Function/file SHA-256: `10e3986affc85c044754afa7fa711b8791107c80e4055c681e51b9f313fa2300`.
- Brace-inclusive body SHA-256: `03afc8be275cee34c305df609466b6f41b43a43a868966ecef4dfbf6ebcf6651`.
- Independent oracle SHA-256: `3cf65405eda0168f5b19da45644cf850f4c1a829d11f4adeb5b36d17128f0146`; mode 0444 before planning and unchanged after all calls/checks.
- Test run: `20261106093730-test-code-4083`; implementation run: `20261106093854-implementation-a9ce`.
- Exact Codex-fixture-approved plan: `8196240bbca15f4e893e30837baf8e7082e0275fc4f194427a8c39b8477d18c4`.

Actual stages: Qwen plan → deterministic/blind completeness review → delegated fixture-plan approval → Qwen tests → both tests fail against the real qboot stub → blind contract review/freeze → Qwen implementation → compiler/tests/strict Clippy → separate blind spec and edge reviews → accepted publication. A reopened pinned Engine independently returned accepted=true. A separate final offline `scripts/ci.sh` passed four developer oracle tests, two Qwen tests and strict Clippy. The oracle exhausts all 128 ASCII bytes and tests length boundaries, Unicode, embedded/trailing whitespace and path-like IDs. Maximum observed prompt input was 1,757 tokens; the edge reviewer completed 920 tokens in 39.051 seconds under the unchanged 4,000-token cap.

## Reproducibility

The NEW `information-id-20261106-current-defaults.tar.gz` archive is 773,867 bytes; SHA-256:

`d3e5df7a5a89a1b9e3e7c24deca30cd4cfc8633b0754c4c38f7facb67ae76a18`

It retains 79 manifest-listed evidence files, all seven real calls, exact receipts, harness source/Cargo files, model discovery, oracle/source hashes and a 315-file read-only dependency snapshot. Before/copy/after source inventories matched; aggregate inventory SHA-256 is `a6f8290d967292031a97ee76d45630de1906860a736a7725702424165252d936`. The only snapshot adaptation restricts Cargo workspace members. The pinned executable SHA-256 is `dc69a551a68d2729aee7dcbbb16fc58d686265748f005041a37dc208f94024e1`; its payload remains local and is excluded for compactness.

Current unchanged default prompt SHA-256 values:

- Reviewer: `592357b6bb848d26c656ab7fed2b4b4c438eeab7b4e375bed5a1c6cf9aaeb528`.
- Implementer: `a908d5cb52532fc4a05a7ae250a413e89c90526dac98e7b595ba93748f6ed778`.
- Task-carder: `36a6d5d944e1d8f77abb234511ac323518a73c65edd60e446f8b9baf82ed50d6`.

All 79 packaged files and 315 nested source files were verified; tar paths/types and mode 0444 oracle were checked before copying. Credential metadata/pattern inspection recorded zero findings without printing values. No target/work/build trees, user configuration/environment, .git or .aws are included. The adjacent checksum pins the archive; unpacked `verify_manifest.py` checks its contents. Detailed fresh-replay instructions and limitations are inside. Original local artifacts remain intact, and the earlier retained archive is unchanged.

Initial approved design records were **synthetic Codex testkit fixture setup, not human approval or model design-review evidence**. Plan approval was a parent-authorised Codex development-orchestrator act. Generated plan/test/code acceptance used real Qwen calls and normal gates; no fake records or acceptance overrides were injected.

Model tag: qwen3.8:27b, reasoning_effort low. During-run discovery reported API version 0.40.13 and digest `aaee06c39dcf2437cde036998d960e1fc1494b8191be7cc9657d01e509097813`; this is not a cryptographic binding to call time. This single tiny task is observational evidence, not an A/B causal proof, general reliability benchmark or evidence for larger application work.
