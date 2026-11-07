# Question context and answer guards checkpoint

Expanded M11 remains unfinished. This checkpoint integrates the sixth real Qwen
helper into actual QuestionCard snapshots, prevents answer text from creating
framework markers, and improves bounded code-context assembly. Typed answer
submission/activation, generation-time row/block receipts, cited proposals/wiki,
skills/guard registries and the smaller-task sprint workflow remain subsequent work.

Full `cargo xtask ci` passed in **493.4 s**: 327 core unit, 41 interview and 19
worker tests, the other Rust/integration/snapshot/schema/binding checks, 42 UI
unit tests and 212 browser/performance checks. Offline Linux passed 327 core,
41 interview, 14 code-loop and 7 plan tests (**389** total), plus lint. All 323
copied inputs matched source hashes; the owned container had no attached network.

The native macOS app rebuilt in **3m02s** at **23.84 MiB**. It passed local ad-hoc
signing and strict/deep verification. The exact worker bytes embedded in that
signed executable ran real PDF and DOCX fixtures. This is not a GUI interaction,
older-hardware or complete M11 platform acceptance claim.

## Actual Qwen use and independent review

The sixth helper used the frozen 676-source checkpoint and normal Engine
planning, explicit fixture approval, blind test-contract review, actual compiled
red-first, freeze, implementation, compiler/tests/Clippy, blind specification/edge
review and fresh reopen. Nine real calls used at most 3022 measured input tokens.
All seven code-stage requests contained the correct manifest hash and edition.
Development fixture approvals are labelled Codex orchestrator actions, not human
approval. The original pilot remains stopped.

The parent independently inspected the accepted function, four independent
oracles, two generated tests, ledgers and failures before integration. A private
`use crate as qboot_core` alias preserves the entire accepted 25-line function
text unchanged. Copied oracle imports were adapted; all four pass. The helper is
used by the real snapshot path, with an executable red-to-green Engine regression.
Source, original run report and verified archive:
`../local-qwen-dogfood/question-context-row-20261106.md`. Parent review:
`../local-qwen-dogfood/question-context-parent-review-20261106.md`.

The snapshot fingerprint describes displayed semantics. It changes with defaults
and other bound meaning, while lifecycle bookkeeping leaves it stable. It grants
no canonical membership, approval or mutation authority. Future typed submission
must preserve the fingerprint seen when editing began and validate generation-time
row/block pairing. It must not substitute the latest value on arrival.

## Guards and prompt/context lessons

An answer could previously close its own marker block and manufacture a new valid
question. The retained runtime red demonstrates this. Validation now runs before
mutation and requires exactly one answer block. Parser and actual Engine checks
cover refusal, unchanged round/question/STATE bytes, missing-block insertion and
ordinary comments/code text. The parser sources are execution-policy inputs.

Two Qwen compiler failures were repaired normally: the test used the wrong crate
namespace, and implementation assumed fingerprint returned Result<(),...>.
The packet omitted the exact Result<String,...> declaration; future interface
packets must supply precise callee signatures without leaking implementation to
the test writer. Dynamic selective interface loading remains planned work.

New root defaults expose declared package/lib names and explain Rust integration
test namespaces. These newer changes are covered by parent checks, not a claimed
Qwen before/after experiment. No general reliability improvement is claimed.

Parent review also reproduced interpolation of literal mustache paths when facts
were appended to a task template. Facts now enter a mandatory literal slot through
the normal assembler. Tests check exact data, complete system/user cost, exact-fit
and one-token-over refusal, mandatory facts and optional-slot truncation. Independent
read-only review found no blocker. Manifest byte/executable-mode witnesses and
before-call freshness remain required.

## Reproduction and provenance

`sources.tar.gz` and `manifest.json` retain the exact final source and evidence
hashes. `qwen-integration.json` verifies the accepted function directly from the
immutable run archive. `failures/` preserves the new executable reds. Earlier
407.1 s typed-primitives and 399.0 s binary checkpoints are historical and unchanged.
The one-shot `capture.py` refuses to overwrite this checkpoint. Future work needs
a separate proof; no Git commit, merge, tag or push was performed.
