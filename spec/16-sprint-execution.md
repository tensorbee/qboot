# 16 — Project execution and evolving assurance

M11 scope extension explicitly approved on 5 November 2026. Applies to projects
created and managed by qboot. The existing design interviews, approvals, Sprint 0,
review loop and code-loop protections remain mandatory.

Documents, interview answers and volunteered information feed the guided project
knowledge process in `spec/17-project-knowledge.md`. Its provenance and approval
guards apply to designs, skills, guards and task context used by this workflow.

## Operating model

The operator plans a sprint, reviews its feature designs and questions, approves
the plan and runs it. qboot executes ready microtasks in dependency order, with
separate blind model calls for authoring, review and repair. Execution is serial
for the configured local model. Work resumes from durable state after interruption.
An unresolved design decision, failed mandatory guard or bounded repair escalation
stops dependent work and is visible in the app.

The reference workflow is decomposed into engine operations, not pasted into every
Qwen prompt. A task packet contains its exact contract, relevant approved design
excerpts, permitted files, applicable skill clauses, named tests and guard duties.
The default microtask targets one observable behaviour, at most 150 changed lines
and 6,000 input tokens, within the existing project/model hard limits. Oversized
packets must split or escalate; normative inputs are never silently truncated.

The precision must be produced by qboot itself. The operator supplies feature
intent, documents and answers; Qwen leads the plain-English interview with options,
a justified recommendation and free-text entry, then qboot generates and reviews
the LLD and task boundaries. Manually prepared helper cards do not demonstrate this
capability. If a frontier model must rewrite a generated task or repair its target
code during qualification, record a planning/execution failure rather than claiming
Qwen-only success. Frontier assistance may improve qboot and independently evaluate
results; it is not an undisclosed runtime dependency of the generated-project flow.

## Design and sprint lifecycle

1. Select approved backlog work and inspect the actual repository.
2. Produce reviewed feature LLD and dependency-ordered microtasks before code.
3. Consolidate unresolved questions. Proposed HLD or public-contract changes
   require normal design review and user approval before implementation.
4. Approve the exact plan and input hashes. Outside edits invalidate that approval.
5. For code, configuration and guard microtasks: executable checks, real
   red-first, blind contract review, freeze, implementation, focused verification
   and independent microscope review. For documentation and skill guidance:
   applicable guards plus citation, prose and meaning-preservation reviews.
   This distinction was explicitly chosen by the user on 5 November. A prose-only
   edit does not require an invented executable test. Security/workflow coverage
   and approval for changes to approved behaviour/policy remain mandatory.
6. Update the feature's living LLD and as-built evidence from accepted code and
   actual results. HLD records intent; LLD records current implemented reality.
7. Run the required sprint verification on settled inputs. Reuse evidence only
   while its exact source/checker/input hashes still match. A later relevant
   failure supersedes an earlier pass. Missing or skipped evidence is not green.
8. Run independent integration/sprint review with stable findings and bounded
   remediation, three passes by default. Review does not modify its own subject.
9. Close only with current passing evidence and no unresolved blocking findings.
   Write the completion record and select the next sprint. Do not commit, merge,
   tag or push as a side effect of planning, execution or closure.

## Feature LLD proposal boundary

`ProposeFeatureDesign` prepares bounded literal inputs for one exact approved
story: ACs, selected canonical requirement/assumption/question rows, recorded
approved documents, observed manifests/source/guidance and explicitly unclassified
assurance registries. Read quotas and the complete prompt budget refuse overflow;
normative inputs are never silently truncated. Repository text is observation,
not evidence that code works. Raw legacy question rows are not typed submissions.

The `feature_design` draft includes behaviour/AC mapping, interfaces, errors,
state/data, boundaries, dependency and assurance notes, test intentions, exact
source citations, proposed questions and upstream changes. Mandatory blind
faithfulness, gaps, interface consistency, testability and prose review follow
deterministic checks. These five whole-design calls use ordinary findings. Each
proposed question then receives a separate prose/question-assessment call, with its
original `/questions/N` pointer and all normative packet inputs. Only the candidate
projection narrows to that question. Retain every assessment, including passes,
bound to the complete candidate hash. Publication requires exactly one current
assessment per question; whole-design passes cannot substitute for missing units.
Custom prompts must retain the complete feature inputs in author, review and repair
calls, the candidate in review calls, and the candidate/failures/history in repair
calls.

Before completing each mandatory feature critic unit, require permitted evidence
kinds and literal source/candidate bindings. Retry invalid evidence within the
existing model-output limit, then stop as unreviewed if it remains invalid. This
operator-approved exception is defined in spec/15 §5.1. Valid negative critiques
remain negative, severities are preserved, and unrelated legacy reviews are unchanged.

