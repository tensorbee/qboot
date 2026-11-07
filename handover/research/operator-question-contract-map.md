# Every Qwen question needs decision framing

Read-only implementation map, 6 November 2026. User clarification: qboot leads
from broad intent/documents through a plain-English interview to qualified tasks;
every operator-facing Qwen question has options, one recommendation with an
explanation, and a free-text answer route. Document ambiguity asks the operator.
No production edits, models, builds or tests were run for this map.

## Producers and current losses

| Route | Schema / Rust / persistence | Gap |
|---|---|---|
| Layer interview and story interview | `question_batch`; `interview::{BatchQuestion,QuestionBatch}`; `conduct::run_round`; `interview::apply_batch` writes the canonical Question and numbered round | `options` key is required but permits zero entries. No recommendation explanation or exact recommended-option membership check. Prompt says merely “Prefer” options. |
| Contradictions in interviewer output | `question_batch.contradictions`; `interview::Contradiction`; `apply_batch` → `add_contradictions` | Only between/explanation/question exist. Writer explicitly uses empty default/options. Contradictions are mandatory but lack decision framing. |
| Contradictions in answer analysis | `answer_analysis.contradictions` references the same schema; `AnswerAnalysis`; `apply_analysis` → `add_contradictions` | Same loss. Existing between/repetition/skipped checks must survive. |
| Layer playback and story wireframes | `diagram_set.new_questions` → `common.new_question`; `playback::{DiagramSet,DiagramNewQuestion,apply_scoped}` → `add_questions` | Schema permits optional options, but Rust type has no options field. Deserialization discards the field. Writer then places empty options in BOTH canonical row and ad-hoc Markdown. |
| Spec writer / redraft | `spec_draft.new_questions` → common definition; `docs::SpecDraft`; `drafting::apply` → `playback::add_questions` at line 138 | Same option loss. |
| Story splitter | `story_set.new_questions` → common definition; `planning::artifacts::StorySet`; `apply_stories` → `playback::add_questions` at line 376 | Same loss. |
| Reviewer decision during any lens | `review_findings.question_for_user`; `review::critique_lens` → `FindingRecord.question` | String only. No options/default/recommendation/explanation. Evidence verification verifies the finding, not the safety of a fabricated recommendation. |
| Automatic review-question conversion | `conduct::accept` gathers `FindingRecord::asks` for spec/story/wireframe/test-list/task-card output; `finding_questions` writes through `add_questions` | Uses question string or invents “How should this be settled?”, and derives default from `fix` or empty. Neither supplies actual reviewed choices. |
| Manual “Ask me instead” | `Command::AskFinding` → `Engine::ask_finding` → `finding_questions`; available on any verified selected finding | A finding with no operator question is converted anyway; fallback question/default invent semantics. Existing stored findings cannot be safely upgraded by copying their suggested fix. |
| Future document ambiguity, feature LLD and microtask qualification | Not yet implemented as a general synthesis/interview-to-feature flow | Must use the same contract and canonical questions. Sources UI retaining text does not yet analyze ambiguity or qualify tasks. |

`common.new_question` is used by all three diagram/spec/story producers; fix its
definition and all consumers together. Test-list/task-card schemas have no direct
new-question array; their questions arise through review findings. Sprint 0 also
uses review findings, but `conduct::accept`'s automatic conversion list does not
include `Kind::Sprint0`. Do not add a hidden question store for that path.

All schemas have both `assets/schemas/` and `spec/05-schemas/` copies; prompts have
`assets/prompts/` and `spec/08-prompts/` copies. Current spec/03 §3b explicitly
allows empty contradiction defaults. The latest user requirement supersedes
that behaviour; update the normative examples and tests deliberately rather than
pretending the older empty-default path already satisfies it.

## Persistence, views and answer routes

`formats::stores::Question` (`docs/questions.toml`) is the canonical tracker.
`formats::round::NewQuestion` / `question_block` render the read-only wording in
numbered rounds or `docs/interview/<scope>/adhoc.md`, with mutable answer blocks.
The two representations must carry identical framing. `docs/questions.md` is a
generated index, not a competing source. IDs, `answer_ref`, contradiction between
IDs and existing lifecycle/coverage records remain canonical.

