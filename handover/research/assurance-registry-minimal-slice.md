# Canonical assurance registry: smallest executable feature slice

Implementation research, 6 November 2026. This is a proposed design, not a claim
that the registry or feature workflow exists. No model calls, builds or tests
were run. Read alongside `assurance-registry-design.md` and
`spec16-feature-microtasks-next.md`; requirements remain specs 16 and 17.

The immediate target is one approved feature LLD and two dependent microtasks in
`sprints/sprint-1/`, using the existing review and execution protections. Implement
the registry before claiming that this fixture demonstrates spec 16. Keep one
canonical task/sprint population.

## Existing seams and missing authority

- `execution::DesignInputs::capture` already witnesses both registry TOML files,
  `scripts/check.sh`, policy implementation, schemas, prompts and review lenses.
  It does not parse registry entries, witness their dependency closure, or prove
  promotion. `StageInputs` witnesses ordinary source paths/content/executable bits;
  `.qboot/` is excluded, so registry/receipt inputs need explicit metadata capture.
- `execution::{TaskInputs,plan_inputs,require_current}` and
  `conduct::publication::publish_code` still resolve Sprint 0. Generalize through
  the proposed accepted-plan capability before using these paths for a feature.
  Never obtain a new baseline by capturing today's arbitrary tree on resume.
- `review::Spec::{precheck,verify,critique}` and `review::run` already enforce
  deterministic checks before blind review. `sprint0::proposal::{Envelope,load,
  approval}` demonstrates verified proposal/review separation, exact preview,
  separate operator approval and predecessor binding. Reuse that pattern rather
  than interpreting an `accepted` field from author output.
- `runner::Workspace::create_current` provides isolated current-tree checks,
  including accepted uncommitted changes and deletions. `runner::process::run`
  provides limits/cancellation/cleaned environment, but invokes `sh -c`. Add a
  typed argv entry point sharing its process lifecycle; a registry should not
  generate shell strings. Its retained output is line-normalized/ANSI-stripped,
  so it is not yet the exact raw output evidence required by spec 16.
- Source receipts, extraction anchors and `Ledger::source_authority` supply
  provenance. They do not prove claim support or policy approval. Registry
  proposals must retain cited source versions and pass support review, then bind
  accepted requirement/design hashes separately.

## Closed version-1 formats

Add `assurance.rs` with small `registry`, `obligations`, `proof`, `execution` and
`proposal` modules. Every serialized struct denies unknown fields; all enums are
closed; all loaders reject versions other than 1, duplicate IDs/paths, invalid
digests, missing references, symlinks, special files and exceeded finite budgets.
Use sorted maps/sets and one canonical serialization for hashes. Admission limits
must have explicit constants, not implicit allocation limits.

The canonical files remain `.qboot/skills/registry.toml` and
`.qboot/guards/registry.toml`. No registry field means accepted, waived, optional
or mandatory. Model output is a proposal; authority comes from verified receipts.

| Type | Required fields / closed forms |
|---|---|
| `SkillRegistryV1` | `version`, `skills: Vec<Skill>` |
| `Skill` | stable `id`, `purpose`, `basis: Vec<ApprovedRef>`, `applies: SkillSelector`, `clauses: Vec<Clause>` |
| `Clause` | stable `id`, `path` under `docs/skills/`; each path is a complete, small normative Markdown document, avoiding a new section parser |
| `SkillSelector` | approved surface IDs, typed task kinds (`code`, `configuration`, `guard`, `documentation`, `skill`), technology/domain IDs; explicit documented conjunction/disjunction semantics |
| `ApprovedRef` | requirement/AC/design ID, canonical artefact path and exact accepted hash; an uploaded source citation alone cannot fill this role |
| `GuardRegistryV1` | `version`, `surfaces`, `properties`, `guards` |
| `Surface` | stable `id`, approved `basis`, bounded selector (`exact_paths` or segment-aware `subtree`), supported subject format; prefix overlap unions duties rather than selecting a weaker winner |
| `Property` | stable `id`, `purpose`, class (`security`, `workflow`, `functional`, `prose`), approved `basis`, surface IDs, required population mode (`whole_surface` or explicitly approved `changed_subjects`) |
| `Guard` | stable `id`, property IDs, `invocation`, explicit dependency paths, supported formats, positive fixture IDs, negative fixture IDs |
| `Invocation` | interpreter enum (`python3`, `posix_sh`), script path under `scripts/`, literal argv, finite timeout/output limits; engine supplies immutable manifest/result locations as separate argv values |
| `Fixture` | stable `id`, subject fixture paths/hashes, expected exact property ID and subject; negative fixtures require a semantic violation, not an arbitrary failing exit |

