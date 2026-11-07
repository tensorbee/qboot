# Typed input primitives and Qwen feedback checkpoint

This is a verified backend checkpoint within the expanded, unfinished M11.
It adds question-premise/answer-class bindings, event-bound citation versions,
an information-only committed-input journal, bounded Rust task-prototype syntax
admission and pinned manifest declarations for code calls. It does not activate
typed intake or implement canonical answer projection, source packets, cited
knowledge proposals, wiki maintenance, intake UI or the smaller-task sprint flow.

Full `cargo xtask ci` passed in **407.1 s**: 321 core unit, 39 interview and 19
worker tests, the other Rust/integration/snapshot/schema/binding checks, 42 UI
unit tests and 212 browser/performance checks. Offline Linux passed all 321 core
unit tests, 14 code-loop and 7 plan tests, plus lint. All 322 copied Linux inputs
matched host hashes. The owned container had no attached network.

The native macOS app rebuilt in **2m36s** at **23.73 MiB**, then passed local
ad-hoc signing and strict/deep signature verification. The exact worker bytes
embedded in that signed executable ran the real PDF and DOCX fixtures. This is
not a GUI interaction or older-hardware acceptance claim. Native executable and
worker digests are recorded in `manifest.json` and the smoke report.

## Input integrity and recovery

The journal separates retained source captures from committed current inputs.
Retries return the first operation's result before checking the predecessor CAS;
corrections compare the previous input event, and duplicate request IDs cannot
change their payload. Reused raw receipts retain their first capture time while
each new committed event has its own citation version. The fifth independently
reviewed Qwen helper derives those versions and its function text remains unchanged.

Immutable events, checkpoint digests, exact capture-prefix checks and bounded
replay prevent orphan/tail adoption. Pending intents freeze before/after states
and authority. Recovery handles five crash boundaries without adopting foreign
state, repeating a model call or rebasing authority. Reads remain anchored to
the held project directory even if its original path is replaced. Admission
shares replay byte budgets, including repeated-receipt length validation.

No initialization marker or Engine command activates this journal yet. The tests
use an explicit fixture anchor. Clear/answer projection is subsequent work.

## Qwen lessons applied

The fifth real Qwen run is separately archived under
`../local-qwen-dogfood/typed-evidence-version-20261106.md`. The parent reviewed its
code, independent oracle, compiler/lint results and all findings before import-only
integration. Its development fixture approval was an orchestrator action, not a
human project approval; the original pilot remains stopped.

That run exposed a missing-semicolon task prototype and a reviewer assuming the
wrong Rust edition. Plan admission now checks the actual stub transform's bounded
syntax, and the task prompt explains declaration syntax and task splitting.
Independent parser review then found recursion paths missed by the first bound;
the retained child-process regression demonstrates the original stack failure.
Admission now conservatively counts raw punctuation and recursive keywords before
parsing, with positive and negative 2 MiB-stack subprocess cases.

Code author, test writer, repairer and reviewer calls receive bounded, hash-pinned
ancestor manifest declarations. Workspace inheritance and missing declarations
remain explicit; effective workspace/compiler configuration is not inferred.
Custom prompts cannot omit or truncate these required review inputs. The real
compiler-backed integration checks their presence and preserves test blindness.
Disabling the witness check made its negative regression fail, then was restored.
No controlled before/after Qwen reliability improvement is claimed.

## Retained failures and limits

`failures/` keeps runtime reds, mutation failures and the initial Linux timestamp
failure. The filesystem assigned one change time to immediate writes; the test
now establishes a confirmed clock tick on a separate same-filesystem probe before
its subject edit. Its assertions are unchanged. Metadata stamps alone cannot
distinguish every same-tick edit; native notifications invalidate independently,
and acceptance revalidates actual content versions. The exact earlier census
source and source hashes are retained beside the failure.

The intermediate CI log stopped at the stale extraction-payload check after this
test-source edit. The refreshed final payload/bindings and the complete 407.1 s
run supersede it. No failed check was overridden or test removed.

`sources.tar.gz` and `manifest.json` identify the exact final sources and evidence.
`capture.py` refuses to overwrite an existing checkpoint. Preserve this directory;
future changes require a separate checkpoint. Earlier binary/native proof under
`../binary-source-extraction/` remains historical and unchanged.
