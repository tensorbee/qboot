# Qualification 2 stopped before snapshots

This whole run failed at the missing cargo-insta prerequisite after the workspace
Rust tests passed (523 core tests in503.15s plus integration groups). Snapshot, UI
and native release phases did not complete. Preserve full-ci.log and its exact
812-input source freeze; do not treat partial results as a complete pass.

Pinned cargo-insta1.49.0 has been installed normally and verified. Its owned temporary
build output was removed. The next complete run has a tested early tool preflight.
Application source and the812-input manifest are unchanged.

Current active work is in ../assurance-proposals-qualification-3/RESUME-STATE.md:
unified exec session90145, owned driver47202 (verify argv). Last fully verified
commit remains43b0a04. M11 stays open. Original progress notes are preserved in
RESUME-BEFORE-TOOL-FAILURE.md and RESUME-HISTORY.md.
