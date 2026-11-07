# Next: feature LLD and microtask planning beyond Sprint 0

Read-only design after the eighth fixture stopped. No additional model calls, builds or production changes.

## Evidence and existing limits

The eighth actual request contained conduct.rs's Sprint0-only instruction: no business logic, scaffold/smoke scope. Its first draft followed that framing despite the helper contract; normal review repaired it. Complete short prose did not make the first plan semantically correct.

Existing Refine { story, step: Tasks } is not the post-approval execution path: conduct::refine_story requires backlog Drafting/Review and planning::artifacts::apply_tasks writes backlog/tasks. Reusing it after backlog approval would disturb the approved backlog. Likewise TaskInputs::capture, plan_inputs, execution_scope, code_loop and task lookup currently select Sprint0 authority. Removing one prompt sentence would not implement spec16.

## Smallest proper vertical slice

Use one approved backlog story as a real feature, reviewed LLD and two dependent microtasks under sprints/sprint-1/. Run it through exact-plan approval and the existing guarded test/implementation loop, reopen between tasks, and retain current verification/microscope/as-built evidence. Keep Sprint0's scaffold behavior and files intact. Do not create another backlog or present planning-only controls as executable workflow.

1. Add a typed feature-design proposal, with requirement/AC references, exact interfaces and errors, state/data changes, boundary/compatibility cases, test intentions, open question IDs, applicable skill clauses and mandatory guard duties. Persist reviewed design under sprints/sprint-N/features/STORY-NNN/lld.md plus durable proposal/review records. Reuse canonical questions; no new tracker. Unresolved questions or a proposed approved-HLD/public-contract/policy change block dependent planning/execution and use the normal decision/approval path.
2. Add a distinct feature/microtask planning role and schema. Each task references the reviewed LLD and owns one observable behavior, exact permitted files/absence expectations, dependencies, named tests, task kind, skill clauses and guard duties. Default <=150 changed lines and <=6000 complete input tokens, inside project/model limits; split or escalate instead of truncating normative material. Keep full interface declarations in a bounded typed interface packet, not a 300-character behavior sentence.
3. Publish a reviewed exact FeaturePlan envelope with explicit user approval, frozen design/LLD/skill/guard/prompt/checker/workspace hashes and reserved globally unique task IDs. Store tasks under sprints/sprint-N/tasks and active receipts under .qboot/execution/. Reuse the no-replace records and before/after publication recovery. A preview or compatibility export alone cannot authorize running.
4. Generalize task execution through an explicit AcceptedPlan/TaskRef capability, not filename guessing: plan kind, approved run/hash, sprint ID, task ID/path and input witness. Adapt StageInputs/History/TaskInputs/require_current, task/test lookup and code_loop to this capability while retaining Sprint0 wrappers. Advance expected inputs only via recorded accepted writes, never by recapturing arbitrary current files.
5. Run ready tasks serially, persist per-task state and stop dependents on design questions, mandatory guard failures or bounded escalation. Code/config/guard tasks use compiled red-first, blind test-contract review, freeze, implementation and independent microscope. Prose/skill tasks use citation/prose/meaning checks without fabricated executable tests. As-built entries link accepted outputs/results; they must not silently rewrite approved LLD intent or rebase a frozen plan.

## Exact integration direction

Proposed typed Engine operations are ProposeFeatureDesign, ProposeFeaturePlan, ApproveFeaturePlan and RunFeaturePlan. Add verification/review/closure operations only when their complete guards are wired; Close must never change Git refs. Names are proposals, not existing API claims.

A new conduct/features.rs can use review::run, with feature_designer and microtask_planner roles. Reuse planning::TaskDraft/render_task/test assignment checks where semantics match. Replace Sprint0-specific authority lookups behind one validated plan resolver rather than copying the code loop. Include new policy/schema/packet modules in DesignInputs fingerprints. Make literal mandatory Rust/interface facts available to author, critic, repair and auditor, and budget the actual rendered messages.

Task packets must be stage-specific: exact signatures/return types and approved behavior for test writers, implementation files only for implementation roles, and frozen tests as read-only. Witnessing context_files is not evidence that the selected role actually received the required clauses. Missing norm/skill/guard classification is blocking, not silently not-applicable. Derive guard applicability from approved requirements and changed surfaces independently of the implementation's own declarations.

Before relying on the dispute path, fix role-specific audit output contracts: the eighth auditor schema allowed omitted ruling while the guard required it, and its generic diagnostic failed to guide repair. A distinct ruling schema should require upheld/rejected; validate exact test/spec references and quote evidence. Keep the normal guard and independent expected-result checks. A verified contradiction does not bless its suggested replacement.

## Focused acceptance

A deterministic mock story goes LLD review → unresolved-question stop/resolve → two-task proposal → exact approval → real red/freeze/code/microscope → reopen/resume → current sprint verification/review/close. Assert the feature prompt never receives Sprint0's no-business-logic instruction and the approved backlog bytes remain unchanged.

Negative cases cover outside edits, stale design/LLD/skills/guards/checkers, omitted mandatory packet content, oversize packets, wrong/new-existing output paths, missing/zero-subject guard coverage, frozen-test weakening and missing audit ruling. New guard code needs independent negative/mutation proof before promotion. Later failures supersede old passes; missing/skipped results never close green. Preserve current Sprint0 regression/recovery coverage. No more tiny helper fixtures should stand in for this feature workflow.
