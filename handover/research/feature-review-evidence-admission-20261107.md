# Proposed next gate: admitting mandatory feature reviews

Operator approved the recommended bounded-retry/stop rule on 7 November 2026.
Implemented in source checkpoint `d54179d` after the v4 controls/CI finished.
Focused Engine/unit/mutation checks and live one-lens Qwen admission controls pass;
renewed full CI and current native checks pass. The exact 747-input manifest,
raw logs and verification record are in the continuation evidence directory.
The legacy feature loop previously retained
spec/15 semantics: only verified blocking findings force repair; unsupported
findings are dropped and kept in the ledger. This note does not change that rule.

The unchanged v1 bad draft passed the v3 regression review: Qwen classified source
attribution defects as minor and missed a total-return claim disproved by the
preserved overflow example. The v4 guidance makes the intended severity explicit.
Its early faithfulness response reports blocking findings, but fills `against` with
analysis instead of a literal input quotation. Those findings cannot establish a
blocking result. A later gaps response does quote the candidate's own contradictory
statements exactly. Preserve the final verdicts rather than counting model labels.

The next guard should distinguish invalid critic evidence from a valid negative
review. Recommended design: before completing a mandatory feature critic call,
validate its allowed evidence kinds and literal bindings against that exact unit.
Return invalid-quote diagnostics through the existing bounded model-call retry.
If the reviewer still cannot produce admissible evidence, stop as unreviewed and
retain the unchanged candidate/raw calls. An empty, structurally valid review is
still possible; this guard cannot certify semantic correctness or completeness.
Valid negative findings remain negative and reach repair/operator escalation;
never retry them until the model says pass. Do not change model severity in code.

Start with the new feature scope. Counterexample execution and unrelated legacy
reviews need separate assessment; do not execute model commands during a data-only
feature critic. Keep per-question projection's valid-negative admission rule intact.
The operator explicitly chose retry within the existing limit, then stop as
unreviewed if evidence remains invalid. This authorizes the feature-scope exception
to spec/15; legacy reviews retain drop-and-continue. No temporary UI or implementation
authority is introduced by this choice.

Verification should include a real mock-server response with a nonliteral `against`,
then a corrected same-unit excerpt, proving bounded retry and retained raw evidence.
Exhaustion must not accept the draft or invoke author repair on an unadmitted review.
Valid empty findings and literal negative findings need contrasting controls. Add
cross-question/lens borrowing, unknown evidence kinds, unchanged candidate/input
hashes and retry-budget exhaustion. Preserve min-excerpt and literal-source rules;
short bad text can be quoted with its surrounding field, rather than weakening checks.

This gate complements explicit public-contract claim provenance and precise task
packets. Qualification still needs a fresh owner-intent → operator questions → LLD
→ automatically bounded tasks → Qwen-only implementation with independent executable
acceptance. Repeated critics and citation hashes alone do not meet that objective.
