# Next slice: document sources and bounded extraction in the desktop UI

Read-only research against current source, 2026-11-06. This is an implementation proposal, not a shipping claim. No model calls, source edits or builds were performed.

## Smallest complete outcome

In a newly initialized qboot project, a Sources view lists documents found recursively under docs/, shows their real tracking/extraction status and retained versions, and lets the user extract text from a current PDF or DOCX with the bundled worker. It displays bounded retained text with page/paragraph/timestamp labels and honest partial/extraction-needed notices. Refresh and cancellation work. Existing canonical documents keep their normal review/editor routes.

Do not add upload/copy-file handling, OCR/audio transcription, answer submission, question-pair controls, cited proposals, wiki approval, or legacy activation in this slice. Users place originals in docs/ themselves. Ready means retained usable text, never approved application requirements.

## Existing implementation to reuse

- engine/documents.rs: Engine::refresh_document_inventory, observed_documents and extract_document already fence ownership, watcher stamps, retained receipt history, cancellation and publication. document_job admits one worker job; child parsing runs outside publication/store locks.
- knowledge/scan.rs: recursive bounded NOFOLLOW discovery; Markdown/text, PDF, DOCX, SRT/VTT, extraction-needed images/audio/video and unsupported formats. Do not duplicate the classifier in TypeScript.
- knowledge/store/presence.rs: Inventory/DocumentPresence provide exact receipt/source/hash/format/status/problem/managed_edit, plus anchored capture/presence heads. Statuses are Ready, Partial, ExtractionNeeded, Unsupported and InvalidText.
- knowledge/store/extraction.rs: binary_input/load_extracted verify retained binary input and extracted versions. Store::load_text verifies exact UTF-8 receipt/version.
- qboot-app/src/extractor.rs: app-owned extractor::State::worker selects pinned embedded bytes; the project and frontend never select an executable or policy.
- Current missing integration: no source DTO in snapshots, no source/extraction IPC or Command variant, no UI. FileKind::of falls through to Text for PDF/DOCX; Project::view always reads UTF-8. Sidebar/FileTree and FileViewer currently have no binary/source route.

## Backend read model

Add a small engine/document_views.rs or keep the preparer in engine/documents.rs, with typed serializable DTOs and TS exports. Do not serialize Store/Inventory wholesale into every cached ProjectSnapshot.

1. Add ProjectSnapshot.document_tracking_enabled (default false), derived only from the existing knowledge_version=1 and catalogue_version=1 project markers. This is navigation eligibility, not a freshness/authority claim. Existing projects remain inactive; missing markers/checkpoints must never be created by reading or refreshing.
2. Engine::document_sources(query) -> DocumentSourcesView. Query has bounded pagination (for example <=100 rows) and an optional expected inventory head/cursor. View carries state inactive/ready/paused/read_only, reason, observedAt, inventoryHead, captureHead, counts and bounded SourceRow values. A row carries path, sourceId, receiptId, originalSha256, format, status, problem, managedEdit, whether extraction was already attempted, and whether currently present. Return an explicit continuation/truncation marker.
3. Engine::document_source(path, expectedReceipt, expectedInventoryHead, historyCursor) -> DocumentSourceView. It returns bounded receipt/version history and an optional bounded retained text preview (for example 64 KiB at UTF-8 boundaries), never raw binary bytes. Include text version, receivedAt, raw hash/bytes, extraction outcome/notices/coverage and anchor-labelled units. Mark preview truncation independently from extraction Partial. Historical/removed versions are clearly labelled and cannot be extracted as current.

Require live observed_documents checks for current rows and actions; do not treat ProjectSnapshot.version or a cached inventory as authority. For paused views, a last stable observation may be shown only as explicitly unverified/last-observed with actions disabled. Read-only projects may inspect verified retained evidence, but cannot reconcile or claim current source presence merely from disk.

Store currently has private history and no public bounded history query. Add a narrow verified history reader rather than exposing internals. Restrict displayed history to the tracked inventory capture_head prefix, with exact origin/path/source-ID checks. Store::current() includes retained capture tails, so it is not a substitute for committed presence. Retain removed source history without pretending those paths remain live. Do not derive history from the live docs file or invent removal timestamps absent from the durable record.

## IPC and extraction

Prefer purpose-built typed IPC, consistent with project_document/project_view, rather than introducing an Engine Command that cannot run without an app-supplied trusted worker:

- project_sources(query)
- project_source(path, expectedReceipt, expectedInventoryHead, historyCursor)
- project_refresh_sources()
- project_extract_source(path, expectedReceipt, expectedInventoryHead)
- project_cancel_source_extraction()

