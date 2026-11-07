# Source review of the feature-design boundary

Reviewed the approved-story resolver, packet reader, review factory, scoped
question routing and publication boundary. This note records code inspection,
not independent execution of guards or a semantic quality certificate.

The resolver retains loaded raw hashes as well as parsed anchors; parsed equality
alone would adopt comment-only configuration edits. Additional packet reads bind
their exact bytes/mode or absence. Required inputs are not truncated. Quotas apply
to the named read phases; StageInputs/G11 have separate capture rules, so there is
no claim of one shared quota spanning every legacy API. Source context remains
limited to the documented manifests/source/guidance selectors; uninspected paths
and unknown assurance remain explicit.

Each question unit narrows only the candidate, retains normative inputs and its
original pointer, and derives evidence from that response alone. Publication checks
exact question population and complete candidate hashes in addition to mandatory
whole-design lenses. A late freshness failure refuses publication; raw calls survive,
but a durable structured failure ledger still needs implementation.

Private reviewed proposals allocate no canonical IDs and grant no execution rights.
Future proposal loading, UI selection, question promotion and FeaturePlan approval
must retain exact displayed/proposal/input witnesses; do not treat a self-asserted
JSON ledger or a private file's hash as independent semantic approval. Any future
writer/recovery path must use the established framework publication protocol.

The remaining semantic problem is separate: literal citations and verified finding
excerpts cannot prove that an interpretation is correct. The unchanged known-bad
candidate was accepted in the v3 regression review despite two minor findings.
That failure remains evidence, and the reviewer-guidance change is under paired
v4 checks. A future precision gate should make public-contract claims explicit,
retain their approved/observed/proposed basis, and surface missing owner policy
before microtask generation. Adding more blind critics alone is not qualification.
This is a design direction for remaining M11 work, not an activated schema or policy.

Follow-up: the operator approved bounded feature-evidence admission. Source
checkpoint d54179d implements it, with runtime red/green, dispatch mutation and
valid-negative controls. The live one-lens Qwen check rejects an invented quotation,
retries the same critic and admits its corrected negative finding. Full current
CI and native checks pass. This closes the mechanical evidence-admission gap, not
the independent semantic correctness or whole-feature qualification requirement.