`interview::QuestionCard` includes why/default/options and
`interview::view` reads canonical wording plus answer-block text. It has no
recommendation explanation. `snapshot::OpenQuestion` carries only id/layer/text;
it cannot render a complete answerable question outside the interview.

- `screens/Interview.tsx::Question` renders option buttons, Default, and an
  Answer action opening the composer. Keyboard 1–6 picks an option; D accepts
  default; Enter opens free text. Preserve free text even when choices exist;
  label the recommendation explicitly and display its explanation separately
  from `why` (which explains why the question matters).
- `layout/Composer.tsx::submitAnswer` accepts free text in interview and playback;
  `lib/interview.ts::answer` sends `SetAnswer`. `formats::round::Answer::parse`
  supports exact `option:`, `default`, `skip` and free text. Do not preselect or
  submit the recommendation as if the operator chose it.
- `layout/Inspector.tsx::AskablePanel`, document review actions and
  `lib/drafting.ts::askFinding` expose manual AskFinding. `ReviewPanel.tsx` only
  shows “Ask: <string>”. Rendering a Qwen decision there must show its framing or
  link to its complete canonical decision card.
- `screens/Playback.tsx` and Inspector let A target a diagram's `?Q` in the
  composer, but no options/recommendation are available there. Inspector's general
  Open questions list likewise shows text only. Reuse a shared decision-card view
  resolved from the canonical row; do not reconstruct choices from diagram labels.
- Backlog story interview uses the same Interview screen with `interviewOf()`
  selecting `storyView.interview`. Preserve explicit story scope when finding
  decisions become questions; `ask_finding` currently takes a layer, while
  automatic `finding_questions` receives the original story scope.

User-authored input is different: `answer_category` synthesizes an already
answered capture row at the round cap with empty options/default. It is an
operator's volunteered answer, not a Qwen question to present for a decision.
There is no public AddQuestion Engine command in the current enum. Diagram
Mark wrong stores a correction note; it does not itself create a Question row.
Spec/03 permits user notes to become questions, so that future route must retain
user text as source and have Qwen produce reviewed framing only when asking a
follow-up. Do not impose invented choices on old or user-authored captures.

## Shared contract with legacy-safe boundaries

Introduce one shared model-facing `OperatorQuestion` concept, with a single
semantic validator and renderer used by every producer. Required semantics:

- Nonblank plain-English question, `why`, 2–6 distinct nonblank choices.
- One exact recommended choice and a nonblank explanation of that choice.
  The existing `proposed_default` can remain the exact recommended choice to
  minimize answer-grammar churn; add `recommendation_reason`. Do not concatenate
  the rationale into the selected value or rely on a “(Recommended)” suffix.
- Free text is always supported by the Engine/UI, independent of model output.
  `skip` remains an explicit existing action and does not count as one of the
  model's substantive options.
- Existing category/key/priority/blocks/between/claim/evidence belong to the
  producer envelope. A question's recommendation cannot change approved policy.

Use a shared schema definition where nesting permits, or shared property refs
plus a common Rust validation function where keeping existing flat fields is
less disruptive. Do not combine `allOf` with incompatible closed-object schemas.
New model output must be strict; legacy persisted records need a separate loader
compatibility path. The validator must be called for ordinary questions,
contradictions, common.new_question and reviewer decision objects, not only one
outer schema. Structural validation cannot establish plain English or that the
recommendation preserves intent; blind prose/support review must see the complete
framing and evidence.

For review findings, make new `question_for_user` output a framed object. Persist
a new optional framed field in FindingRecord while preserving the old optional
string for loading historical ledgers, or use a versioned legacy/framed sum type
in the persistence loader only. Current model schema must not allow the legacy
string alternative. `asks()` needs to distinguish “requires a decision” from
“has framing ready to publish”; missing framing must never convert the finding
into an implementation repair permission. Today the schema permits both `fix`
and `question_for_user`, but `asks()` requires `fix.is_none()`: supplying both
routes the finding into repair. New validation must make repair-only and
decision-bearing outcomes unambiguous; a decision must never become repairable
merely because the reviewer also suggested an answer.

