# Small automatic decision packet: concrete seams

Read-only design against current context/conduct code. No code, model, build or checkpoint changes. This narrows `question-decomposition-eval-20261106.md` to an implementable first slice.

## Selection and scope

Start with Vision ordinary clarification. Keep other layer/story interview paths unchanged until their mandatory-context rules have tests. Selection returns a typed disposition, not fabricated question wording:

```text
ExistingQuestion(qid) | Category(name) | FullScopeCheck
```

Use `context::categories(project,scope)` for the allowed ordered category list and `interview::coverage_for(project,scope)` for canonical status/evidence. Choose the first unknown category, or an assumed category that lacks the active-assumption evidence already required by G3. Do not invent a new numerical “weakness” score. This stable order is an initial policy, not proof of optimal importance. Missing/duplicate/invalid category records fail rather than defaulting to covered.

Existing open blocking questions take precedence; use canonical `interview::{owns_question,answers,pending}` and row scope/status/priority/mandatory fields. Do not ask an existing unanswered decision again. Return/focus the existing question, or refuse new generation with its exact ID using existing UI behavior; no new model call is needed. If every category is covered, retain the existing full-scope/empty-round completion check and G3 behavior. A targeted question or advisory coverage_view cannot close the interview.

## Minimal construction and persistence

Add `context/interview_packet.rs::build(project,scope) -> DecisionPacket`, returning selected category, complete literal packet text and the actual source metadata tokens. The context module can reuse its private `observation::Reader` so raw stores are read once, hash/parsed from the same bytes, checked against the loaded Project and cumulatively bounded. Derive selection from those witnessed records; do not merely serialize a stale Project map and label its hash source authority.

First slice should change task decomposition before aggressive source deletion. Include product purpose, relevant intake statements, all active applicable requirements, imposed constraints, assumptions clearly labelled as assumptions, and canonical answered/open decision summaries. Include unknown/unclassified constraints conservatively; if they do not fit, refuse or defer rather than truncate. There is no existing trustworthy general category-to-constraint classifier. In particular, an `intake-default` kind/source marker alone cannot justify dropping an externally edited assumption containing a security constraint.

The intake source is generated docs/intake.md, not qboot.toml wholesale. Fresh diagnostic operational settings arrived largely through assumptions:active. A later narrow filter may exclude only demonstrably unchanged generated operational defaults; unknown/user-authored content stays. Do not drop an owner-imposed technical constraint merely to make Vision prose less technical. Label its later-layer role and instruct the author to ask about the selected business decision.

Omit the whole-layer *coverage-writing task* from the targeted author's instructions; keep canonical coverage authoritative outside this author packet. The shared question_batch shape can carry an empty advisory coverage_view. Qwen chooses the actual unresolved decision and writes its question/options/default/reason; the engine supplies no pilot-specific gold question or options.

Use a frozen private packet file under `.qboot/review/{run}.interview-packet.json`, created with confined write_new. A failed first model call may leave an unreferenced immutable packet, not a pointer to a nonexistent ledger. Store its original exact token plus all underlying source tokens in ledger.metadata_inputs. The packet's own hash proves only packet identity; existing Catalogue/source_authority remains the authority. No synthetic source_authority value is introduced.

## Exact conduct/context changes

- `conduct.rs::run_round` retains phase/cap/previous-ingest checks. Selection is automatic within normal RunRound; do not hard-code actors in production or replace config's maximum batch size with a new global preference.
- `conduct.rs::spec`, after it knows run_id and loads the interviewer Prompt: for the new default protocol, prepare/load the immutable packet and replace a declared `interview:decision` slot with a concrete priority-1 `file:<bound packet path>` slot. A dedicated abstract source renderer is unnecessary for this first seam. Literal file contents are not template-interpolated.
- Update the builtin interviewer prompt to declare that slot and target one decision; keep the shared schema/framing rules. Existing project-custom prompts do not automatically lose their sources or norms. Treat the declared packet slot as protocol opt-in; older/custom prompts retain their current path until explicitly updated/reset. Preserve every additional custom mandatory slot and its witness; never silently replace all slots with one packet.
- Call normal `context::assemble` and `inputs_observed` on the same bound file slot. This makes the exact packet enter both author and the normal literal Spec.inputs used by repair/review. Do not inject review:inputs and then expect inputs_observed to retrieve it: that function renders with review=None. Merge the packet builder's underlying source metadata with existing broad catalogue/Project/STATE/IDS metadata; do not narrow current freshness coverage to just displayed snippets.
- Capture the selected category/packet identity in the precheck closure. Run normal precheck_batch first, then a targeted guard: at most one total new decision across ordinary questions/contradictions; ordinary question category must equal the target. A genuine newly discovered contradiction can replace that clarification only through normal known-ID/contradiction guards; do not suppress conflicts to maintain category purity. An unresolved selected category with no question/conflict is not evidence of coverage.
- `critique_for` keeps the full required faithfulness/prose lenses and scope. The exact mandatory packet plus all applicable norms must reach both. Preserve independent source/inference checks: reducing author duties must not shrink reviewer authority or let packet annotations become approved facts. Normal publication remains unchanged.
- Resume in `conduct.rs` currently reconstructs Params separately and omits project_type even though run_round supplies it. Centralize just interview Params and retained target identity. Resume must reuse its original packet/token and source witnesses, not select a new category from current coverage. Missing original packet, altered source or changed selected premise refuses; an old nonpacket run is not silently upgraded.

## Focused tests

1. Real initialized/mock RunRound selects canonical first unknown; changing model coverage_view cannot change it. Supported assumed categories are not silently reopened; unsupported assumed status remains a blocker. Missing/duplicate category records fail.
2. Existing canonical mandatory/open question prevents a duplicate request; historical same-QID locations do not win selection. No known outstanding decision is converted into invented prose.
3. Exact user constraints and active requirements survive packet generation; a security clause in a default-labelled but edited assumption is retained. Imposed language/deployment constraints are not dropped. Unknown classification and oversized mandatory context refuse without a model call.
4. Packet matches exact source bytes/tokens; source mutation between build/assembly/review/acceptance refuses. Literal `{{project_type}}` in user material remains literal, while the actual interview task parameter is filled on initial and resume paths.
5. Actual author, faithfulness, prose and repair requests contain the same frozen packet and custom mandatory clauses. Reviewer lenses/full source authority are preserved. No model endpoint/build/sprint defaults are promoted to business facts merely by formatting.
6. Target drift, two decisions, wrong ordinary category and unsupported contradiction refs fail. Valid one-axis actor sets containing “and” remain allowed. Normal framing/prose/evidence checks still apply.
7. Resume after coverage/packet/source changes cannot silently reselect; first-call failure leaves no usable dangling index. Old/custom prompt paths remain unchanged, and targeted mode never claims full coverage.

This first code task is packet preparation/binding plus actual request/precheck integration and deterministic mocks. The next measured Qwen comparison holds model/settings/schema/caps fixed and evaluates two held-out decisions independently. Neither schema success nor a smaller prompt establishes question-quality reliability.
