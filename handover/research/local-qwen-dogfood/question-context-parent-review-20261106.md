# Parent review and integration of the sixth helper

The parent independently inspected the accepted 25-line function, all four
read-only oracle tests, the two generated tests, accepted test/implementation
ledgers, both original compiler failures and the repaired results. The function
checks the exact existing scope predicate, copies every specified semantic field
without normalization, and delegates validity to QuestionContext::fingerprint.
It reads no administrative metadata and performs no I/O. Implementation and
generated tests contain 68 lines; the card estimated 55 within its configured
100-line estimate cap. The implementation fits its separate 40-line bound.

Accepted source SHA256:
`53e72ae34d4e136353d82544f8b4077b9da09dafd3d5ede295fc87f99ec56f86`.
Oracle SHA256:
`003dfcb2f1281719af53ee21e437550f864b1d2bc9f06d72b11c413736902b47`.
The unchanged report/archive are `question-context-row-20261106.md` and
`question-context-row-20261106.tar.gz`; the parent independently verified archive
SHA256 `3288e6ab324733d314e0e7617c6090c18ba7110a6f76e335e8275666c1f4c6e7`.

The function is integrated in `knowledge/input/row.rs` using a module-local
`use crate as qboot_core` alias. The complete accepted function text remains
byte-identical after formatting; only the surrounding alias and oracle imports
were adapted. All four copied oracle tests pass in the parent.

Actual QuestionCard snapshots now use the helper to supply an optional semantic
fingerprint. An Engine-backed regression failed before integration and passes
after it: a changed default changes the fingerprint, lifecycle bookkeeping does
not, and an invalid row/scope produces no fingerprint. This field grants no
canonical membership, write authority or approval. Typed submission, retained
user-seen client binding and generation-time row/block receipts remain subsequent
work. The original pilot remains stopped.

The run exercised unchanged defaults from the exact 676-source checkpoint. Its
nine calls and two normal compiler repairs are retained. All code-stage calls
contained the correct manifest hash/edition; all four blind review calls returned
genuinely empty findings, with none dropped. No cap/guard override or manual code
repair was used. Development fixture approval was an explicitly labelled Codex
orchestrator action, not human approval.

Two input lessons remain distinct. Rust integration tests need the library's
namespace; future root defaults now expose declared package/lib names and explain
that namespace. The packet also omitted fingerprint's exact Result<String,...>
signature, so the implementation guessed Result<(),...>. Future interface packets
need precise callee types, not a long dependency implementation dump. Current
context_files are witnessed/listed but not dynamically loaded by task:files;
stage-appropriate interface loading remains planned work. The sixth run does not
measure the newer root namespace/name guidance or establish an A/B reliability gain.

The parent additionally found that configuration data appended to a task template
could interpolate literal mustache paths. A retained executable red reproduced
this. The fixed author assembler uses a mandatory literal data slot, preserving
the normal complete-message budget and optional-slot truncation. Exact-fit,
one-token-over and data-preservation checks pass; an independent read-only review
found no blocker. This fix is separately validated parent code, not Qwen output.
