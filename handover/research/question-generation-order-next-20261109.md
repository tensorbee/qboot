# Question generation order — a small follow-up hypothesis

Research only; no source was changed while qualification3 is running.

The [operator-question definition](../../spec/05-schemas/common.schema.json) lists
required fields as question, why, proposed_default, options, recommendation_reason.
The [wire serializer](../../crates/qboot-model/src/schema.rs) deliberately emits
schema properties in required-field order because native grammars use that order.
This means the recommended wording can be generated before the offered options.

The failed gaps response in
[qwen-live-classification-compact-annotations-20261109](qwen-live-classification-compact-annotations-20261109/independent-assessment.json)
followed that sequence. Its recommendation began with an extra “Yes,” and did not
exactly match either later option. This is an observed association, not proof that
generation order caused the error. Other defects in that response would still need
admission checks even if its recommendation were corrected.

A small experiment should emit options before proposed_default while preserving
all fields, their constraints and their meaning. Either specialize the new private
stage's generation order or use an explicit schema-level generation annotation;
do not silently change unrelated protocols. Prove that the strict validation
contract is unchanged, including every required field and choice/reason constraint.
Keep actual wire ordering observable and reproduce it from the recorded source.

Start with a deterministic serialization regression and a controlled source-bound
schema comparison. Then use a frozen local-model diagnostic with identical task
content and clearly recorded settings, comparing exact recommendation matching and
complete request size. Do not count a controlled formatting experiment as new
feature, code, parent-budget or whole-flow qualification. No source/target values
may be manually corrected in a claimed end-to-end run.

This does not replace bounded critic correction, valid finding preservation, literal
and semantic evidence checks, or operator submission. A recommendation must remain
an exact offered choice with a specific reason, useful plain-English options and
free-text entry. Existing source/evidence guards and the 6,000-token cap remain.