The smallest fixture can support Rust production files plus Python/shell guards;
unknown technologies remain blocked rather than getting a permissive generic
parser. Prefer Python guards with standard-library-only imports for this slice.
Retain existing scripts: adapt their machine-readable interface rather than
replicating their checks in a new framework. Shell syntax, pipes or redirections
belong inside the reviewed script, not a model-produced invocation field.

Script dependency declarations are necessary but not sufficient. Restrict the
initial guard ABI to a reviewed dependency directory/closure and standard library;
capture that complete tree, selected interpreter identity/version and invocation.
Reject unsupported dynamic imports, dependency discovery or undeclared project
execution. Existing unconstrained scripts may require review/adaptation before
promotion. A declaration of `dependencies=[]` must not magically prove isolation.
This is an execution contract, not an OS sandbox or network-isolation claim.

Keep source citations in proposal evidence using exact receipt/text-version/unit
and verbatim excerpt references. Verify them using the existing retained source
loaders. The accepted registry/body hashes, design refs and review ledger bind the
decision; do not create a parallel provenance store.

## Required duties come from outside the checker

`derive_obligations(accepted_plan, accepted_registry, candidate, expected_inputs)`
must not consume a guard's own applicability verdict or the task's claimed duties
as authority:

1. Resolve the approved LLD/requirements and approved surface/property mappings.
   Add engine-owned frozen-input, approval, publication, provenance and workflow
   checks unconditionally. Project declarations cannot remove engine checks.
2. Compare the entire candidate result with the exact plan/predecessor witness.
   Account for added, changed, deleted and executable-mode-changed files, including
   actual outputs missing from the task declaration. Outside permitted outputs
   fail admission. Git HEAD and the task's declared file list are insufficient.
3. Classify every changed subject against approved mappings. No mapping,
   unsupported format, malformed parser input or conflicting approved intent is
   an unresolved decision. A path named `helpers.rs` is not evidence of no security
   relevance. For the fixture, approve a deliberately broad whole-production
   surface and its security/workflow properties where fine mappings are absent.
4. Build obligations keyed by `(property_id, surface_id, subject_path)` with exact
   before/after content+mode tokens and a typed deletion marker. Whole-surface
   duties enumerate the current relevant population plus relevant deletions, not
   merely the outputs the implementation happens to name. New paths under an
   approved subtree are discovered on every run/resume.
5. Join accepted guards to those obligations. Missing guard, missing subject,
   unsupported deletion, zero-subject required population, or unmatched extra
   result subject blocks acceptance. A guard claiming `not_applicable` does not
   discharge an obligation. Overlapping mappings require all applicable duties.

Task packets may state expected duties for human review, but the engine compares
them with this independently derived manifest. They cannot weaken the manifest.
Registry changes affecting classifications or population are policy changes and
return to operator approval. A skill selected from Rust manifests must also match
approved architecture; disagreement blocks selection rather than inventing an
effective toolchain. Reuse `conduct/code/configuration.rs` literal manifest facts,
extending collection only as needed for the approved fixture's manifests.

## Proof, promotion and execution receipts

Use separate immutable, no-replace records under `.qboot/assurance/`, referenced
from existing review/execution records. These are evidence, not a second tracker.

- `RegistryProposalV1`: exact proposed registry/body/checker bytes and dependency
  closure, predecessor acceptance hash, design/source refs, reviewed input tokens,
  model review run/hash and rendered preview. Deterministic validation precedes
  blind review. A proposal never changes active policy.
- `GuardProofV1`: candidate checker/closure/invocation/tool hashes, fixture input
  manifest, independently selected negative-case identity, exact expected
  property/subject violation, positive and negative execution receipt hashes,
  review identity and engine policy hash. The positive must execute successfully;
  the negative must parse successfully and report that violation. Syntax errors,
  missing tools, timeout, crashes and malformed/truncated output are failed proof.
- `RegistryAcceptanceV1`: proposal hash, verified accepted review ledger hash,
  exact approved design hashes, complete dependency/body hash map, guard proof
  hashes, predecessor hash, and operator decision when behaviour/policy changes.
  Written only by the Engine publication path after all checks. Reload validates
  the whole chain; an `accepted=true` file or forged pointer confers no authority.
- `GuardExecutionV1`: accepted registry/proof hash, plan/task/stage and run ID,
  engine-derived obligation manifest hash and exact members, candidate and checker
  closure hashes, resolved interpreter/tool identity, argv, environment policy
  and relevant admitted values, workspace kind, timestamps, process ending/exit,
  exact bounded raw stdout/stderr hashes and result-record hash.

