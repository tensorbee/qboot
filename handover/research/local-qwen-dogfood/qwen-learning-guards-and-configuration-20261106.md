# Applying the fifth Qwen run's findings

The fifth helper ran through qboot's actual planning, test-first, freeze,
implementation, compiler, lint and blind-review path. Its original report and
archive remain unchanged: `typed-evidence-version-20261106.md` and the adjacent
archive. The development orchestrator approved that fixture plan; this was not
a human project approval. The stopped original pilot remains untouched.

The parent reviewed and integrated the accepted evidence-version helper with
import-only adaptation. Its function text was compared after formatting, and its
four independent oracle tests now run in the parent alongside binding/journal
tests. It is used for committed information-event citation versions. This does
not complete typed intake or expose it in the UI.

## Planning lesson

A generated Rust prototype omitted its terminating semicolon. A blind reviewer
missed the syntax problem; the development orchestrator rejected the plan before
approval. The normal regenerated proposal was used, with a fresh task ID. qboot
now validates Rust code-task contracts through the same declaration transform
used for execution stubs before plan approval. The prompt also states the
semicolon rule and asks for task splitting when complexity exceeds admission.
Canonical contract-document D6 behavior remains warning-only.

Independent review then found that delimiter depth and a selected operator count
did not sufficiently bound the syntax parser. A real subprocess regression
reproduced stack exhaustion from assignment chains. Additional bounded probes
identified nested references, function-pointer/generic types and numeric field
chains. Admission now conservatively counts raw punctuation, including literals
and comments, before parsing; recursive control/type keywords share the same
small budget. Tests run both accepted bounded examples and refused larger forms
on an explicit 2 MiB stack in a timeout-bounded subprocess. An abort fails the
regression without killing the whole suite. This is a conservative small-task
syntax bound, not a claim that arbitrary Rust parsing is isolated in production.

## Review-context lesson

The final edge reviewer assumed edition 2021. The actual frozen manifests declare
2024 and the compiler/linter passed. The finding lacked executable evidence and
was dropped under the existing evidence rules. It remains recorded as a finding;
the run is not described as having an empty edge review.

Code author, test writer, repairer and blind reviewer calls now receive selected
manifest declarations with exact paths and source hashes. Explicit workspace
inheritance stays explicit, and absent declarations stay absent. qboot does not
infer the active workspace, effective edition or installed compiler. It verifies
the observed configuration against the execution witness and limits candidate
paths, file sizes, aggregate reads and emitted facts. Project prompt overrides
cannot omit or truncate the required review inputs to fit a budget.

The compiler-backed integration regression checks that code calls receive the
pinned edition and manifest hash, while the test writer still sees no
implementation. Negative cases cover stale/new/missing manifests, nonordinary
files, malformed declarations and budgets. Disabling the witness comparison made
the negative regression fail; the mutation was restored before validation.

These changes address observed failures and improve deterministic admission and
context. No controlled before/after Qwen experiment or general reliability gain
is claimed. A future real-model run must retain its own exact current-source and
prompt snapshot, original failures and independent review evidence.