Automatic conversion copies only validated, reviewed framing verbatim. A manual
AskFinding on an old/string-only/no-question finding needs a bounded, reviewed
question-framing model operation over the exact original finding/evidence and
current approved inputs. Convert `ask_finding` to async with the normal task guard,
budget and frozen-input checks. When the model is unavailable or framing fails,
keep the finding unresolved with a concrete explanation; do not manufacture
empty options, fix-derived defaults, yes/no answers, or approve the ambiguity.
Separate framing review does not approve a proposed behaviour change.

Legacy question rows and answers remain readable. New Qwen decision questions
must satisfy the new contract. Previously stored unframed open decisions need
reviewed reframing before being offered as complete new guided questions; preserve
their IDs/resolution history and bind any successor wording explicitly. Do not
rewrite old question blocks/answers or retroactively add a recommendation.

The new fields are semantic inputs: propagate through `Question`, `NewQuestion`,
QuestionCard, bindings and shared UI; include them in
`knowledge::input::QuestionContext`, `question_context_from_row`, fingerprints and
generation-time row/block pairing. Version these semantics while continuing to
verify retained v1 evidence. A changed rationale/options/default invalidates an
old displayed fingerprint. A fingerprint alone still grants no canonical source
authority. `SetAnswer` currently remains the older scope/qid/text path; do not
claim that adding a DTO field implements the separate typed submission workflow.

## Review visibility and deterministic regression targets

Current blind-review renderers omit important question material:
`conduct::critique_for` returns no critique for QuestionBatch;
`analysis_doc` shows only contradiction question/between;
`diagram_docs` emits drawings/IR/not_drawn but not new_questions;
`draft_docs` emits only documents; `planning_docs` filters out ad-hoc questions.
Add shared literal rendered question sections so prose/support reviewers see
choices, recommendation and rationale. Charge all required framing to full
role-specific input budgets; never truncate it to fit.

Extend the existing tests rather than building a parallel workflow fixture:

1. Shared schema/validator cases: missing/empty/one/duplicate/oversized choices,
   nonmember recommendation, missing rationale, unknown fields and plain whitespace
   fail before publication; exact Unicode labels survive without normalization.
2. `tests/interview.rs`: batch fixture at line 110 currently uses `options=[]`;
   replace with real choices. Extend contradiction tests around 914 and
   `analysis_findings_that_need_a_decision_wait_in_the_panel` around 1372 to assert
   full canonical/ad-hoc framing and free-text response. Preserve repetition,
   skipped contradiction and unchanged-source tests.
3. Playback regression: `context_set` around line 1000 supplies actual options and
   rationale; `playback_questions_are_answered_then_the_interview_reopens` around
   1222 must assert exact options in both stored row and rendered block, then choose
   a real option and also exercise free text on another framed question.
4. `tests/planning.rs::{story_set_review_decisions_become_tracked_questions,
   test_list_review_question_blocks_ready_and_automatic_backlog_review}`: complete
   framing survives automatic conversion and blocks readiness until resolved.
   Cover spec drafts and story wireframes through the same shared writer.
5. Legacy finding string loads unchanged; manual Ask triggers reviewed framing;
   failure/offline/stale evidence publishes no new Q or approval. A finding with
   `fix` alone cannot make that fix the default. Dropped evidence cannot be asked.
6. `knowledge/input.rs`, `input/row.rs`, `generation/fragment.rs` and
   `tests/interview.rs::displayed_question_carries_its_semantic_fingerprint_without_claiming_authority`:
   changing only the rationale changes new fingerprints, old evidence still
   verifies, exact row/block pairing survives and stale displayed answers fail.
7. `app/tests/interview.test.ts`, `app/e2e/{interview,playback,drafting,backlog}.spec.ts`:
   choices/recommendation/reason/free text in layer/story/playback/review routes;
   keyboard and accessible names; read-only disables submission; no auto-answer.
   Existing drafting Q shortcut assertion must also check the resulting framing.

Document ambiguity belongs at ingestion/synthesis before downstream qualification:
retain the exact source version/excerpt, create a framed canonical question for
the affected artefact, and block dependent design/plan acceptance. Receiving a
document, a reviewed suggestion, or an operator's free text is not automatically
approval of a new HLD, contract, policy or executable task.
