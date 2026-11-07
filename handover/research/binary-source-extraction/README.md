# Binary document evidence and bounded local extraction

Implementation continuation, 6 November 2026. M11 remains incomplete. This adds
backend PDF/DOCX extraction and project inventory integration; it does not expose
unfinished intake UI or implement automatic cited proposals, question synthesis,
LLD/microtasks, evolving project guards or sprint review/close. The original pilot
remains stopped. No project Git commit, merge, tag or push was performed.

## Evidence and document identity

An extraction attaches to an exact earlier raw-only receipt in the same journal.
The retained original bytes, original receipt, format, origin, receipt time,
extractor build/policy/executable digest, extracted units, coverage and notices
are bound separately. UTF-8 originals retain their existing wire representation.
PDF units have page/segment anchors; DOCX units have package-part/paragraph anchors.
Raw and extracted hashes are distinct. An extraction cannot adopt a different
raw version or replace provenance by treating extracted text as the original.

Replay checks the exact second buffer used for parsing, not just a preceding
read's hash. Raw bytes used in extraction verification count against replay
budgets. Missing/mismatched/tampered objects, outcomes, anchors, coverage, worker
identity or earlier raw receipts fail closed. Historical sources remain readable
after a correction. Only checkpointed presence makes retained evidence live.

## Local process boundary

The app embeds a prepared worker and its compiled-in SHA256 digest. The preparation
step builds only the worker, validates source/target/profile/digest/size, and runs
before app compilation. App build.rs validates and copies bytes; it never invokes
Cargo recursively. Release builds require a prepared payload. A direct unprepared
debug build reports an unavailable backend worker; normal dev/CI hooks prepare it.
The app's worker state retains the embedded payload so release optimization cannot
remove it. Uploaded content and project manifests never select executable code.

Each extraction uses a private executable copy and a new process group, a cleared
environment, no project path, bounded frames/diagnostics, a deadline and explicit
cancellation. Startup PID/build/protocol and the exact installed limit readback
must match before any raw document bytes are sent. The parent also checks the
result against reduced policy limits, raw identity, coverage and extraction shape.
CPU soft/hard limits, address space and zero core limits are mandatory. VM baseline
measurement uses a bounded owned ps child on macOS and procfs on Linux. Address
space is baseline plus bounded headroom, not a claim of an absolute RSS limit.

Normal errors kill and wait. Dropped/aborted async calls synchronously signal their
owned process group, abort diagnostic drains and retain child-reaping ownership
on the runtime. The nested macOS measurement process uses the same owning guard.
This process boundary is not an OS filesystem/network sandbox or an absolute
memory-use guarantee. No unrelated user process is terminated.

## Parser behavior

Parsers are linked into the separate worker, not the application core. Versions
are pinned: lopdf 0.47.0, ZIP 9.3.0, flate2 1.1.10, quick-xml 0.42.0. Parsing is
bounded by raw bytes, decompressed streams/XML, member/page populations, nesting,
events, extracted bytes/units, process limits and protocol output.

PDF extraction preserves Unicode and original pages in real text fixtures. Empty
or raster-only pages are explicit gaps. XObjects, inline images, annotations,
forms and unsupported painted content cannot produce a falsely complete text
result. Mixed coverage is Partial; no usable text is ExtractionNeeded. This is
text extraction, not OCR or a reproduction of the rendered page's layout.

DOCX packages are read in memory without archive extraction. Unsafe, duplicate,
ambiguous, encrypted or unsupported members fail closed. Namespace-aware XML
rejects DTD/custom entities, processing instructions, unsupported encodings,
revisions and alternative content. Referenced headers/footers and notes retain
part/paragraph anchors; missing referenced stories/IDs or invalid main metadata
are refused. Recognized layout/hidden/dynamic features and unknown Word elements are
incomplete rather than being accepted as complete paragraphs. Main documents
require a unique body; unsupported style/numbering effects are Partial. This is
a conservative text extractor, not a complete OOXML validator or Word renderer.

The Engine admits one job at a time. No publication/store lock is held while the
worker parses. Before publication it checks watcher health/generation, catalogue
authority and the exact observed inventory, then scans twice and uses the durable
presence checkpoint protocol. Cancellation is checked at the final fenced commit
guard. Once admitted, a commit completes consistently; a later cancellation does
not retroactively undo the publication. A changed document rejects an old result.

## Editor repair and candidate versions

The full run exposed a real ordering race in editor repair. A catch-up worker
could inspect the saved fix before its file notification updated an advisory
hash. Generic prompt setup incorrectly treated that cache as authoritative and
removed the repair registration before refusing it. A deterministic current-thread
regression reproduces the ordering; the original two-second regression assertion
remains unchanged.

Prompt setup now uses evidenced parsed members and exact Reader observations,
while the inspected candidate carries its own independent byte/mode witness.
The same candidate buffer reaches ordinary/code/audit resume logic. Setup refusals
preserve editor registration. A later editor save invalidates an older repair;
both accepted and exhausted repairs preserve the newer file. Record publication
checks the candidate before writes, keeps semantically identical user JSON bytes,
and advances its own output witness only from verified framework writes. Returned
ledgers carry that updated witness through internal code-review retries.

## Qwen dogfooding

A fourth small helper, the bounded ps-VSZ parser, came through actual qboot planning,
reviewed test generation, executable red-first, frozen tests, implementation,
compiler/oracle/Clippy and blind implementation reviews. It was independently
inspected before integration. A needless wrapper was repaired normally; one
review exhausted its fixed budget and a bounded ordinary retry completed it.
No test, guard or review limit was weakened. See
[the retained run](../local-qwen-dogfood/ps-vsz-20261106.md).

These four tiny helpers exercise the real prompts and pipeline. They do not prove
that the full expanded small-task workflow is implemented or establish a general
Qwen reliability benchmark. Development-fixture approvals were made by the
orchestrator and are not represented as human project approvals.

## Validation status

Focused real-process, parser, provenance, cancellation, memory/CPU-enforcement and
native-watcher integration checks pass on macOS. Runtime-red logs retain the
pre-fix encoding, hidden-content, inline-image, reduced-policy and dropped-future
failures, plus earlier extraction/replay failures. A positive app-artifact check
finds its exact embedded worker and executes those bytes on PDF and DOCX fixtures.
Full CI passes in **399.0 seconds**, including **295 core unit**, **39 interview**,
**19 worker**, remaining Rust/integration/snapshot/binding/schema checks, **42 UI
unit** and **212 browser/performance** checks. Linux passes **128 selected checks**
and lint with networking disconnected. The native app rebuilt in **2m04s**, **23.59 MiB**, with local ad-hoc signing
and strict verification. Its exact embedded worker was located inside the signed
app and executed successfully on real PDF and DOCX fixtures. This is an artifact /
worker check; native GUI interaction and older-device acceptance remain unclaimed.
The immutable source archive, hashes and exact logs are listed in `manifest.json`. Earlier
failed CI and targeted-red logs remain retained; no assertion/deadline was relaxed.

Primary build-hook reference: [Tauri configuration](https://v2.tauri.app/reference/config/#buildconfig).
Embedding avoids a digest mismatch from later external-sidecar signing; see
[the macOS bundler](https://raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri-bundler/src/bundle/macos/app.rs).
Resource/parser research and earlier standalone probes remain in
[the extraction design](../extraction-resource-study/NEXT-EXTRACTION-DESIGN.md).
