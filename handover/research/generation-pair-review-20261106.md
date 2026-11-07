# Generation-pair data-object review

Read-only audit, 2026-11-06. Files: knowledge/generation.rs, knowledge/generation/fragment.rs and knowledge/store/question_pairs.rs. No source edits, model calls or builds. The fragment implementation is parent-written after the seventh Qwen run stopped; copied oracle tests do not make it accepted Qwen code.

## One resource-accounting defect

load_question_pair calls objects.read(...)? before debiting the caller's remaining budget, for both metadata and block. A successful read is debited before hash/parse validation, which is correct. A read that consumes bytes and then returns an error bypasses the debit.

Concrete path: Dir::read opens an ordinary file, checks its size, then read_to_end may consume part of the admitted bytes and return EIO; alternatively, a concurrent file growth after fstat is consumed by the limit+1 probe and returns “stored object grew beyond its read budget.” The ? in load_question_pair returns immediately, leaving the same remaining amount available to the next call. Repeated failed reads therefore reuse an aggregate caller budget. Each individual read remains capped; this is an aggregate failed-read accounting gap, not a demonstrated integrity acceptance bypass.

Reserve/drain the relevant budget on failed reads as well, or introduce a charged read helper. A deterministic fault-injected partial-read/growth failure should assert budget consumption and that a repeated load cannot reuse it. Existing short-budget and repeated-success tests do not exercise this error path.

## Checks with no additional blocker found

- from_round validates the full same input, unique selected question, canonical answer-ref shape, exact scope/header match and the round number derived from the canonical filename. from_fragment checks one actual question segment, exact ID/category, NUL/size limits and byte-preserving Marked::write.
- The retained fragment keeps opening/body/closing bytes; CRLF and decorations are not rebuilt from semantic row text. The five copied oracle groups cover this behavior.
- IDs hash serialized PairBody metadata; decoding hashes and parses the same Vec, rejects noncanonical JSON/unknown fields, recomputes the semantic fingerprint, and hashes/parses the same block bytes. No reopen between hash and parse was found.
- Publication validates the opaque pair, rechecks the capture prefix, writes the content-addressed block before metadata, uses no-replace immutable publication, and verifies existing bytes on retry. A partial pair write may leave an unreferenced data object; it does not advance receipt history or question authority. No overwrite/promotion path was found.
- Read-only capture refuses before writes. Read-only loading uses verified bounded objects and only mutates the caller's budget.
- Pair shape/object identity deliberately does not prove framework generation. from_fragment remains constructible data; the absent publication registry/typed activation is not being presented as implemented. Future authority still depends on the separately planned producing-write evidence.

Parent's focused test/Clippy results were not rerun by this reviewer.

## Follow-up: charged-read fix reviewed

The parent fix now drains remaining on every failed lookup and refuses zero quota before any object I/O. Successful reads still debit their actual lengths and an exact-cost successful load remains allowed. Tests inject a real one-byte partial read in both metadata and block paths and verify that a retry at zero quota does not even consume the read fault hook. Read-only inspection found the aggregate failed-read issue resolved; this reviewer did not rerun builds/tests.