Use a closed `GuardResultV1 { version, manifest_hash, outcomes }` protocol.
Each outcome echoes an engine-issued obligation key with one of `pass`,
`violation { property_id, detail }`, `unknown { reason }`, or
`not_applicable { reason }`. Require exact population accounting, no duplicate or
foreign keys, and compatible process exit: e.g. exit 0 only for complete passes;
exit 1 only for valid semantic violations. Other exits/endings and incomplete
evidence are errors. `not_run` is engine-recorded, never a checker pass. A scope
with no independently derived obligation may be displayed as not applicable;
zero subjects for an existing required duty remains blocked.

Append attempts and identify their predecessor/run order through the execution
history; do not choose any historical pass by timestamp. The newest relevant
attempt supersedes an older pass, including fail, unknown, cancelled or not run.
Recompute exact keys/hashes before reuse and immediately before publication.
Retain raw bytes separately from the existing human-readable normalized digest;
crossing an output budget or read failure makes evidence incomplete.

Proof independence needs a real seam: fixture expectations/negative selection
come from the approved property contract and a separate reviewer/test-author
record, never merely the checker proposal's chosen successful case. The initial
deterministic mock fixture can supply a fixed independently authored positive and
negative pair. Live guard creation needs that same reviewed separation.

## Minimal Engine integration and tests

1. Add typed proposal/approval operations using the existing review loop and
   publication recovery pattern. Approval identifies exact run/hash; unknown
   versions or unverified proof block it. Keep security/workflow guards mandatory
   and disallow deterministic-failure override. Registry/body/checker changes use
   this separate path, not ordinary implementation repair.
2. Add `assurance::load_accepted` to the feature execution fingerprint used by
   `DesignInputs::capture`. Hash parsed canonical
   registries, accepted receipt/predecessor chain, selected bodies, complete checker
   closure and proof/policy identities. Store finite raw metadata tokens separately
   for publication guards. Do not include mutable run-output directories in the
   stable design hash. A newly added, unaccepted registry or dependency fails closed.
   Preserve explicit legacy Sprint 0 compatibility: absent registries cannot
   silently acquire assurance, and the new feature-plan resolver requires a fully
   accepted version-1 registry. Bootstrap a registry in an isolated proposal from
   the existing approved design, then install it only after review/proof/approval;
   do not write an unaccepted candidate into the active registry before review.
   A registry acceptance changes policy and therefore requires a new feature-plan
   approval; it cannot advance or silently rebase an already frozen plan.
3. Feature LLD/plan envelopes bind that fingerprint and selected clause hashes.
   Deliver complete selected clauses, property duties and exact interface facts
   literally in priority-1, nontruncatable role-specific packet inputs for author,
   repairer and blind reviewer/auditor. Reuse the mandatory slot mechanism from
   `configuration::require_inputs`; charge actual rendered messages to the budget.
4. At test/config/guard verification, guard promotion and implementation review,
   use scratch workspaces with exact expected baseline plus candidate. Derive
   obligations there, execute accepted guards and attach receipt hashes to the
   existing review ledger. Add assurance checks before critique and repeat current
   witness validation before `publish_code`. Accepted checker/proof dependencies
   become frozen inputs, so a repair cannot weaken them.
5. Generalize through the accepted-plan capability from the feature note. After
   task 1, advance only recorded accepted outputs; reopen, reload registries and
   receipts, run dependent task 2, then derive final settled verification duties.
   As-built evidence references actual receipts; it must not rewrite approved
   design intent or imply sprint closure before review/closure is implemented.

Focused deterministic tests should prove: closed parsing and duplicate rejection;
exact approved clause selection and omitted/oversized mandatory packet failure;
unmapped/mode-only/added/deleted actual outputs; broad approved population
enumeration independent of task declarations; security/workflow omission;
zero/unknown/not-run/not-applicable/foreign/duplicate result subjects; positive
proof plus real expected negative violation; crash masquerading as negative;
changed indirect checker dependency; forged acceptance/pointer/proof; registry
addition discovered after reopen; latest failed evidence superseding pass;
outside edits during checking/publication; frozen guard weakening by repair;
two dependent feature tasks with backlog bytes and Git refs unchanged.

The AML mechanisms already studied remain useful evidence: independent duties
(`state_machine_evidence_check.py`), complete classification and stale disposition
accounting (`guard_sweep.py`), and accepted-source adapter drift checking
(`sync_agent_skills.py`). Their exact inspected hashes are in
`reference-assurance-manifest.json`. This slice transfers those principles and
existing project scripts, not AML policies or arbitrary shell-command parsing.
