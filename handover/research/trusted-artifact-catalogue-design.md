# Trusted artefact catalogue: integration design

5 November 2026. Read-only parallel code research informed this design. The
catalogue is not implemented at this checkpoint. Requirements remain in spec/17.
Update, 6 November: safe initialization and durable create/keep/append write
receipts are now implemented; proof is in `init-write-provenance/`. Catalogue
projection and canonical classification remain pending.

## Identity and byte ownership are different

Record canonical membership separately from an evidenced last-written hash. A
canonical file remains canonical when edited or removed; those events must still
invalidate its approval. An unregistered document does not gain canonical status,
generated-view status or byte ownership through its folder, header or markers.
An approved artefact proves human-approved membership, not qboot authorship.

The smallest entry needs the exact relative path, role (canonical, system store,
generated view or reference), layer/scope, authority and any evidenced expected
byte hash. Preserve missing paths and predecessor versions. Virtual approval
members such as `docs/requirements.toml#VIS` are not physical-file ownership hashes.

## Evidence already available

- `init::init` now builds a bounded preflight plan and retains exact successful
  created hashes and executable scripts in `.qboot/knowledge/init.json`. Kept files
  and append-only mixed `.gitignore` content remain unowned. Collisions preserve
  existing originals; uncertain append markers stop blind retry. Consume the
  validated receipt rather than matching templates or adopting current bytes.
  Partial initialization is not automatically recovered.
- Layer records retain explicit `artifacts`, `artifact_hashes` and `approved_hash`.
  Validate that recorded set and its aggregate, rather than substituting today's
  directory glob. This can seed legacy canonical membership even after edits or
  deletion; it cannot confer qboot authorship or repair a stale approval.
- Accepted document application knows exact rendered changes and written paths.
  Persist these outputs alongside their accepted review. Model JSON alone cannot
  reproduce resolved document versions, ADR IDs and question IDs reliably.
- Diagram application also knows its JSON, derived text, note and question writes.
  Preserve these exact outputs and their accepted authority, including removals.
- Execution publication already records exact accepted outputs. Validate its
  existing receipts for the artefact types it supports rather than inventing a
  parallel authority for those writes.

Legacy accepted drafts without output hashes may establish membership through an
explicit accepted review record, but cannot establish byte ownership. Unknown
legacy files stay unresolved candidates or references until an evidenced decision;
do not silently adopt their current bytes. The demo builder should record truthful
fixture evidence for its actual writes rather than fabricated model review runs.

## All consumers must agree

The catalogue must feed `hash::layer_artifacts`, `gates::layer_documents`, Project
layer assignment, canonical parsing and generated badges, not just the intake
scanner. Their present folder/header heuristics would otherwise grant inconsistent
roles to the same upload. Keep existing canonical approval hashes and explicit
members intact through migration. A historical move to Review must not be reversed
merely because new classification would have excluded the triggering reference.

Pass only evidenced expected physical-file hashes to source reconciliation. A
mismatch is a managed edit and remains visible to external-edit checks; a matching
hash suppresses recursive ingestion. Record catalogue/source versions around every
model call and publication so changed ownership cannot authorize stale citations.

## Implementation sequence and acceptance

1. Add bounded catalogue projection and authority validators, with explicit
   unresolved legacy status and no marker/glob-based ownership fallback.
2. Persist safe initialization writes and accepted document/diagram outputs.
3. Seed verified legacy approved membership without recomputing approval.
4. Switch enumeration, parsing, layer assignment and badges together.
5. Reconcile sources using the catalogue plus a complete scan, watcher readiness
   and a fresh raw-event stamp. A stamp by itself is not a live inventory.

Prove an approved contracts layer plus an added plain Markdown reference directly
under `docs/contracts/`: retain the reference for cited synthesis without changing
the canonical population or approval. Also prove that editing/removing a registered
contract still invalidates approval; forged generated headers cannot suppress
intake; kept init files are preserved; and a missing/tampered authority cannot
adopt current bytes or shrink the approved population.
