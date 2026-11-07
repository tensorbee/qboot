# Publication batch safeguards

This checkpoint extracts reusable staged-file mechanics while preserving the
existing code/proposal publication authority and v1 wire representation. It is a
foundation for recoverable interview publication. It does not implement question
generation receipts, displayed-answer authority or typed-answer activation.

An admitted batch checks its ID, output population, paths, staging layout,
content hashes, modes and aggregate payload size. Reads share an explicit quota.
Legacy publication retains its previous population/per-file allowance through an
intentionally generous caller-owned budget; new owners must choose their own
bounded allowance. Legacy literal `#` filenames remain valid, with the same
confined filesystem path rules as before. Exact serialized Write bytes have a
before/after golden check.

Publication now rechecks the target after verifying its staged payload and just
before rename. Runtime regressions reproduce outside edits, including an edit
after the earlier compatibility check; foreign creation, removal and mode changes
are preserved. These checks are observations, not atomic compare-and-swap against
external editors. Owner-specific context/approval checks remain necessary before
each publication. Legacy reconstruction from frozen intent remains supported;
stricter owners can require an intact staged payload.

Ten focused tests and independent review cover these safeguards. The initial
admission/late-target logs that failed to compile are retained as setup failures,
not behavioural reds. The actual runtime red logs are identified separately.
An interrupted redundant recovery run is not counted as passing evidence. Final
full CI includes the complete legacy recovery suite.

Final counts and executable identities are in manifest.json. The verification
includes full required CI, 510 selected offline Linux tests with strict lint and
342 matching inputs, local ad-hoc desktop signature verification and PDF/DOCX
jobs through the exact embedded worker. The owned Linux container is stopped.
Eleven renewed Sources screenshots change version/receipt hash text only; old,
actual and diff images and review contact sheets are retained. Visual/accessibility
thresholds remain unchanged.

No new Qwen calls or target-code qualification are claimed. Accepted Qwen helper
count stays six. The original stopped pilot, older checkpoints and Git references
are unchanged. Preserve this directory after manifest capture.