Save the complete packet, candidate, bounded review ledger and blockers in one
immutable private `.qboot/features/STORY-NNN/proposals/<run>.json` record. Recheck
the original design, policy, workspace and metadata witnesses before calls and
saving; outside edits cannot become a fresh baseline. This writes no IDs, approved
backlog/design files, sprint plan or execution state. A reviewed draft may still
contain unanswered questions and proposed upstream changes. Neither its review
status nor this private record grants feature-plan approval or permission to code.

## Private task-plan review boundary

Feature task proposals use `feature-task-planner` with one complete source/design
slot, `feature-task-repairer` with complete original inputs, current candidate,
actual failures and earlier attempts, and `feature-task-reviewer` with the engine-bound
`feature_task_findings` schema. Legacy `task-carder` use is unchanged. The task prose
lens reviews the implementer's task text; critic questions retain complete framing. All five mandatory blind lenses,
complete original inputs, exact candidate, severity, question framing and bounded
repair remain required. Only literal candidate excerpts or contradiction pairs are
offered. For a missing obligation, quote the relevant incomplete task text and the
required source clause as the contradiction pair, then explain the gap in claim.
A source-only quote cannot be admitted as an artifact excerpt.
No generated tests have executed, and an already cited ID cannot establish that
a clause is missing. The same stage-specific schema and literal-evidence admission
are required when reopening a retained task proposal; stored hashes cannot select
a different validator. Custom prompts retain the role, schema and mandatory inputs.
Every complete serialized task author, critic, repair and output-retry request,
including schema and history, must fit 6,000 estimated input tokens and the model's
hard limit. Oversized requests stop before sending; observed excess server usage
also refuses acceptance. Nothing is truncated. Model text omits only duplicate
engine source/approval indexes and carries original-corpus SHA plus each visible
source's exact hash and approved/observed basis. All normative text and domain rows
remain intact. Private task records use version 2, retaining full originals and the
exact model representation. Reopening compares both with the original held design
and requires the planner role on the first attempt and the task repairer on every
later attempt; rehashed substitutions cannot choose a new
baseline. Older private records do not gain authority through migration.
A draft pass still grants no plan approval or execution authority.

## Private feature-assurance proposal boundary

`ProposeFeatureAssurance` consumes the exact retained, reviewed feature design and
task versions. Its inputs include every planned task/path, complete original feature
sources, observed canonical skill text and guard declarations. Missing registries
and unknown classifications remain explicit. Planned writes are not production
scan subjects. Only duplicate engine approval/version indexes are omitted from the
model representation; visible source entries carry their exact hashes and bases.
All normative text and domain rows remain verbatim. The private record retains
both complete original inputs and the actual model representation.

The `feature_assurance` candidate classifies every planned surface, cites its
sources, selects literal observed skill clauses, describes guard duties, and raises
questions, policy proposals and missing assurance. Deterministic checks bind the
exact population, active traces, source hashes/bases/excerpts, selected clauses and
declared guard domains/traces. Security/workflow surfaces need guard duties;
unknown classification needs a complete operator question. These checks do not
establish the semantic correctness or applicability of a classification or guard.

Blind faithfulness, gaps, scope, testability and prose reviews are mandatory. Each
candidate question also receives its own complete option/prose assessment at its
original pointer. Dedicated assurance author, repair, whole-proposal review and
named-question review prompts preserve the same inputs and evidence admission.
Every complete serialized call, including schema and bounded output-retry context,
must fit 6,000 estimated input tokens; an oversized call stops without sending or
truncating normative inputs. A valid negative review retains its severity; invalid
evidence retries within the existing limit and then remains unreviewed.

Save an immutable private `.qboot/features/STORY-NNN/assurance-proposals/<run>.json`
record, with its bounded ledger and blockers, only while all original source and
policy witnesses remain current. Reopening an exact reviewed version replays its
mandatory critics and question assessments and checks private permissions, canonical
encoding, full inputs, parent versions and blockers. Neither a passing draft review
nor this reader grants skill/guard promotion, executable proof, plan approval or
permission to run code. Canonical question adoption, independent applicability and
fixture review, proof ownership and approved plan publication remain separate work.

The smaller private `feature_assurance_classification` stage accepts the same exact
retained design/task parents and complete source packet. Its output classifies every
planned task/path with citations, traces and framed questions; it proposes no skill
selection, guard duties, policy changes or coverage. The five mandatory lenses and
unchanged severity, evidence admission and 6,000-token complete-request cap apply.
A repeated candidate stops as a cycle before further critique. Reopening a reviewed
record must reject a claimed passing regrade of unchanged work.