Handlers in qboot-app/src/projects.rs resolve only the calling window's Engine. They delegate domain checks to core. Extract obtains extractor::State::worker and Policy::default; no executable, shell, extraction limits or trust flags arrive from JS/project content. Add these methods to invoke_handler and ipc/client.ts; export DTOs through the existing bindings generator and add real-core-derived mock fixtures.

Extend the extraction admission API to compare the user's selected expected receipt/head inside the same guarded inventory admission, before starting the worker. Current extract_document(path, ...) guards changes during a job but otherwise selects whatever version is current when invoked. Do not implement expected-version checking only as a separate app-side preflight.

Use one window-scoped cancellation token for the admitted extraction, clear only that job's token, and cancel it on window removal. Keep it separate from the model task token/Command::Cancel. Existing core semaphore/publication guards remain authoritative; frontend busy state is presentation only. A second extraction, stale source, read-only window, absent bundled worker or corrupt anchor must refuse honestly.

Emit a core DocumentsChanged notification after successful refresh/extraction and when a source view becomes invalid, or provide an equivalent completion notification with explicit re-fetch. Today refresh/extract call bump() but emit no completion event; app projects::forward sends snapshots only after events. A slow watcher reconciliation can therefore finish after the last emitted file-event snapshot. Do not publish a “ready” source status solely through the ordinary cached snapshot: raw watcher generations change before debounce/version updates.

## UI

Add one conditional Sources entry/view, visible only for activated projects. Reuse existing navigation/layout conventions; if adding a NavItem, use the same filtered visible-item list for keyboard navigation and the palette so legacy windows cannot focus hidden/dead entries.

Suggested components are SourcesView (list/status/Refresh), SourceDetail (retained versions and current/removed distinction) and ExtractedTextPreview (plain escaped text and anchors). Reuse Badge/StatusIcon, existing error/toast handling, responsive panes and accessibility patterns. No HTML injection, embedded PDF script viewer or browser parsing.

Offer Extract text for an unextracted current PDF/DOCX, writable project, ready guarded observation and available bundled worker. A failed job with no published result can retry. Show running/cancel/error states; model availability is irrelevant. Distinguish never attempted from a completed ExtractionNeeded result: image-only PDF needs OCR, while audio/image formats need another extractor. Show the retained worker notice without a fake OCR/transcription button or a same-policy retry promising different coverage. Partial text names incomplete pages/parts; Ready is not an approval badge. Show managedEdit as a registered artifact changed outside qboot and retain its existing approval-review route; do not relabel it as new canonical authority.

Selecting tracked PDF/DOCX from FileTree must route to source detail instead of ipc.viewFile. Give recognized binary files an explicit backend/view kind or metadata branch before Project::view's UTF-8 read, so direct viewing cannot return PDF bytes as source text. Preserve normal Markdown/canonical document-review and FileViewer behavior. Legacy binary viewing can show metadata and the working Reveal/Open actions without activating source tracking. Unsupported source detail uses retained status metadata, not guessed text.

## Focused acceptance tests

- Core/IPC: real init markers enable tracking; legacy/no markers remain inactive with zero store writes; read-only, missing/corrupt checkpoint, invalid catalogue, watcher Starting/degraded and changed stamps refuse mutations and never silently adopt. Reuse engine/documents.rs tracking/ownership/degraded/native-watcher tests.
- A selected stale receipt/head refuses before worker launch. Source mutation/removal, ownership change, history tamper and cancellation during extraction cannot attach output to the wrong live version. Completed job emits a refetch signal; one job per Engine/window; closing the window cancels its token.
- History is bounded, receipt-pinned and prefix-anchored. Retained unpublished capture tails are not live versions. Removed/renamed paths retain history; historical details do not read today's bytes. Preview bounds/UTF-8 cuts and page/paragraph/transcript anchors are tested.
- App adapter: only bundled worker/default policy is used; absent worker returns availability/refusal, no arbitrary project executable or policy input; Tauri window scoping prevents cross-project reads/cancellation. Binary open returns no decoded raw PDF/DOCX body.
- UI/unit/browser: supported ready/text-needed/partial/invalid/unsupported/removed states, worker missing, read-only, paused observation and stale async response; explicit source statuses, not approval badges. PDF/DOCX selection must never call project_view; ordinary canonical Markdown still does.
- Add app/e2e/sources.spec.ts alongside project.spec.ts: nested source appears after watcher fixture event, extract moves needed→running→ready, partial coverage persists, cancellation/error preserve prior evidence, removed history stays accessible, legacy has no Sources/extraction controls. Assert exact IPC receipt/head arguments, no model calls, keyboard focus/labels, small/large screenshots and axe. Browser fixtures must not be represented as native-worker verification.

No new user decision is needed for this slice: supported formats, automatic retention, extraction-needed flags, provenance and approval separation were already decided. It remains distinct from the unfinished typed-input/pair/proposal workflow.
