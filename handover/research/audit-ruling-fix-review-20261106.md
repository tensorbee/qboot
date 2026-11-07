# Audit ruling fix: independent read-only review

Reviewed live audit_dispute, required test_audit schema/prompt, review::run repair schema selection and resume/cache paths. No builds, model calls or production edits. Eighth evidence remains immutable.

The schema separation is sound: network author/repair responses use test_audit while durable kind remains test_dispute, preserving the existing resume dispatcher and non-overridable code/audit behavior. Required ruling survives repair through spec.author.schema. Literal manifest facts are budgeted inside mandatory review:inputs; merged author source metadata and DesignInputs schema/prompt/checker hashes cover the new policy. No implementation is added by those facts.

## Concrete remaining findings

1. Audit repair inherits arbitrary custom repairer slots. A normal global repairer customization with source=file:src/lib.rs, priority1 sends implementation text to audit repair; author slots are replaced but repair slots are only supplemented with require_inputs. Restrict audit repair to controlled literal inputs/current ruling/digest/ledger, matching author blindness. A regression can add an implementation-only sentinel and that custom slot before plan review, force one audit repair and inspect both requests.

2. Audit subject and cache routing are not bound. resume_test_audit reads editable .qboot/review/RUN.audit.json without checking an original subject token. audit_dispute writes it again and computes a new key from the supplied subject. The earlier cache remains pointed at the same run. Cache reuse checks accepted status, fresh source inputs and ruling artifact hash, but not the cached subject, selected run kind/scope or ruling test/spec identity.

Concrete sequence: escalate an audit; change only stored test_text while retaining name/ref; resume against substituted text; then the original cache lookup can reuse that same accepted ruling for the original subject. This authorizes an audit decision/test rewrite under substituted evidence. Subsequent test rewrite/code checks still apply; this review does not claim final arbitrary-code acceptance.

## Minimal regressions and recovery constraints

- Extend an_escalated_audit_resumes_without_losing_the_disputed_candidate: tamper stored test_text, run_id, test_name or spec_ref; reopen; RetryWithNote must refuse before queued model calls. Preserve unknown bytes, pending candidate and frozen hashes rather than overwriting/adopting them.
- Test a cache entry pointing to a different accepted audit subject/run, and a ruling with mismatched test/ref. It must not reuse merely because pending JSON and its ledger hash agree.
- Keep legitimate unchanged-subject resume, rejected and upheld decisions, and proposed-counterexample audit resume. Proposed counterexamples are intentionally not yet in the frozen test list; blanket frozen-membership enforcement would break them.
- Carry the original immutable subject token into resume before reading it. Recapturing the edited subject as the new metadata baseline recreates the issue. Pending artifact edits may advance only the pending candidate token, never subject tokens.
- Validate immutable subject/prompt data or a dedicated receipt on cache reuse. Requiring all old workflow metadata tokens verbatim is incorrect: record legitimately changes STATE/ledger/pending. A mutable cache cursor can CAS to a fresh run when policy/source changes; the immutable per-run subject cannot be rewritten. Missing legacy subject evidence should refuse reuse, not bootstrap authority from observed bytes.
- New schema requires spec_excerpt even for rejected rulings. The existing a_failing_counterexample_is_audited_before_it_joins_frozen_tests mock response omitted that property at review time; use an empty excerpt if requiring all five fields is intended.

These gaps predate the response-schema fix but remain in the same live audit authority path. Parent has acknowledged both and is implementing subject binding/slot restriction.