Whole classification critics first validate their strict schema and requested
lens. If their remaining question/evidence checks fail, a separate
`assurance-critic-corrector` call may replace only one engine-selected invalid field. It
receives all original sources, the complete candidate, the exact current finding
and the selected field/value with all its failure reasons. Other unadmitted critic
findings remain protected in the engine. The reply supplies replacement, remove:true
or cannot_correct; the model cannot choose a path or batch. Each successful field
must resolve its failure without opening any previously valid field. Bind edits to original values; preserve evidence kind,
claims, severity and every protected field/finding. A conflicting fix may be
removed while its question remains unresolved. Re-run the entire original schema
and admission checks; applying an edit is not a passing review. A structured
`cannot_correct` refusal stops unreviewed, without retrying until a favourable
verdict or sending an unadmitted finding to the author.

The initial call and all field corrections share the existing configured output-attempt
and transport-backoff limits. Every complete request still enforces 6,000 tokens.
Retain the initial actual response and the separately logged field responses,
with distinct call IDs, fixed schemas, original source/packet/plan bindings and a
separately named derived logical hash. Reopening recomputes the exact failure
table and each intermediate logical result and checks all component identities and recorded shared
limits. Never present that derived value as one actual model response or regrade
an already admitted negative. Classification and nested question scopes require
their original frozen witnesses; unresolved operator findings stop the review.

For this smaller stage, each original question receives two blind calls: an option
projection using `question_projection`, then an independent prose/meaning review
using `feature_assurance_findings`. Both receive all original source text, the exact
question pointer and parent candidate hash; the prose critic sees the original
question, not the projection verdict or sibling candidate fields. The engine retains
both actual call identities and responses in one completed logical assessment. The
saved projection response is never replaced with a fabricated combined response.
Invalid outputs use existing bounded retries, then stop unreviewed; honest negative
projections and valid findings are admitted with their original severity. An
incomplete pair remains raw call evidence and cannot count as a completed assessment.

Save immutable private classification records under
`.qboot/features/STORY-NNN/assurance-classifications/<run>.json`. Exact reopening
replays the fixed stage schemas and both question components, checks distinct call
identities, current sources, canonical encoding and private permissions. Questions
remain unanswered. Full assurance composition, skill/guard applicability, promotion,
proof, plan approval and execution remain separate requirements. This stage grants
none of those authorities.

`PrepareFeatureAssuranceSurface` is an internal read-only inspection operation.
It resolves exact retained story/design/task/classification versions and selects
one existing task/path pair. Its packet preserves all original model sources, the
complete classification candidate, exact classification path/hash, the selected
row and an exact JSON pointer/value hash to the whole parent task in the unchanged
inputs, including its contract, paths, limits, behaviour, tests and dependencies. Model-selected trace IDs never replace that obligation population.
Missing registries and unresolved meanings stay explicit; preparation establishes
no skill/guard choice, coverage, promotion, proof, approval or execution authority.
No unfinished UI action is exposed.

Inspection requires no model and performs no publication recovery, identity
allocation, file write or permission repair, including in a writable window. Its
borrowed capability rechecks original witnesses rather than rebasing edited files.
Count repeated populations and the full JSON envelope against 256 KiB before
cloning. The packet estimate obeys lower requested budgets and a 6,000-token hard
cap. This is not complete serialized model-request qualification; every eventual
author/reviewer/correction call must still enforce its own complete request limit.

## Skills and technology/domain context

Use one canonical project skill registry, with small independently selectable
skill documents. Select technology guidance from the actual project manifests and
approved architecture, and domain guidance from approved requirements. Do not
import AML-specific policies into unrelated projects.

Skills may evolve alongside features. Proposals pass schema/path/trace checks and
blind review. Changes that alter approved behaviour or policy need the operator's
decision. Context assembly selects only applicable clauses and records their
hashes. Generated external-agent adapters are views of canonical skills; their
drift is checked. No second backlog or sprint tracker is introduced.

Documentation and user-facing text also select the prose/terminology skill and
review lens from spec/17. Readability improvements preserve normative meaning,
source citations and approval status; they cannot bypass design approval.

## Deterministic guard lifecycle

Security and workflow changes must have applicable mandatory guards before task
or sprint completion. Guard duties come from approved design, changed production
surfaces and the project registry, not solely the implementation's declarations.
Unknown classification is unresolved, not permission to omit a guard.

