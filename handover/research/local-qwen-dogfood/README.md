# Local Qwen dogfood report — 6 November 2026

Two small Rust guards were generated and accepted through qboot's real Engine pipeline, independently inspected by the parent agent, and integrated into the catalogue. The path guard is 35 lines; the SHA-256 representation guard is three lines before Rust formatting. This exercise used isolated development fixtures, not the paused M11 pilot.

## Retained evidence

`qboot-qwen-repro-20261106.tar.gz` is 957,356 bytes. SHA-256:

`1b06d63ae6d9467be865c391fc2a21a9ef42eca1580031b4c3d9d414bc07ca87`

The adjacent `.sha256` file pins the archive. Before copying, all 278 manifest-listed files were checked against their bytes/hashes, tar members were checked for safe relative paths and regular-file/directory types, and the recorded credential scan was checked: zero findings, no credential values printed. The archive includes a separately verified 311-file source snapshot, exact policies, harness source/Cargo files, executable fingerprints, test/approval receipts, all 29 real call records, and successful and failed outcomes. Target/work/build trees, executable payloads, secrets/user configuration, .git and .aws are excluded. A pattern scan is not proof of absence.

Unpack into a disposable directory and run its `verify_manifest.py`. The inner README describes independent offline checks and a fresh real-model replay. Original pinned executables and scratch projects remain in /tmp; the archive records their paths and hashes. The baseline binary's original dependency tree was not separately frozen, so exact baseline replay requires that retained binary. The SHA harness has a read-only dependency source snapshot for a fresh build.

## Exact source and oracle hashes

Function hashes include the signature through the closing brace plus one final newline. Body hashes include the outer braces and exclude that final newline.

| Helper | Original accepted function SHA-256 | Original brace-inclusive body SHA-256 | Integrated extracted function SHA-256 |
| --- | --- | --- | --- |
| Path | `0a2220bd6802f0ff6b542db11f40df7ba562791f98e755fedbd5836c00598cf0` | `d2b7ffb76c2e273e9e8a8251498b2565381e13710135150830863037ebc49c02` | `0a2220bd6802f0ff6b542db11f40df7ba562791f98e755fedbd5836c00598cf0` |
| SHA-256 | `c0ed3c4b0cf8e41396c76cf6bd094ef3264354206be249d808ea81dcf6bbc355` | `0a0cb31f83a9a6d713f9483d255bcbcafa934e9d1aabc72d36c545ce70e1c0b4` | `0afdda845bd6870ce226993347603ebb4b4048801c920d2a7cadbfb0655c876e` |

The path function is byte-identical in `crates/qboot-core/src/knowledge/catalogue/paths.rs`. The SHA function in `crates/qboot-core/src/knowledge/catalogue/hashes.rs` has only Rust formatting changes; its implementation tokens are unchanged. Its integrated brace-inclusive body hash is `bae0882b75af4bdd215fda7fbb442dd31e1c44613fbbe7795ba5df5bae412f18`. Both comparisons were independently checked while preparing this report.

Developer-written independent oracle files, kept outside task write allowlists and verified unchanged:

- Path `tests/acceptance.rs`: `f7d771adab2ea19291b1731ebd62f5931e12373994530e6bfd402b6841112369`.
- SHA `tests/acceptance.rs`: `48707b2ee4fcab9fbc3b89f57e3e8e466963284000687f027818a446d702faf2`.

The parent adapted these tests to their integrated module imports. Original oracle bytes remain in the archive.

## Actual workflow and results

For each helper: real Qwen task cards → deterministic checks and blind completeness review → delegated fixture-plan approval → real Qwen test writer → each generated test fails against a real qboot stub → blind test-to-contract review → frozen tests → real implementation → compiler/tests/strict Clippy → separate blind spec-conformance and edge-case reviews → accepted publication. A fresh open with the pinned Engine confirmed acceptance. Final independent `scripts/ci.sh` runs passed three developer oracle tests and two Qwen tests per helper, plus strict Clippy.

- Path test run: `20261106082054-test-code-8a61`; implementation: `20261106082234-implementation-049c`. One guarded implementation retry; maximum observed input 4,653 tokens.
- SHA test run: `20261106083302-test-code-9a83`; implementation: `20261106083409-implementation-70e9`. First implementation attempt accepted; maximum observed input 2,586 tokens.

The parent independently inspected both accepted helpers before copying; this report independently checked the retained archive and integrated source. The parent reported focused integration tests passing. No fake model response, reviewer ledger or acceptance override was injected.

## Failures and prompt learning

The original path run remained unaccepted: its edge reviewer twice exhausted the unchanged 4,000-token allowance without emitting JSON. A separate attempted variant setup was aborted after prompt installation failed and an accidentally launched baseline call was stopped; it is retained as aborted, not successful. The successful path variant first hit schema correction and then the frozen-test-write guard; one ordinary retry omitted the frozen test file. A baseline candidate needed a Clippy range-style repair. Planner guards also rejected duplicate test assignments/no-op filler cards and normal bounded repair removed them.

The parent-reviewed reviewer addition asks for one contract-bound pass, exact predicates, a new concrete counterexample before reopening a resolved case, every evidenced finding, and prompt schema-valid empty findings when none survives. All lenses/evidence requirements and the 4,000-token cap remain. SHA omits only the path-specific Unicode-format example. Exact texts and hashes are archived. This is development prompt policy, not human project approval.

Next prompt refinements supported by the observed failures: explicitly omit frozen files from implementation output; state that one task is valid and padding is forbidden; keep citations in structured trace fields so rendering does not double them. The archive retains failures rather than hiding them.

## Approval and comparison limits

Initial approved design records were **synthetic Codex development fixtures created with qboot-testkit, not human approval or model design-review evidence**. Sprint plan approvals were by the parent-authorised Codex development orchestrator, not the human user. Real Qwen reviewed generated tasks/tests/code through the normal gates. The paused pilot was not executed or changed.

The model tag was `qwen3.8:27b`, reasoning_effort low. Read-only post-run discovery reported API version `0.40.13` and model digest `aaee06c39dcf2437cde036998d960e1fc1494b8191be7cc9657d01e509097813` (qwen35 family, 27.3B, Q4_K_M, llamacpp runner). Call logs record the tag, not a cryptographic digest at call time.

The successful path edge review used 2,333 completion tokens/71.134s; SHA used 1,660/56.579s. The two baseline failures used 4,000 tokens each. Different stochastic plans, candidates, caches and scheduling mean this is observational evidence, **not an A/B causal proof or a general reliability benchmark**. Tiny lexical helpers do not establish performance on larger application work.
