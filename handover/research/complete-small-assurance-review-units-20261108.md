# Complete small assurance review units

This is a proposal for the next implementation, based on the current source. It
is not delivered task planning, guard review, feature approval or qualification.
The frozen qualification-4 inputs are unchanged. No new operator policy decision
is needed to preserve the existing bounds and approval rules.

The new assurance-planning packet carries exact retained tasks, the retained LLD,
the original feature sources and complete observed skill text. It refuses more
than 6,000 estimated packet tokens or 256KiB. That is an early refusal check:
headers, schemas, candidate text, corrective retries and review history still count
toward each final role request. A packet near its own limit may therefore be too
large for a complete author or critic request. Increasing a caller's budget cannot
remove the hard packet cap.

Do not solve this by shortening normative text, omitting an inconvenient source,
calling a summary approved or treating the author's relevance declaration as
complete coverage. The next step should make the population of small review units
explicit and retain evidence for every required unit.

## Proposed sequence

1. Start from the exact retained task/design versions and the engine's inspected
   population of approved documents, requirement rows, manifests and planned write
   surfaces. Keep uploaded references and observed code distinct from approval.
   A copied wiki statement or an unconfirmed assumption cannot establish policy.
2. Partition large approved source inputs into literal units with their original
   full-file hash, exact span, heading ancestry and source role. Preserve complete
   clauses and relevant references. A clause that cannot fit needs further design
   work; do not silently cut it. Determine the complete unit population before
   model calls, with byte/read/entry limits as well as prompt limits.
3. Ask separate blind classification calls about each source unit and the exact
   changed surface. Record applicable, not applicable or unresolved, with literal
   evidence and a reason. Relevant cross-references require exact additional
   source units. Unknown meaning or policy returns a fully framed operator
   question with options, a justified recommendation and free-text entry.
4. Independently review those classifications. Require the exact expected unit
   population; missing units, changed sources and unanswered questions block the
   result. A saved pass flag cannot replace the admitted responses. Existing
   mandatory feature reviews retry invalid evidence within the fixed limit, then
   remain unreviewed; the assurance path must explicitly retain that protection.
5. Form the union of applicable clauses and guard duties. Select technology
   guidance from inspected manifests and approved architecture, and domain
   guidance from approved requirements. Keep security/workflow coverage unresolved
   until the independent gate has established it. A guard's name or declared
   purpose alone cannot establish that its code enforces the duty.
6. Assemble every complete task role request, including schemas and retries,
   against the actual lower configured limit. If the required clause/contract
   union cannot fit, Qwen must propose smaller task boundaries and pass review
   again before plan approval. The operator should not have to write helper cards
   by hand. Do not change an already accepted plan through ordinary code repair.

This is a coverage scheme for preparing inputs, not a guarantee that a model's
semantic judgement is correct. Guard meanings, independent fixture expectations
and actual positive/negative results remain separate gates. The current exact
per-subject trial comparison prevents missing or misattributed fixture rejections;
it does not decide whether the fixture represents approved behaviour.

## First concrete delivery

Add the assurance proposal author/reviewer/repair path for the already bounded
case first. Bind the exact input capability and source witnesses to an immutable
private proposal, with no registry promotion or plan/code authority. Preserve
unresolved classifications and proposed policy changes as blockers. Do not expose
a UI action until it completes its actual operation and displays the real result.

The current strict review-kind set contains only `feature_design` and
`feature_tasks`; a new assurance kind needs explicit original-input enforcement,
mandatory evidence admission, retained critic replay and operator-question rules.
The existing review lens enum has no security/workflow labels. Use appropriate
canonical lenses with clear assurance guidance, or deliberately extend the schema;
inventing an unchecked label cannot supply a review.

Then add source partitioning for cases which refuse the complete request bound.
Test an omitted unit, invented quotation, changed source/span, wrong source role,
unresolved classification relabelled not applicable, incomplete critic population,
and a lower configured budget. Require actual-source mutations of the population,
literal-binding and complete-request guards to fail independent oracles. A small
passing packet must still work. No test should approve a plan or run code merely
because a proposal was reviewed.

## Source anchors

- [Bounded assurance inputs](../../crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance.rs)
- [Original feature source packet](../../crates/qboot-core/src/feature_design/packet.rs)
- [Retained exact task proposal](../../crates/qboot-core/src/feature_design/proposal/tasks/retained.rs)
- [Mandatory feature evidence admission](../../crates/qboot-core/src/review/feature_admission.rs)
- [Complete retained critic responses](../../crates/qboot-core/src/review/feature_critic.rs)
- [Review kind and stop rules](../../crates/qboot-core/src/review.rs)
- [Scope and original-input enforcement](../../crates/qboot-core/src/execution.rs)
- [Existing typed feature proposal operations](../../crates/qboot-core/src/conduct/feature.rs)

M11 remains open. This note adds no real-Qwen success, runtime permission,
dependency/service installation, guard promotion or approved feature plan.