Each guard records its purpose, requirement IDs, subjects, command, self-test,
positive/negative proof and trigger inputs. Scripts live under `scripts/`. A new
or changed guard is verified in isolation before promotion, including a negative
or single-check mutation case. A mandatory scan with no subjects, a parser that
cannot classify its input, a missing executable or an unexecuted required check
fails closed. Passing a guard's own self-test alone does not prove enforcement.

The engine derives the required population, runs the selected commands and stores
raw output, exit status, environment, checked subject paths/hashes and checker
hashes. It must distinguish pass, fail, not run and not applicable. Accepted guard
code and frozen tests cannot be weakened by an ordinary implementation repair.
Guard updates use a separate reviewed proposal; changed behaviour/policy returns
to the operator.

## Files and compatibility

Keep qboot's existing `sprints/sprint-0/` layout and use `sprints/sprint-N/` for
later plans, task cards, LLD and execution records. Durable state/evidence lives in
the project's `.qboot/` tree. Active task/plan records are canonical files, with
read-only compatibility exports such as `SPRINT_PLAN.md` and `CURRENT_SPRINT.md`
when requested. Exported command/skill guidance describes the same guarded
operations; editing an export cannot authorise a transition.

## Acceptance for the extension

- A mock project completes planning, plan approval, multiple small test-first
  tasks, microscope, verification, sprint review and close through typed Engine
  commands, then resumes correctly after reopening.
- A real local-Qwen qualification starts with feature intent and ordinary operator
  answers, produces its own reviewed LLD and precise tasks, then implements a whole
  feature through the guarded workflow. No manual task rewriting, target-code repair
  or frozen-test weakening is allowed. Independent contract-based acceptance checks
  assess the resulting feature; small-helper completion alone is insufficient.
- Oversized context, stale plan/input hashes, frozen-test edits, modified guard
  code, missing security/workflow coverage, zero-subject scans, failed mutations,
  skipped required checks and stale evidence prevent acceptance/closure.
- A guard added after initial project creation is discovered and executed.
- A new domain/technology skill is proposed, reviewed and selected only where
  relevant; policy-changing proposals wait for the operator.
- HLD changes require approval; LLD/as-built records match accepted results.
- Sprint closure changes no Git refs and invokes no remote operation.
- UI, keyboard, accessibility, bindings and all existing M11 regressions pass.
- The real-model pilot and release/platform evidence are renewed for the expanded
  implementation. Earlier M11 packages/CI remain checkpoint evidence only.

`ProposeFeatureSkillApplicability` is an internal single-skill producer. Resolve the
exact retained classification and one existing task/path, then select one observed
skill by its original registry identity. Unanswered classification questions or
missing guidance refuse this route. The immutable private record retains the whole
surface packet, classification path/hash, whole-task pointer/hash and exact observed
skill pointer/value hash. These are engine witnesses, not execution permission.

Its v2 model view contains every unchanged original normative feature/registry
input, the complete selected classification row and the selected skill ID. All
contract, task behaviour, paths, limits, tests, dependencies and observed skill text
remain. Opaque publication/witness tokens and unrelated derived classification rows
remain engine-held; they are not repeated on every model request. Equality checks
bind this view to its complete original sources. No normative material is summarized,
truncated or normalized. Every complete serialized request, including native schema
and retry material, keeps the 6000-token hard limit; exhaustion stops unreviewed.

Use `feature_skill_applicability` for the author/repairer and literal-only
`feature_skill_findings` for five independent blind lenses. The latter retains all
original assurance-review constraints except the missing-ID and unexecuted-check
alternatives, which this stage does not permit. Enforce each requested lens and its
instructions in the engine even with custom prompts. Distinct literal clauses must
come from the exact selected skill/hash; semantic reviews check their completeness,
qualifications and relevance. Applicable requires clauses and no question; not
applicable requires neither; uncertain requires one fully framed question and no
selected clauses. Recommendations remain unanswered, with free-text entry available.

Each question uses separate original-question projection and prose/meaning calls.
The skill prose reviewer role is allowed only for this new parent kind; existing
classification protocols remain unchanged. Preserve actual responses, call identities,
severity and source bindings. Invalid evidence uses bounded retries, then stops
unreviewed; unanswered owner findings stop without inferring policy. These new
critics do not silently inherit classification-only field-correction authority.

Write canonical private records with mode 0600 under
`.qboot/features/STORY-NNN/skill-applicability/<pair-hash>/<skill-id>/<run>.json`.
Exact reopening checks sources, view equality, producer identities, final mandatory
critic/question components, encoding and permissions. All such drafts retain blockers
for complete applicability/composition, guard duties, fixture meaning, promotion,
proof and exact plan approval. An uncertain choice also retains its owner-decision
blocker. No task IDs, approved artifacts, registries or code-execution authority are
created by this stage. Complete historical review replay remains a prerequisite
before later execution/closure relies on those audit histories.

