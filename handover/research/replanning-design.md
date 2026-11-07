# Reviewed replacement plans: implementation notes

Research and implementation record, 5 November 2026. The proposal/approval
operation is implemented; see the current M11 report for verification evidence. Specs 16/17 already authorize proposal, explicit plan approval,
preservation of frozen backlog approval and separate Git actions.

The current `PlanSprint0` creates active files immediately and then runs them.
With stale-input guards, an existing stale plan can only fail Continue; there is
no safe replan operation yet. Replace this initial creation path with a reviewed
proposal and explicit approval. Existing Continue behaviour remains for an active,
current approved plan. Update old test helpers to approve their real generated
proposal explicitly, retaining all existing execution assertions.

## Proposed flow

1. Generate a replacement proposal through ordinary `review::run`, preserving the
   task-card schema, deterministic checks, blind review and bounded repair. Keep
   its review record separate from `state.review[active plan]`. An accepted model
   review is a reviewed draft, not human plan approval.
2. Reserve fresh global TASK IDs and persist the exact rendered preview/mapping
   with the proposal in one recoverable metadata publication. A lost proposal may
   consume IDs; never reuse them. Match the allocator version actually used by
   review/rendering; do not recapture a later ID store. Check count overflow.
3. Keep active plan/card/code/test/history files unchanged while previewing.
   Private proposal files should not become new source inputs or invalidate a
   still-current active plan. Continuing old approved work may make the proposal
   stale; that requires fresh review, not automatic rebasing.
4. Approval receives the proposal run and exact preview hash, rechecks design,
   source, predecessor and ID reservation, and writes an approval receipt. Then
   publish new plan/cards, active review pointers, archived predecessor and fresh
   linked history through the recovery protocol. Do not auto-run before approval.
5. Keep Run/Continue separate after activation. Preserve existing source and frozen
   tests; obtain fresh verification under the replacement plan. Never carry old
   accepted status into current acceptance. Do not retire/rewrite old tests as an
   incidental replan action; a conflicting obsolete test needs a separate reviewed
   migration/decision.

## Record and guard choices to implement

- A private latest-proposal pointer and immutable run-specific proposal body keep
  rejected/superseded drafts distinguishable. The preview must contain exact plan
  and card text, source/input versions, predecessor, reserved IDs and review link.
- Keep the original model review ledger immutable. Activation needs a distinct
  human approval receipt or an explicit derivation link rather than pretending
  another model review occurred. Teach plan replay to recognize the approved
  proposal's exact outputs only after that receipt is current.
- Extend publication authority deliberately for proposal reservation and plan
  activation. Its current validator accepts code/test reviews only; do not disguise
  plan publication as a code task. Plan replacement intentionally starts from the
  freshly reviewed observed tree, not replay of an invalid old plan.
- Archive observed old plan/card/history bytes with a manifest. Record the old
  reviewed hashes separately and mark mismatches/missing originals. A current
  edited file is not the original accepted file. Retain old review, task-state,
  source and test records in place. Archive the union of observed card IDs and
  previously reviewed card paths where these differ.
- Fresh history links the new plan to the predecessor/archive manifest. Replay
  validates that link and never treats historical code acceptances as current.
- Validate active-task membership at execution/resume boundaries; retained old
  cards must not become runnable under the new plan. Keep historical escalations
  visible as historical without offering a misleading runnable action.
- Check new smoke-test names against retained frozen suites. Do not silently
  collide with, replace or weaken old tests to make replanning possible.
- Snapshot allocator, predecessor history and task metadata used for rendering
  and approval. Root state merges must preserve unrelated current records. Pin
  exact read versions through preparation, just as code publication now does.

## Acceptance cases

Initial proposal leaves no active plan/code; exact approval activates it; execution
then passes existing red-first/code/review tests. Replanning a changed/reapproved
design preserves backlog approval, code, frozen tests and old records, uses fresh
IDs and gives independently current evidence only to the new work. Source,
proposal, allocator or predecessor changes invalidate approval. Reopening after
each reservation/activation write finishes exactly once. Read-only, malformed,
unapproved, duplicate approval, active-task membership and obsolete-test cases
fail closed. UI preview/approval, keyboard, accessibility and existing screenshots
must remain covered. No Git ref or remote operation is a side effect.


## Implemented guard details

Plan proposal and activation have distinct durable-publication authorities; neither
pretends to be a code review. Proposal review reserves IDs, writes the exact preview
and preserves an immutable run-specific report. Explicit approval publishes the
reviewed Markdown, a separate approval receipt, predecessor archive and linked
execution history. The original model ledger is unchanged by activation. Legacy
plans without execution witnesses can be archived without manufacturing proof.

The current approval policy conservatively requires the complete workflow state
produced by reservation to remain unchanged. It does not automatically merge later
state edits. Source/design, allocator, predecessor history and retained task-state
changes also require a fresh proposal. This preserves edits and stops instead of
silently adopting a different review population. Code/test saves separately preserve
unrelated records when their exact preparation-time input versions still match.

Accepted historical test-review records and current execution-history test runs
also constrain the frozen-test index. Removing its mutable state pointer cannot
silently unfreeze the suite. A stale plan has an explicit replacement operation;
retired task Run, code resume, audit resume and escalation actions stop. The UI
shows such reviews as historical, and links in an unpublished plan open its task
preview rather than a nonexistent file.

This is the existing Sprint 0 card/code flow with explicit approval and safe
replacement. Feature LLD, 150-line/6,000-token microtasks, registry-derived guards,
independent microscope and sprint review/close remain separate unfinished work.
