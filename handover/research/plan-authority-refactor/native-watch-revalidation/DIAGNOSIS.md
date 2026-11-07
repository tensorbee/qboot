# Native watch / worker extraction diagnostic

Diagnostic only, 2026-11-06. Root source, root target, shared capability development and original pilot were untouched. No model calls. The isolated source came from `/tmp/qboot-m11-plan-authority-sources.tar.gz`, SHA256 `2fee73b708598ed7a9fd37c9e500050cd0c606117eb8f8ca7e62983989fe66aa` (718-source parent checkpoint).

## Actual baseline failure

Scratch instrumentation logs native Event kind/path, epoch bump caller, metadata census differences and epoch-refusal callsite. It does not change source acceptance, generation policy or extraction behavior. An initial sandbox run could not start FSEvents; the same owned native executable was then run outside the sandbox. `run-1.log` retains that environmental failure separately.

Native trials 1–4 passed all three original tests; trial 5 reproduced the first-success failure and the bounded diagnostic stopped. See `run-native-5.log`:

- Lines 3–4 identify failed project `.tmpGZpyGB` and epoch session ending `T9TVBTV445TJY7WH`.
- Initial census/reconciliation establishes an inventory before extraction. Line 15 starts the successful-case extraction.
- FSEvents subsequently delivers initialization-era events, including `.gitignore`, private init temporaries, `docs/intake.md` and the source upload. Lines 541–550 include `docs/uploads` Create/metadata and `docs/uploads/source.pdf` Create/metadata/content events. These files existed before `Engine::open`/`watch`.
- The result's observed epoch is 6, then late relevant raw events move it to 18. Line 955 shows the publication guard refusing at `engine/documents.rs:207`; lines 957–960 retain the resulting first-success assertion failure. No production document edit or extractor write into docs caused it.

A second race is visible independently in passing trial 2: changed-source direct `on_changes` bumps epoch 3→4; the later complete census observes source.pdf changing 34,397→26,453 bytes and bumps 4→5. The final positive extraction starts before that census in the log, though its admission happens late enough to pass in that run. Therefore explicit `refresh_document_inventory()` alone is not an acknowledgement that the watcher's census/native queue has caught up.

The store/epoch guards correctly refuse both races. A stable inventory proves the observed generation at that instant, not that native callbacks cannot arrive later. No finite quiet sleep or N identical polls can prove the native event stream has drained. notify 8.2.1's current FSEvents implementation exposes no application flush barrier and deliberately discards HISTORY_DONE.

## Proposed isolated test-only change

`engine-helper.diff` compares the original frozen test file (`engine-original.rs`) to `crates/qboot-extract-worker/tests/engine.rs`. Parent review is required before root integration. Core instrumentation in this scratch workspace is diagnostic only and must not be copied.

- One overall ten-second deadline covers readiness and all successful-case extraction attempts. Timeout drops the owned extraction future; worker ownership/cancellation remains the existing implementation.
- Readiness subscribes before observing and awaits Engine events through `timeout_at`; there is no quiet sleep or reset deadline.
- Each valid observation and returned result checks both the actual raw bytes' SHA256 and the inventory raw SHA against the exact expected PDF fixture.
- Each attempt submits the exact fresh displayed receipt and inventory head through `extract_selected_document`.
- A new attempt is permitted only after the exact typed `knowledge.store.integrity`, `.qboot/knowledge`, line 1, watch-observation-changed error, or either exact observation/selection admission refusal. It awaits a fresh reconciliation and selects again; it never attaches the failed attempt's result.
- All other extraction errors fail immediately. A dedicated classifier test rejects wrong code/path, untyped same-message text, busy/cancellation and worker-integrity faults.
- Stale selection/head/receipt, busy, and the edited-document first-job assertions remain direct, with no success helper. The original five-second marker bound is preserved within the shared ten-second deadline.
- The first successful publication and final post-edit successful extraction use the helper. The changed-document test waits for the watcher to publish the new exact raw SHA instead of treating a manual refresh as a queue acknowledgement.