The approved correctness-admission extension requires four independent meaning
verdicts for /applicability, /clauses, /reason and /citations before a skill proposal
is usable. Bind each actual response to the complete original candidate, field,
source inputs, fixed schema and distinct actual call identity. Supported and
unsupported verdicts need exact versioned source citations; uncertain may explicitly
lack support. Check citations against the original approved/observed sources.
Unsupported creates repair issues within existing limits, without rescaling critic
severity. Uncertainty stops as meaning_uncertain, never a guessed policy answer.
Passing wording preferences remain advisory; all ordinary blind reviews still run.
Version-2 private records require all four supported components. Retain original
candidate snapshots separately from actual responses and replay historical meaning
components when present; do not represent those snapshots as new model outputs.
Old records without the gate cannot be silently upgraded into usable decisions.
This adds no code, promotion, plan or execution authority and changes no legacy
artifact-kind review thresholds. Apply the same principle when guard applicability
production is implemented; no placeholder guard producer is introduced here.

## Engine metadata in bounded assurance views

The classification-only v3 assurance model view retains every source text, citation identity, design,
task, guard definition and observed byte/mode population. Full originals remain
in the held capability and private proposal, bound by their exact source versions
and canonical record/input checks. The combined original-input digest is checked
before omission from the model wire; it is engine bookkeeping, not a source citation.
Opaque producer publication handles and duplicate engine scope/protocol captions
stay engine-held. Redundant missing-registry lists are omitted only when they
match the explicit registry-row presence states. Fixed planned-write/unclassified
annotations and registry warning captions may be omitted; declarations, paths,
new-file facts and all domain values remain. Guard proof is encoded as
not_established, never as a passing result. Canonical question provenance stays
when question rows exist. Unknown annotations or inconsistent presence refuse
instead of disappearing. Reopening reconstructs the exact view from originals.
The older complete-assurance producer retains its original model view.
Consolidated whole-classification fixed guidance retains the original domain meanings,
severity, literal evidence, framed unanswered owner questions and every required
lens, including with custom prompts. No review threshold changes.

PrepareFeatureGuardInputs is an internal read-only inspection, not applicability.
Resolve exact retained story/design/task/classification parents, one task/path and
one existing observed guard. Preserve the full surface packet and whole-task
obligations; add a guard pointer, complete row hash and separately named canonical
definition hash. No definition hash is a checker-file hash or proof. Count the full
borrowed envelope before cloning, preserving the 256 KiB and 6,000-token limits
and lower requested limits. Missing IDs, stale bytes/modes or over-budget inputs
refuse. Read-only and writable inspection never recovers, reloads state, allocates
IDs, repairs modes, writes files or calls a model. A known catalogue cannot be
silently replaced with legacy authority. No unfinished UI action is exposed.
Guard applicability author/review, fixture meaning, promotion, proof and complete
assurance composition remain separate requirements.


## Lossless bounded critic correction views

Version-6 compound critic records bind the actual compact model packet alongside
the complete original response, full private field view, plan and original source
witnesses. The original field-view API remains complete. Model projection checks
the original response hash, exact own envelope keys/caption and equality of the
selected value with its canonical pointer inside the complete finding. It may omit
the duplicate selected value and the exact own descriptive caption. For recognized
evidence errors only, it may omit the exact repeated retry-instruction suffix;
mandatory system guidance retains those instructions. Every error fact, path,
action, complete finding, candidate and original source remains unchanged. Unknown
error text stays intact; unknown shapes/captions or mismatched pointers refuse.
Replay reconstructs the same projection and original plan rather than upgrading
old records. No claim, severity, evidence kind, owner answer, retry allowance or
6,000-token complete-request bound changes. Oversized requests still stop before
HTTP. This projection grants no new correction, promotion or execution authority.


Classification missing-ID evidence uses the same active requirement vocabulary as
the author precheck. Acceptance criteria remain active source facts and can be
quoted, but they cannot become missing requirement traces or an owner choice to
change the fixed schema. Bind this narrower in-scope set on production and replay;
keep global active IDs and all source text intact. Named question units retain
independent empty missing-ID scope. Preserve every critic's original severity,
claims and bounded correction rules. Gaps guidance makes this fixed schema boundary
explicit; operator questions still require real unresolved owner decisions.


