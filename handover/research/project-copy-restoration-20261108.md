# Restoring copied projects without weakening provenance guards

Concrete M11 workflow proposal, 8 November 2026. The operator selected the explicit
**Restore copied project** action with a verified preview before pausing. Ordinary
and read-only opening remain strict. This choice is settled; do not ask again.
The explicit action now passes the [source-bound CI and native qualification](../work-in-progress/task-budget-restoration-qualification/qualification.json).
Automatic permission repair during ordinary opening remains absent; that opening
keeps its existing strict checks. The earlier b6372fc checkpoint did not ship restoration.

## Actual evidence

The real local Git/tar diagnostic uses a genuine initialized project with actual
interview, analysis and selected-finding publication. Its complete tree has 128
entries. A real Git commit and clone preserve every file byte but omit six empty
directories and normalize 86 permission modes. Read-only Store opening first
refuses because the required empty receipts directory is absent. Recreating only
that evidenced empty directory in the disposable test copy exposes the independent
private-object mode refusal. Both read-only attempts leave the copy unchanged.

A real tar archive/extraction preserves the complete bytes and modes, and the
original question/pair resolves unchanged. Restoring archives interrupted at save
points 0 and 3 also recovers the exact frozen output bytes in a different root.
The original pending bytes are unchanged before read-only opening, the writable
recovery uses existing fingerprints without rebasing, the source project remains
untouched and no model call repeats. These are macOS/local same-binary controls,
not cross-platform qualification or an application export/import feature.

Evidence: ../work-in-progress/project-transport-continuation/
- git-and-archive-diagnostic.log: first fixture incorrectly expected Git to retain
  empty directory entries; raw failure preserved.
- git-and-archive-corrected-diagnostic.log: byte closure passes; actual missing
  receipts directory is exposed before the separate mode check.
- git-directory-and-mode-controls.log: directory and mode effects independently
  demonstrated; required file bytes and read-only behaviour remain strict.
- pending-archive-diagnostic.log: real interrupted-archive recovery passes.

## Recommended user-facing behaviour

Offer an explicit **Restore copied project** action when a verified copy needs
its recorded permissions or a genuinely empty store directory restored. Show a
plain-English preview before applying it. Ordinary opening keeps existing strict
checks; read-only opening never changes files or directories. After restoration,
normal writable recovery can complete an already-recorded interrupted save.
This preserves the distinction between inspection and a deliberate restore.

The alternative is automatic verified restoration during a writable open. That
removes a step but makes metadata changes part of ordinary opening. The operator
must choose this policy; detection of mode changes alone cannot prove their cause
or authorize arbitrary repairs. Archives that already preserve modes need neither
path and must continue opening normally.

## Required implementation guards

Inspect an explicitly selected project root using confined descriptors, bounded
file counts/bytes and exact receipt/checkpoint/object hashes. Validate the complete
referenced history and input closure; a matching filename or row is not authority.
Refuse links, missing required bytes, unsupported versions, conflicting mode
evidence and altered initialization or known heads. Never invent receipts,
objects, answers, checkpoints, approvals or a fresh empty history.

The plan lists exact paths, current hashes/modes and evidenced intended modes.
Restore strict private object modes and required modes evidenced by frozen pending
before/after fingerprints; do not rewrite those fingerprints. Other modes require
unambiguous recorded evidence and the chosen restore authority, not a guess from
a path name. Recreate a known empty store directory only when the validated
history proves it empty; missing receipt data cannot be converted to emptiness.
Do not change document/code bytes, model prompts, source originals, journal heads
or pending intent bytes. A restore preview is not canonical question membership.

Bind an explicit restore request to the exact inspected plan. Recheck the complete
input population before each metadata change. Retain a bounded recoverable metadata
intent and audit record; completed changes may match their recorded result on
retry, but external drift refuses. Preserve an existing canonical publication's
own pending slot and bytes. Block competing ordinary writes while restoration is
unfinished. Only after all planned modes/directories and the original byte/head
witnesses agree may the existing canonical resolver/recovery run normally.

Verification must include actual Git and archive transfers, committed and pending
projects, all restoration boundaries, read-only preservation, altered/missing
objects, nonempty missing history, links, conflicting evidence, wrong plan/request,
outside edits and retry after partial restoration. Independently disable one guard
and demonstrate the oracle fails. Preserve current strict mode assertions; changing
them to accept Git-normalized files is not an implementation of restoration.

## Original choice boundary, now settled

CLAUDE.md §3 says: “If the ambiguity changes user-visible behaviour, ask before
implementing.” The specification requires provenance-complete recovery/export but
does not choose explicit restoration versus automatic metadata repair on opening.
The selected explicit action keeps ordinary and read-only checks strict. The
operator's decision is recorded above and must not be asked again.
