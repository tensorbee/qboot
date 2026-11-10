# Validation wrapper filename correction

The running initial checkpoint wrapper inherited an incorrect expected generated filename `app/src/ipc/types.gen.ts`. The actual Rust exporter writes `app/src/ipc/bindings.gen.ts` (xtask/src/ci.rs and crates/qboot-app/src/ipc.rs). The initial run remains untouched. If it finishes binding generation/audit and refuses that expected file delta, preserve its exact failure/source verification, independently verify that only bindings.gen.ts and fixtures.gen.ts changed, review both outputs, then run the prepared continuation from fresh fixture audit onward. Do not regenerate accepted outputs unnecessarily or weaken the source check. If any other path changes, investigate before continuing.

The continuation corrects that one path and uses a separate audit receipt. It has not run. Extractor preparation/generation results are reused only if they actually completed successfully and their bytes/source inputs still match.
