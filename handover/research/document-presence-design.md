# Document presence and retained source evidence

Backend implementation, 5 November 2026. Engine watcher integration, trusted
ownership derivation, cited draft/question commands and the intake UI are not
implemented by this component. It does not make PDF/DOCX extraction available.

Capture receipts remain immutable evidence of observed bytes. The separate
`.qboot/knowledge/presence/` journal records the committed document inventory.
`Store::current()` still returns latest retained captures, including documents
that were removed; consumers must use the reconciled inventory for document
presence and revalidate actual sources before accepting proposals.

Each bounded event links its predecessor, a verified capture-history prefix,
trusted ownership snapshot digest, watcher session/generation and observation time.
Its upsert/removal delta and matched managed paths derive a checked inventory hash.
Every live document must point to the latest receipt for its origin in that event's
capture prefix; membership alone cannot revive a superseded version.

Refresh holds the source writer lock, checks the known presence predecessor,
obtains two complete descriptor-relative scans and checks the raw watcher fence.
Incomplete scans or changed observations cannot commit removals. The scanner now
returns exact matched managed paths/hashes as well as the count, distinguishing
an unchanged generated file from a missing source. Ownership is supplied by a
trusted caller; an uploaded marker does not create ownership.

Raw captures may survive a failed refresh without becoming live inventory. A
private capture batch validates the complete persisted receipt/object prefix once
before processing and again before committing presence. Individual captures check
the current tip and touched evidence. Standalone captures retain full validation.
A counter test proves unchanged refreshes do not multiply whole-history reads by
the number of documents. Journal counts, encoded size, aggregate replay and scan
limits are admitted before publishing the presence event.

The immutable event's final publication is the liveness commit point. Publication
errors poison the writer; reopening replays the recorded event exactly once.
Unknown edits are preserved. The opened writer remembers its verified presence
head; `refresh_documents_at` also accepts an external anchor across reopening.
There, `None` explicitly requires an empty history. Without an external anchor,
reopening cannot authenticate its own history against deleted tails. Read-only
historical source access remains available if only the presence index is damaged;
querying that index still fails.

Markdown/text/SRT/VTT get checked text units. Empty/invalid/oversized text remains
retained with a problem. PDF, DOCX, scans/audio require extraction; unknown formats
are unsupported. “Ready” means extracted text, never reviewed or approved intent.
Copies remain distinct sources. Renames currently appear as removal plus addition;
trusted relocation lineage and ambiguous-rename questions are not implemented.

A no-change refresh appends neither captures nor presence events. The returned
inventory keeps the earlier journal observation metadata. Engine acceptance must
retain a separate fresh `WatchStamp`, not treat the old recorded generation as a
live lease. A generation fence plus two reads is not an atomic filesystem snapshot.

## Required integration work

- Increment the epoch at raw relevant watcher events and overflow/error boundaries,
  before debounce. Bound/no-follow the legacy watcher's file reads as well.
- Derive ownership from actual reviewed/init/approval writes and version it; do
  not trust markers, directory names or the existing contracts Markdown glob.
- Correct canonical file classification so an unregistered reference uploaded
  under `docs/contracts/` does not silently become an approved contract artefact.
- Retain external head anchors, queue serial reconciliation on open/change and
  revalidate selected receipts/heads/document bytes around model calls/promotion.
- Add typed information/answer intake, claim/citation proposals, focused questions,
  normal design promotion, supporting wiki maintenance and source/proposal UI.
- Complete binary extraction and native/platform acceptance before release claims.
