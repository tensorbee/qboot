# Eighth UTF-8 preview fixture: stopped, no accepted helper

The real Engine run stopped at the ordinary test-dispute audit with `needs_human` / `same_signature`. Auditor and one normal repair both omitted the mandatory ruling. No retry, cap increase, prompt/guard override or manual test edit followed. Fresh Engine acceptance is false. No implementation was published or integrated; project source remains the deliberately incorrect baseline.

The exact 680-source archive SHA256 is `58aaab733c9f57a6985ecff4da96d563ce24967c401f83de145451053cff408b`; all hashes remained unchanged. Full CI was in progress at fixture start, so this experiment makes no completed-CI claim. Pinned harness SHA256: `b64c481f178d00e35f7d865f733951e7fc9c772268e498f06908dd0f852704cd`. Four independent read-only oracle groups remain unchanged (mode `0444`), SHA256 `9d9f5111f85ab3bd9c6d6ade3b2a1f66222bdf3525a610a8b898d40b783c2200`.

The contract returns the longest exact borrowed UTF-8 prefix within an inclusive byte limit, plus a flag iff a suffix was omitted. Independent tests cover empty/zero/exact/usizeMAX, all scalar widths, original borrowing, CRLF/NUL/BOM, combining/ZWJ and a separate boundary oracle. The incorrect baseline compiles and fails all four groups. Actual generated tests separately compiled and failed against real stubs before blind review and freeze.

Planning initially produced good prose with wrong scope: extra Cargo/check-script writes and tests asserting the stub. Normal review/repair corrected the exact two-path allowlist and real behavior; the exact repaired plan was approved as a Codex development fixture, never human project approval. Initial design approvals are synthetic testkit seeding. Raw prose lengths were first title 25, behavior 102/100/158/101, edge 71; repaired title 25, behavior 148/230, edges 48/50/96/58. Strings were complete and below hard maxima; 230 exceeds the 220 soft target. The actual request's Sprint 0/no-business-logic instruction is retained as a scope/harness lesson.

The main failure chain is preserved:

1. Generated test wrongly expected `utf8_prefix("héllo",5)` to return the whole string/false, although the input has six bytes.
2. Review correctly found that contradiction, but suggested `("hell",true)`, incorrectly dropping the accent. Repair copied it.
3. Second blind test review returned empty findings and froze the bad assertion. Correct result is `("héll",true)`.
4. A correct 14-line min/boundary/slice implementation compiled and passed four independent oracles, but failed the bad frozen generated test. No implementation blind acceptance or Clippy success is claimed.
5. Normal repair correctly disputed it. Auditor and repair both omitted `ruling`; deterministic validation refused them and stopped on the repeated failure signature. No dispute was upheld or frozen test rewritten.

The unaccepted Qwen candidate remains `/tmp/qboot-qwen-dev-20261106-utf8-preview.c9hn9cdk/first-implementation-unaccepted.rs`, SHA256 `a7e261deabcf11a2426a8576e94d71ea1cdbd35f88825ffc0b065f0775b929d9`. It is not accepted pipeline output. A verified finding does not make its suggested fix correct.

Twelve real calls used maximum measured input 3406 tokens. All six ordinary code requests contained correct manifest/package/lib/edition facts, and generated integration tests imported explicit library `utf8_preview_fixture`, distinct from package `utf8-preview-package`. Two separate audit calls had no Rust-config packet; that coverage gap is explicit. Audit run: `20261106171035-test-audit-5258`; plan: `20261106165405-task_cards-992f`; tests: `20261106170213-test-code-c337`; implementation: `20261106170717-implementation-ace4`.

[Verified archive](utf8-preview-stopped-20261106.tar.gz): 17,769,767 bytes, SHA256 `95f11ad764da63f8848e9b6408dd5b227eb1256d0149bb0c3f700dfe43aa92c0`. It contains 120 evidence files plus the exact source archive, all raw calls/receipts/verdicts, frozen-test miss, dispute/audit stop, source/oracle/policy hashes, harness source/Cargo files and binary fingerprint. Paths/types and manifest hashes were verified; credential-key/token-pattern scan found zero values without printing them. Build/work/target trees, binaries, .git/.aws and user config were excluded. Host CI/Docker/native work and simpler task scope rule out causal A/B or latency conclusions. Earlier archives, stopped seventh run and original pilot were untouched; no further model fixture is started.
