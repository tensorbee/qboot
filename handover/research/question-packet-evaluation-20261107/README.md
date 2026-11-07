# Question-packet development evaluation

This is an immutable, developer-authored eight-case evaluation fixture. It contains no user approval, live project facts, new Qwen output, or claim of model qualification. All premise statements and reviewer candidates are fictional authored controls; no observed bad question excerpt is presented as a new observation.

- `generator-inputs.json`: six generation cases. This is the **only** generation-context allowlist entry. It contains source premises, canonical coverage fixtures and target categories, with no gold question, answer options or evaluator labels.
- `reviewer-inputs.json`: two reviewer controls. Give the reviewer the premises and complete authored candidate; case REV-008 also includes a proposed revision that must itself be reviewed. Keep expected verdicts hidden.
- `evaluator-only.json`: held-out rubrics, allowed/forbidden implications and scoring guidance. Never include it, this README or the source notes in model input.
- `source-notes/`: frozen copies of the design notes, referenced with original paths and hashes in the manifest. These are research provenance, not model context or project authority.

Use the real shared question schema, source/evidence checks and normal bounded reviews. Score initial and repaired outputs separately. Do not compare exact wording or count manual rewrites as model successes. Freeze model/settings/prompt/schema identities and call logs for any future run; none was run to produce this bundle. Fictional R/A IDs identify fixture statements only and must not be treated as existing approved records in a user project.

Verify all files against `SHA256SUMS`; the manifest describes the payload files and source references. Files are read-only. Future revisions must use a new directory/version rather than overwrite this bundle.
