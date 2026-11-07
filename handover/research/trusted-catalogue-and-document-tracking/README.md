# Trusted catalogue and document tracking

This checkpoint adds backend provenance and reconciliation for newly initialized
projects. It does not complete M11, introduce automatic knowledge proposals, parse
PDF/DOCX, or implement the small-task/LLD/skills/guards workflow from spec/16.
The stopped original pilot remains unchanged.

## Catalogue and publication

Canonical membership comes from explicit recorded approvals, exact init creation
receipts and recorded framework/review outputs. Expected write hashes are separate
from the latest review status, so a failed redraft or discarded review does not
turn an existing framework artefact into an unregistered upload. Missing approved
members remain protected. Unregistered references under contract/interview/diagram
folders cannot join approval populations, provide workflow state or gain generated
badges through headers. A draft cannot overwrite an existing unregistered source.

Ordinary artefact saves record their exact successful bytes. They are not a single
multi-file transaction. The separate code and sprint-plan publication/recovery
protocols retain their existing guarantees. Local records establish integrity
against recorded expectations, not authenticated authorship.

Actual prompt file reads retain exact hashes/modes, template versions, optional
absence and glob membership. Repeated reads in one assembly use one observation;
assembly/input/reviewer/repair boundaries reject differing observations. Parsed
config/store bytes cannot acquire hashes from a later different read. Overrides
check the exact inspected STATE against the current decision state before using
its token, and cannot override an unverified edited candidate. Source, policy or
metadata changes during a call prevent publication.

Reference content is read through the separately bounded intake scanner or an
explicit witnessed prompt slot. Canonical loading and sidebar listing do not
read uploaded binaries merely to infer a badge. Artifact and parse observations
have aggregate byte limits; repeated glob witnesses share one metadata census.

## Tracking, liveness and recovery

New initialization writes an explicit tracking marker and an empty checkpoint.
The native watcher invalidates raw observations before debounce. Its coalesced
worker reconciles nested docs only with a ready watcher and current evidenced
ownership. Matching framework writes are excluded; outside edits are retained as
such. Additions, versions and removals change liveness without deleting originals
or old receipt objects. The observation is fenced and rechecked, not an atomic
filesystem snapshot or approval of the source's statements.

A bounded no-follow checkpoint and durable before/after intent bind journal heads,
sequences, capture prefix and complete inventory digest. The intent precedes a
presence append. Reopening can roll back an uncommitted intent or finish exactly
the recorded committed state; unknown checkpoint/journal states are preserved and
rejected. Missing/corrupt activated checkpoints or lost journal tails cannot become
new baselines. Retained captures from an interrupted scan do not become live just
because they exist. Read-only inspection verifies receipt/object history and does
not repair it. The authority callback intentionally avoids watcher/epoch locks
while the final journal fence is held.

Existing projects are not silently migrated; the previously asked adoption choice
is still pending. Backend operations are not exposed as unfinished UI controls.

## Local Qwen work

Three small predicates were produced through real qboot task planning, test writing,
blind test-to-contract review, executable red-first, frozen tests, implementation,
compiler/tests/Clippy and blind implementation reviews. The parent independently
read the accepted code and independent tests before integration. Original code,
unchanged oracle tests, failures, synthetic fixture-approval disclosure, exact
prompt/source hashes and all model receipts are retained in
[local-qwen-dogfood](../local-qwen-dogfood/README.md) and its
[information-ID continuation](../local-qwen-dogfood/information-id-20261106.md).

The third current-source/current-default-prompt run passed all seven model calls
on its first attempt, with at most 1,757 observed input tokens. These tiny fixtures
do not establish general model reliability or enforcement of a global 6,000-token
microtask limit. No human project approval is claimed for synthetic development
fixtures. Current prompts explicitly forbid padding task plans and echoing frozen
files, and direct reviewers to one evidence-bound pass without dropping findings.

## Validation

Final full CI passes in **315.7 seconds**: **285 core unit tests**, all remaining
Rust integrations/snapshots/binding/schema checks, **42 Vitest** and **212 browser /
performance checks**. Focused negative tests cover source/canonical confusion,
damaged authority, unregistered destination collisions, mid-call source changes,
parse/read races, edited override candidates, lost checkpoint heads and recovery.
A real native watcher test tracks a nested file and removal without a model.

The retained runtime-red logs predate their implementations: directory-derived
canonical authority and missing/truncated tracking anchors initially failed the
new assertions. Final CI covers the subsequently integrated helper and resource
refinements; the earlier 431.1-second CI and its source list are retained separately.
Linux passes **48 selected checks**, with networking disabled and read-only
source mounts, including actual native watcher reconciliation. The macOS app
rebuilt in **3m04s**, **21.10 MiB**, with local ad-hoc signing and strict signature
verification. Exact image, source, binary and evidence hashes are in the manifest.
No renewed old-hardware/native-interaction or Linux release-bundle claim is made.

Next implementation: generalize binary source evidence without changing the meaning
of retained UTF-8 originals, then add bounded extraction and cited proposals/questions.
The implementation design and primary sources are in
[the extraction design](../extraction-resource-study/NEXT-EXTRACTION-DESIGN.md).