For a selected missing-ID evidence field, the actual correction packet also shows
eligible_ids: the complete sorted intersection of active and in-scope IDs minus
all IDs already cited by the candidate. Empty is explicit. The model must use one
of those IDs or return cannot_correct; these are existing evidence constraints,
not owner decisions or a new power to change a claim. Preserve complete sources,
candidate, finding and every other field. Other evidence kinds and selected fields
retain their base packet exactly. Hash/replay bind the actual constrained packet;
never overwrite an occupied engine metadata namespace. Original attempt/transport
allowances and complete 6,000-token request checks still apply.


### Per-call generation views for already-inadmissible evidence forms

The model client may select a registered, typed schema view for a single bounded
call. `ClassificationLiteral` belongs only to `feature_assurance_findings` and
retains its constraints while allowing excerpt/contradiction evidence.
`CriticRefusal` belongs only to `feature_critic_correction` and retains the original
`cannot_correct` string constraints. Reject incompatible pairs or missing view
schemas before HTTP. Native transport sends the view schema; prompt-only transport
shows it. Each attempt logs the exact wire request, and optional `schema_view` in
the call log defaults to absent for older records.

The canonical request schema, semantic validator, roles, source material, lower
configured input limits, output attempts and transport retries remain authoritative.
A generation view cannot admit a response rejected by those checks. A server that
ignores the view follows the same canonical validation and bounded repair path.
Views are local to one call and must not affect later calls.

A classification critic receives the literal view only when the exact set of
active, in-scope, uncited requirement IDs is empty and there are no current failing
checks. Otherwise all original evidence alternatives remain available. A selected
missing-ID evidence correction receives the refusal view only when its exact
`eligible_ids` array is empty. The engine still makes a real model call; it must not
manufacture a refusal. A grammar-constrained refusal is not independent discovery,
a passing review, approval, guard proof or execution authority.


### Mechanical guard applicability proposal contract

For one existing borrowed guard focus, a guard relevance candidate identifies the
exact selected guard_id and its canonical definition_sha256. This definition hash
is distinct from registry-file or checker-file hashes. Candidate fields are only
identity, applicability, traces, reason, citations and questions; proof, coverage,
promotion, approval and execution fields are forbidden. The captured original
sources and selected guard remain immutable; freshness checks are separate and
mandatory before any later model call or publication.

Applicable requires nonempty distinct active requirement traces declared by this
exact guard, with no question. Not applicable requires no selected traces or
question. Uncertain requires no selected traces and exactly one complete operator
question with useful options, an exact proposed recommendation and its reason;
free-text answers remain available and no answer is chosen. The reason must contain
non-whitespace text. Citations use exact visible source versions, approved/observed
bases and literal quotations. Unknown identities, substituted definition/checker
hashes, inactive/undeclared traces and malformed questions fail admission.

A mechanical check against captured inputs is not a reviewed applicability result.
It grants no skill/guard selection, mandatory-duty waiver, coverage, fixture
meaning, executable proof, promotion, plan approval or execution. Independent
meaning/review, complete obligation composition and original-source freshness
remain required by the surrounding workflow.


### Private guard applicability producer

`ProposeFeatureGuardApplicability` resolves an exact reviewed classification and
one existing task/path, then borrows the original guard focus. Its bounded v1 model
view retains all original normative inputs, the complete selected classification,
guard identity and canonical definition hash. Full engine witnesses remain in the
private record; no source text, guard definition, whole task or question is clipped.
Every complete actor, retry, question and meaning request keeps the 6,000-token cap
or the lower configured limit. An oversized retry stops before HTTP as unreviewed.

Use fixed guard author/repairer roles with `feature_guard_applicability`, five blind
guard reviewers with literal-only `feature_guard_findings`, and four independent
`feature_guard_meaning_refs` verdicts for /applicability, /traces, /reason
and /citations. The engine selects this protocol; saved data cannot select the
legacy skill validator, schema, fields or rules. Skill retains its existing protocol
and wording. Custom prompts must keep each stage's roles, schemas and mandatory
instructions. Invalid evidence consumes existing bounded retries, then stops
unreviewed; uncertainty never becomes an inferred operator answer.

An uncertain proposal receives separate exact-question option projection and blind
prose calls. Its guard-only projection guide may consolidate duplicate engine
instructions while retaining every projection rule and the complete original
question, options and inputs. A recommendation is not an answer. All owner decisions
retain their blockers and allow free-text entry through the canonical conversation.

Store canonical mode-0600 records under
`.qboot/features/STORY-NNN/guard-applicability/<pair-hash>/<guard-id>/<run>.json`.
Reopening checks exact original sources and modes, classification identity, model
view, stage identities, mandatory final critics/questions/meanings and distinct
call identities. Outside source changes during author, critic or meaning review
prevent publication. The operation changes no approved artefact, ID counter,
registry, plan or code. These private drafts confer no coverage, fixture meaning,
promotion, duty waiver, approval or execution authority. Complete independent
obligation composition and actual-call/historical audit authentication remain
required before execution or sprint closure can rely on them.


