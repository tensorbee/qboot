# Sources history and strict test-audit rulings

This checkpoint covers the Sources UI and the audit defects exposed by the eighth
local-Qwen fixture. It does not complete expanded M11. The capture manifest is
written only after full CI, offline Linux checks and the native embedded-worker
smoke pass against the frozen source archive.

## Sources

New evidenced projects expose Sources navigation. The backend supplies bounded
pages of observed documents, immutable retained versions, original byte hashes,
receipt IDs and escaped previews with line, timestamp, page or paragraph anchors.
PDF and DOCX extraction uses the application's pinned local worker; it works with
the model offline. Partial coverage and scans are labelled explicitly. Audio is
flagged for extraction. A preview is retained source material, not an approved
application requirement.

Extraction submits the exact displayed receipt and inventory head. Either stale
field refuses before worker launch; independent mutations demonstrate each check.
Cancellation is window-scoped and remains reachable if detail loading falls back
to binary metadata. A late extraction response cannot reopen a detail after Back.
Read-only windows show verified retained observations without claiming current
disk presence. Removed originals retain history; restored registered artefacts
are distinguished from removed documents. Legacy and untracked binary viewing
uses metadata and original-file actions without enabling knowledge intake.

The browser fixtures come from actual Core initialization, native observation and
worker extraction. Browser job timing and original-file actions are simulated IPC;
they do not constitute a native GUI test. Core, app ownership and real-worker
integration tests separately cover those boundaries. Representative large and
small screenshots were inspected; the browser suite also checks accessibility.

An initial full-CI snapshot pass exposed two test-coordination failures. The
outside-edit test now edits at the mock server's actual HTTP request boundary,
before any response bytes, rather than timing its wait from before compilation.
Worker wrappers and marker files now live outside the watched project. An explicit
release-file barrier replaces a 300 ms sleep in the busy/stale-result test; the
worker wall deadline bounds it if the test fails. Existing rejection assertions
and production deadlines are unchanged. Both individual selection mutations were
renewed against the isolated fixture and detected; the original source was restored.
The initial failed CI remains retained rather than being presented as a pass.

Adding Sources to evidenced project navigation also changes existing sidebar
screenshots. Those diffs were inspected before updating baselines: document
bodies remain unchanged; the navigation row moves the file tree, including its
expanded narrow-window view, and a few compact badges/lens labels shift. Original
screenshots, actuals, diffs and the failed browser run are retained. No screenshot
tolerance, assertion or accessibility threshold was relaxed.

## Audit repair

The auditor has a distinct schema requiring a ruling and all existing dispute
fields. Implementer disputes keep their original schema. Author and repair calls
receive the same ruling contract and pinned Rust manifest facts, while custom
global repair slots cannot reveal implementation source to the blind auditor.

Audit subjects are immutable and bound to the original ledger's metadata token.
Resume and cached reuse reject altered subjects or changed cache mappings before
another model request. A first auditor-call failure leaves no dangling cache;
reopening can recover the pending code work. Publishing the cache before the
durable ledger is detected by an independent mutation regression.

Review guidance now asks reviewers to derive proposed corrections independently
and preserve literal bytes. The eighth fixture's wrong accented-string correction
motivated this change. No later Qwen run has measured these new prompts; there are
still six accepted Qwen helpers. The preview helper here is parent-authored.

## Remaining scope

Typed answer activation, reviewed knowledge proposals, the evolving wiki, canonical
skill/guard registries and the feature LLD/microtask/sprint lifecycle remain open.
The original stopped Sprint 0 pilot has not been retried or modified. Earlier
checkpoint archives remain unchanged.

## Native demo

1. Start the rebuilt app and initialize a new project through qboot.
2. Add a text document, timestamped transcript, PDF or DOCX beneath that project's
   `docs/` directory, including a nested folder if desired.
3. Open Sources and refresh the observation. Select a document and inspect its
   original SHA256 and retained receipt.
4. For PDF or DOCX, select Extract text. This operation uses the local worker and
   does not require a model connection. Inspect page/paragraph anchors and any
   coverage notices; an image-only scan remains labelled as needing extraction.
5. Edit the original text document, refresh and select an earlier retained version.
   Remove the original and refresh again; history remains available, with disk
   absence labelled explicitly.

Existing legacy projects do not acquire document-intake authority by opening them.
Their binary files still support metadata viewing, Reveal and Open in editor.
