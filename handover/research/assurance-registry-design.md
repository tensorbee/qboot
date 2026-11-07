# Registry implementation notes

Read-only research on 5 November 2026. These are implementation proposals for
the approved requirements in specs 16/17, not implemented product behaviour.
The reference repository was not modified and its scripts were not run.
Exact inspected script hashes, repository HEAD and capture time are recorded in
`reference-assurance-manifest.json` beside this note.

## Canonical authority

Keep one canonical skill inventory and one guard inventory. The current
execution witness reserves `.qboot/skills/registry.toml` and
`.qboot/guards/registry.toml`; it hashes their bytes but does not yet interpret
them or establish reviewed acceptance. Skill bodies can live in `docs/skills/`
and executable checkers/fixtures under `scripts/`. Human-readable views and
optional external-agent adapters are generated from these inventories. Do not
create a second task or sprint tracker.

Accept registry changes through normal model review and policy approval. Store
acceptance receipts separately from proposed entries. A proposed `accepted=true`
or `mandatory=false` must never confer authority. Deny unknown schema versions
and unknown fields. Bind receipts to registry/body/checker dependency hashes,
approved design and the exact selected subject population. A source document
that describes a command does not authorize executing it.

Skills need stable IDs, bodies with selectable clauses, technology/domain/task
selectors and references to approved requirements or design. Select technology
from actual manifests and approved architecture; discrepancies need resolution.
Load complete relevant clauses with their hashes, not whole guidance libraries
or silently truncated normative text. The prose skill includes glossary use,
audience/tone and preservation of obligations, quantities, exceptions and status.

Guards need stable IDs, purpose/property references, approved surface mappings,
typed executable/argument specifications, finite limits, machine-readable results,
checker dependencies and positive/negative proof fixtures. Avoid inventing new
model-generated shell strings when a structured invocation suffices.

## Independent obligations

Derive required obligations by joining three authorities:

1. Approved requirements and feature designs identify security/workflow properties
   and their affected surfaces.
2. The actual delta from the approved plan baseline identifies added, changed and
   removed subjects. A task's declared file list and Git HEAD alone are insufficient.
3. Engine-owned workflow, approval, frozen-input and provenance rules remain
   mandatory regardless of project guard declarations.

Represent an obligation as a property ID, surface ID, subject path and current
hash/deletion marker. A guard may claim coverage of that population; it does not
define whether the population exists. Required-subject manifests are engine
inputs to the checker and must be accounted for in its result. Empty populations,
omitted subjects, unsupported parsers and unknown classifications fail closed.

Filename heuristics cannot prove a production change is unrelated to security.
An unmapped surface needs an approved broader population or a decision. The
guard's own `not applicable` result cannot waive an engine-derived duty. Changed
checker dependencies invalidate proofs even when the entry-point file is unchanged.

## Proof and verification

Before promotion, a positive fixture must pass and an independently selected
negative/mutation fixture must produce the expected property violation. A
compilation failure, missing tool, crash or arbitrary nonzero exit does not count
as a successful negative proof. Accepted checker code and proofs freeze alongside
tests; ordinary implementation repair cannot weaken them.

Execution receipts should retain registry/checker/dependency hashes, design and
requirement hashes, exact subject manifest, fixtures/mutation identity, command,
interpreter/tool identity, environment policy, scratch-workspace kind, timestamps,
exit/ending and bounded raw output hashes. Output truncation or read failure is
incomplete evidence. A later relevant failure supersedes a previous pass. Rescan
registries and checker dependencies on every execution/resume, not only at init.

The existing `[checks]` convention can print that an empty build/test/lint/format
step was skipped and exit successfully. That convention cannot represent a
mandatory guard pass. Keep pass, fail, not run and not applicable distinct.

## Reference mechanisms

- `aml-cleanroom/scripts/state_machine_evidence_check.py` derives obligations from
  design and actual migrations independently of its evidence declarations. Reuse
  the principle rather than its AML/SQL-specific detectors.
- `aml-cleanroom/scripts/guard_sweep.py` accounts for unclassified invocations and
  stale dispositions. A typed qboot registry avoids parsing arbitrary shell to
  discover its own mandatory guard invocations.
- `aml-cleanroom/scripts/sync_agent_skills.py` checks generated adapters against
  canonical source hashes. Export only accepted guidance and detect drift.

An immediately useful UI idea is an obligation-to-guard table: show the required
property, subject population, checker and current receipt or the concrete reason
it is blocked. This explains coverage without presenting a self-reported score.