### Guard-only meaning source frames

Guard meaning review uses a separate fixed source view; author, repairer, ordinary
critics and question actors keep their original complete views. A checked renderer
retains every original packet value and source text, separates parsed guard
observations from literal source blocks, and includes the original approved story and actual observed skill text.
Source rows preserve their exact identities, hashes and approved/observed bases.
Only known duplicate engine protocol labels may be omitted and reconstructed by
this version. Unknown citable shapes, reserved-reference collisions, mismatched
source versions and oversized complete views refuse admission, never truncate.
Length-delimited UTF-8 blocks preserve CRLF, Unicode and delimiter-looking content.
The frame's text rule applies inside its frame; separately declared original input
slots retain their meaning and freshness checks. Keep every complete native request,
including schema and retry material, within 6,000 tokens or its lower effective cap.

The engine fixes Guard's meaning inputs and v9/scope-comparison-v1/source-ids-v3/evidence-support-v2 rule. Skill retains
its legacy inputs, schema, fields, rule and criteria. Guard applicability status is
assessed independently: a defective reason or citation does not make an otherwise
relevant guard irrelevant. Candidate assertions are not original source facts.
Version-9 guard private records retain and reconstruct the exact actual meaning
inputs as well as the full original packet. Earlier records, altered source views
and old meaning rules cannot silently become usable current decisions. This view
adds no source approval, guard coverage, fixture meaning, promotion, execution or
actual-call/historical receipt authentication.

Guard meaning responses select at most four distinct individual original source
block IDs as integers. Legacy range objects are refused, never expanded or repaired. The response cannot supply citation paths, hashes, bases or quotations.
The engine partitions full original text into ordered paragraphs (splitting long
paragraphs into spans of at most 600 Unicode characters without dropping bytes),
and derives exact citation identity and literal text from the checked current
corpus. Every original byte remains present. Each selected block has exactly one
file identity; it cannot include an intervening block or cross a file boundary.
Reject unknown, duplicate, noninteger, legacy-range and empty-only selections. Supported/unsupported requires an
admitted source reference; uncertainty may have none and remains a blocker.
Retain raw model JSON separately from derived source evidence; reconstruct both
on reopening. A literal span's existence does not establish semantic support:
independent field meaning review and all existing guard gates remain required.

The separately identified approved story is original source text, not parsed packet
metadata. Bind its full text to its approved path/hash before framing; make every
story span selectable and retain its exact original identity on reconstruction.
Derived citations keep the existing 512-character path and 600-character quote
bounds. Earlier v3 source-reference records cannot silently acquire these sources.

Guard meanings display the engine-selected field and exact proposed value, with
every other original candidate field retained separately. Reconstructing the
selected field with the remaining fields must yield the complete original JSON
value, including unknown metadata, Unicode, nulls and unmodified factual claims.
The engine chooses this view; saved data cannot select a presentation protocol.
Supported means the proposed value is justified, not that the guard is relevant:
a matching scope supports `applicable` but contradicts `not_applicable`. Defective
reason/citation/proof claims do not make clear scope uncertain. Genuine unresolved
scope questions remain unanswered. Skill keeps its original candidate view.
Version-4 records cannot silently gain this changed question interpretation.

Guard applicability now uses a separate fixed scope assessor. It returns only the
actual assessed scope (applicable/not_applicable/uncertain), explanation and source
references, never a supported/unsupported verdict. Retain its actual response
unchanged. The engine compares the proposed enum with the assessment: equal values
support; a mismatch with known scope is unsupported; uncertain assessed scope
against a known proposal stops uncertain. A faithfully uncertain proposal keeps
its reviewed owner question and blocker, never an inferred answer. Store the
derived ruling separately and reconstruct it on reopening. Old v5 records cannot
inherit this interpretation. Other fields retain independent meaning reviews;
Skill retains its original protocol. This adds no execution or proof authority.

Version-6 guard records cannot silently gain individual-ID interpretation. Raw
model outputs and failed range trials remain unchanged historical evidence.


### Independent Guard evidence support

A supported/unsupported primary Guard meaning or known scope comparison requires a
separate fixed assurance-guard-evidence-reviewer call. Give it every original source
and parsed observation, the whole original candidate with the selected value visible,
and the exact actual primary assessment. It checks whether the primary selected
quotations, read in full original context, justify all factual clauses and the judgment.
An unrelated literal quotation cannot support a clean assessment, and alternative
citations supplied by the support reviewer cannot repair inadequate primary evidence.
For applicability it checks support for actual assessed_scope independently of the
proposed enum; the engine retains responsibility for that comparison. Parsed engine
observations are not original-file quotations. Proof not established does not establish
nonexecution. Preserve qualifiers, negation, numbers, conditions and source authority.

