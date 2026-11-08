# Remaining Qwen and knowledge qualification

This is a development checklist for the approved expanded M11, not delivered
functionality or a replacement for its acceptance criteria.

Karpathy's reference separates retained sources, a derived linked wiki and its
maintenance rules, with ingestion, questions and health checks contributing to a
persistent index and history. qboot's additional requirement is an explicit
approval boundary before derived knowledge changes product behaviour.
[Reference: LLM Wiki](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f).

For qboot, connect each retained source unit to a cited draft claim, its resulting
question/decision, an approved canonical clause, the feature LLD and the exact task
which uses it. Keep those links in recorded state and render the wiki index/log
from that state. A new source must not create a parallel requirements tracker or
silently change an approved clause. The authority rules come from spec/16 and
spec/17; the reference's permissive editing model does not supersede them.

The next small implementation units need concrete input/output and refusal tests:

1. One typed volunteered input or answer is durably linked to the displayed
   question/version and original wording. A stale displayed version refuses;
   another source's answer cannot be substituted.
2. One supported source produces a cited draft change to the correct canonical
   artefact. An unsupported scan/audio item stays extraction-needed. A source
   statement and an inference have different types/statuses.
3. One ambiguous passage produces a Qwen-authored plain-English question with
   options, a justified recommendation and free-text entry. The exact source unit
   and affected clause are retained. The suggested answer is not submitted.
4. One accepted answer resolves the existing question and updates the proposed
   change, without rewriting its source or approving upstream behaviour. Outside
   source edits invalidate dependent drafts rather than changing citation meaning.
5. One approved canonical change updates the linked wiki explanation/index/log.
   A smoother rewrite which changes a number, permission or contract must fail
   meaning review. Approved intent remains distinct from implemented observations.
6. One feature intent reaches Qwen-generated LLD and precise task boundaries.
   Every required source/skill/guard clause must fit the complete per-role call;
   schema and corrective-retry framing count toward the 6,000-input-token bound.
7. Multiple generated tasks execute serially through a qualified runtime, with
   explicit approval of the exact plan and separate service/dependency setup.
   Actual dependency outputs advance only through accepted recorded writes.
8. Real red-first compiles the generated tests against the declared stub and
   demonstrates each named test failing from unimplemented behaviour. Compile,
   missing-tool, skipped-test or unrelated infrastructure errors cannot substitute
   for that evidence. Blind tests-to-contract review precedes freezing; executable
   counterexamples challenge the later implementation.
9. Independent acceptance uses the approved contract/intent, not the generated
   implementation as its oracle. Record malformed inputs, boundary values, state
   transitions and declared failure modes. Guards and frozen tests stay immutable
   under ordinary repair.
10. Reopening restores the exact phase, bounded attempt history and evidence;
    closure requires current verification, microscope/integration review and
    as-built records. Closing changes no Git refs and calls no remote service.

The real-model qualification must begin with ordinary feature intent, documents
and operator answers. Qwen generates its own questions, LLD, tasks, tests and code.
Do not substitute a developer-authored card set or quietly repair target code.
Frontier work on qboot itself and independent acceptance oracles remains separate
and disclosed. A repaired target/card by the frontier evaluator is a failure of
that Qwen-only run, not an accepted helper. Capture actual model identity/weight
and runtime evidence, every serialized request and measured input usage, exact
source snapshots, deadlines/cancellations and independent results.

The current accepted helper count is six. The prior synthetic arithmetic design
trial is neither an operator interview nor whole-feature implementation evidence.
The original SMTP pilot stays stopped until the smaller-task workflow is ready
and its restart is revisited. Current production generation/typed activation stays
off; private proposals, finite guard trials and unverified audit archives cannot
turn it on. M11 remains open.
