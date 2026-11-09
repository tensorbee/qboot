# Smaller complete assurance units

Research/design input, not implemented behaviour, plan approval or a changed budget.
M11 remains open. Current frozen qualification is recorded separately in
`../work-in-progress/feature-planning-qualification-1/`.

## Actual boundary reached

The fresh [scoped-task repair trial](qwen-scoped-task-repair-20261109/independent-assessment.json)
retains all 494 source inputs unchanged. Actual Qwen task repair completed and all
five task reviews ran. The private draft retained two verified major findings about
missing overflow-check execution settings. Existing policy repairs blocking findings;
major findings remain visible at the next gate. A private reviewed draft is therefore
neither an execution-ready plan nor evidence that these settings exist.

Assurance authoring was refused before HTTP: 7,201 estimated input tokens versus 6,000.
The exact rejected body is in the assurance-planner call record under that trial's
`project/.qboot/log/calls/`. It has 18,721 serialized characters: system 2,591, user 9,683,
and a 5,350-character server schema, plus transport fields/escaping. The original
source packet is complete. No failed request was sent and no assurance output exists.
Even deleting the whole 2,591-character system message would leave 16,130 characters,
above 15,600 at the existing JSON estimator rate. Prompt wording alone cannot make
this exact request fit. Do not remove meaningful rules merely to chase that bound.

## Next implementation direction

Partition assurance work into explicit finite review units tied to the exact retained
design/task versions. Keep full original inputs in the owning capability and record;
retain each actual model packet separately. The engine must enumerate units and
account for the whole surface population, with one result per required unit. The
model cannot select which surfaces disappear from review or invent trusted subjects.

First try separate output schemas and short role instructions while keeping the
entire current source packet unchanged in every call. This avoids introducing an
input-slicing authority before one is needed. Measure the complete requests on the
saved real packet, including review and repair, before selecting the design.

An [offline classification-output prototype](assurance-output-unit-sizing-20261109.json)
reduces the exact author request from 7,201 to 5,283 estimated input tokens while
keeping every message after the system instructions byte-for-byte unchanged. It
uses a smaller classification schema and shorter instructions for that unit alone.
This is a sizing result only: later skill/guard/policy units, complete review/repair
bodies, cross-unit coverage and real Qwen performance remain unestablished.

Separate surface/domain classification, applicable skill clauses, guard duties and
proposed policy questions where they are independent decisions. Each call needs a
small output schema and all normative sources needed for that unit. A narrower
output alone does not establish that the associated input slice is complete. Any
source partition needs an explicit, reviewed coverage/dependency account, exact
source provenance and conservative refusal when completeness cannot be established.
Do not silently summarize or drop contract clauses, condition branches, source
rows or other units' constraints. Preserve cross-surface and whole-plan consistency
reviews; passing a row review cannot replace those obligations.

Keep author, repair, review and malformed-output retry bodies within the same 6,000
cap, including schema and history. Check actual reported usage after HTTP too.
Never weaken schemas, evidence admission, permission checks or source freshness.
A finite aggregate draft still grants no skill/guard promotion, runtime/service
access, executable proof, feature-plan approval or permission to execute code.

Start with the exact real design/task values as provenance-bound fixtures. First
reproduce the oversized actual-Engine request before changing composition. Add
positive complete-unit controls and negative missing/duplicated/substituted units,
wrong parents, omitted normative sources, invalid evidence, stale inputs and
bounded repair exhaustion. Keep expected mock data distinct from actual Qwen work.
Follow with a new frozen real-model run and independent semantic assessment;
retained old attempts are not evidence that a new prompt ran successfully.

## Related required work

[Obligation preservation](contract-obligation-preservation-next-20261109.md) remains
necessary before whole-feature claims. A design repair previously deleted a required
conditional test intention despite five passing reviewers. Stable cited obligations
and scenarios below a coarse AC can make the required population explicit; neither
literal quotations nor exact task test-name ownership prove semantic completeness.

Execution packets also need explicit verification variants: actual settings, exact
required tests and compiled results. Missing settings, skipped/zero-test variants or
an unavailable confined compiler cannot count as a pass. Preserve reported review
severities under the existing policy; do not silently turn all major findings into
blocking findings or treat an advisory as a resolved obligation. These requirements
belong to readiness/proof boundaries, not an unsupported claim that a draft executed.

The model alone must turn owner intent/documents/answers into precise tasks. A
frontier-written helper card, manually repaired target or host-only compiler oracle
cannot qualify that objective. Accepted real-Qwen code helpers remain 6; no whole
feature or real assurance HTTP call is established by this trial.