Use the closed feature_guard_evidence_support schema for field, judgment and
source references only. The Engine supplies fixed plain-English wording for that
judgment; auxiliary model prose and model-supplied derived explanations are forbidden.
This prevents an extra factual claim being introduced while describing the evidence. The Engine derives reviewedClaim from the exact complete original
primary explanation, separately from the actual model response. Do not ask Qwen to
copy known claim text; forbid model-supplied claim_quote or derived-value replacements.
Mechanically check the derived claim, field, original source IDs, call identity and
complete native request before admission. Enforce the existing
6,000-token or lower cap with schema/retry context, preserving all mandatory inputs;
oversized checks stop before HTTP, without truncation or an unrestricted fallback.
Every auxiliary call keeps its own original bounded output/transport limits. A valid
inconvenient judgment cannot be repeatedly sampled until it changes.

Retain actual primary and support JSON/call identities separately, binding the exact
candidate, primary response/call, full input/source versions, schemas and fixed rules.
Derive original-file evidence separately and reconstruct all bindings on reopening.
Call identities must be distinct across historical/current author, critic, question,
primary and support records. Freshness checks surround every auxiliary model boundary.
Version-7 records without this mandatory gate cannot silently become current decisions.
A primary uncertain result that already stops needs no redundant auxiliary call;
faithfully equal uncertain enums yielding supported comparison still require support
and retain their owner question/blocker. Unsupported/uncertain support leaves the
meaning unreviewed and stops; it does not rewrite the primary, assert a candidate
fact is false, or start a candidate repair based on unadmitted evidence. No evidence-only
compound correction protocol is enabled by this change. Skill's original protocol,
all five mandatory blind critics, owner-question reviews and severity rules remain.
This gate grants no source approval, coverage, fixture meaning, promotion, proof,
plan approval or execution authority.


Guard primary explanations must be complete, not clipped by
schema output bounds. Before admission and during replay, reject missing final
sentence punctuation, trailing ellipses and unclosed inline code. This is a narrow
obvious-clipping guard, not a general grammar or meaning proof. It does not rewrite
source quotations or claim echoes, alter numbers/negation, or change legacy Skill
review rules. Fixed auxiliary wording describes only its verdict; the complete
original primary claim remains separate and must still receive semantic support.
Invalid explanations consume the existing call's bounded output/transport limits;
retry or budget exhaustion stops unreviewed without editing actual model output.

Version-8 model-echo records cannot silently gain the Engine-derived claim protocol.
Reconstruct reviewedClaim from the bound primary on reopening, never from saved or
model-chosen text. Keep actual primary/support responses unchanged and separate from
that derived field. This removes a copying task, not the complete-claim support duty.

Version-9 free-form support records cannot become current decisions. Current
version-10 records retain the actual three-field auxiliary response without adding
Engine prose to responseJson. Reopening reconstructs the fixed rule and all original
claim/source/call bindings. No primary explanation or source text is rewritten.

### Complete applicability population inspection

`PrepareFeatureApplicabilityPopulation` is an internal read-only inspection of the
exact reviewed classification and its retained design/task parents. Derive every
surface from the original Engine planned-write population, then pair it with every
observed canonical skill and guard. A model-selected ordering, trace subset, domain
or declared subject list cannot omit a required pair. Unknown classifications and
proposed questions remain explicit and unanswered; missing and empty registries
remain distinct. No readiness, coverage or exemption follows from an empty grid.

Each metadata row binds the whole original task, exact classification row and full
observed registry entry using JSON pointers and value hashes against the exact
private classification path/hash. Original normative data stays in that retained
record and its borrowed capability; this inspection view is not a model context.
Later per-unit author/reviewer calls must still use their complete original source
packets and enforce their own complete native request limits.

The structural enumerator uses checked counts and refuses more than 4,096 units or
a lower caller limit before allocation; it never truncates. A zero population
returns immediately without iterating huge empty counts. Metadata serialization
streams rows through the existing 256 KiB byte preflight before creating owned JSON.
Existing per-unit 6,000-token packet and native request limits remain unchanged.
Inspection allocates no canonical identities, invokes no model, performs no recovery,
permission repair or file write, and rechecks parent freshness before return in both
writable and read-only windows. Passing population inspection grants no applicability,
fixture meaning, duty coverage, promotion, proof, plan approval or execution.