`helper-compile.log` retains an initial test-helper compile error (temporary Policy borrow); `helper-compile-fixed.log`/`helper-compile-final.log` retain its ordinary correction. Native helper trials 1–3 then passed four tests each (the original three plus the strict classifier), in 3.54s, 5.20s and 4.76s. No retry branch happened in those three observations; these passes alone do not prove that every native scheduling arrangement is repaired. The original late-event failure remains retained.

An alternative would be a test-controlled observation driver sharing the real census/epoch/store path, with native invalidation tested separately. Parent explicitly chose to preserve native coverage and exercise the public refresh/select/extract protocol, so that alternative is not implemented.

## Deterministic guarded-refusal branch proof

Added `an_unchanged_source_requires_a_fresh_selection_after_a_guarded_worker_refusal` in the same scratch test file. A pinned external wrapper appends each real invocation, signals a concrete first-child marker and blocks only that first invocation on an explicit release marker. The test waits for the marker, asserts unchanged raw bytes, sends `engine.on_changes` for the SAME source path, explicitly refreshes/validates its inventory and original receipt, then releases the old child. The helper shares the original ten-second deadline and can finish only after a new selection and another real invocation. This is condition-based marker synchronization, not a guessed quiet interval.

The focused native run passed in 1.65 seconds. `handshake-native.log` line 6 records first-job epoch 3→4 refusing at `engine/documents.rs:207`; line 7 records the helper's explicit revalidation branch. Assertions require at least two actual wrapper invocations, original bytes/hash unchanged, Ready status, a new final extraction receipt, exact durable inventory and original binary retention. Busy/cancel/extraction/raw-mismatch errors remain ineligible, and the pre-existing direct first-attempt negative tests are unchanged.

Updated review artifacts: `engine-helper.diff` SHA256 `02c329523c11952a6a331b834b3acc6d139054ffaa59636e4612124d97473aef`; test file SHA256 `a958c3dd6377ae6e9fe56ca6613c40abb34a51c405c8449a6fda646114e68080`. Only this test file is proposed for integration. Core scratch instrumentation remains excluded.

The final whole-file native run also passed all five tests in 5.56 seconds, including the deterministic revalidation branch and all direct negative cases. See `helper-all-five-native.log` (branch line 15, result line 30).

## Exact negative guard and independent mutation proof (final revision)

The stale-head/receipt negative now requires the exact `CoreError::Refused("selected document version changed; refresh before extracting")`. Before that intended admission guard, ONLY the exact typed watch-observation-changed error may cause fresh observation and deliberate reapplication of the invalid head/receipt within the same ten-second deadline. Every attempt checks the worker marker before examining its error: actual launch or unexpected success fails immediately, including when a later guard would also refuse. Other errors cannot satisfy this negative. Stable document/managed/ownership/capture-head equality is retained; Store.head plus current-source count and actual raw SHA ensure no extraction capture was appended.

Correct tightened focused baseline passed in 1.22 seconds. Each production predicate was then removed separately in the isolated copy, compiled successfully, and tested:

- Head predicate removed, receipt predicate intact: runtime exit 101, `head-mutation-native.log` lines 7–8, "stale selection launched the child worker", 1.45 seconds.
- Receipt predicate removed, head predicate intact: runtime exit 101, `receipt-mutation-native.log` lines 10–11, the same actual-launch assertion, 3.97 seconds. The first head-invalid case still had to reach its intended rejection before the receipt-invalid case exposed the mutation.

Restored documents.rs, watch.rs and presence.rs byte-for-byte from the frozen archive. Compared all 718 archived files: the only differing frozen file is the intended worker test. Rebuilt against clean core sources; final native file passed all five tests in 5.72 seconds, including actual explicit revalidation. See `final-clean-five-native.log` and machine-readable `selection-mutations.json`.

Final reviewable test SHA256: `9bc2ac955f3fb2b7f33a3c11308e0eead4821dc9785036d1ab06b661fe51b89b`.
Final `engine-helper.diff` SHA256: `bf5dd91589e02d7537c1a4ffc83d5e58bac5be5694fdd760a964fccde4496060`.
These supersede the earlier intermediate helper hashes above. Root/shared files, root target and original pilot remain untouched. No model calls.
