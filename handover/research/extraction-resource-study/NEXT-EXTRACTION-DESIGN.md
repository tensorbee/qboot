# Next bounded PDF and DOCX extraction slice

Research/design recorded 6 November 2026. This document proposes implementation
within approved spec/17; it does not report an implemented extractor, a completed
dependency audit or a successful document extraction. Existing UTF-8 Markdown,
text and transcript `TextSource` records must remain compatible.

## Reuse the measured resource study

`README.md`, the retained JSON reports, source and manifest in this directory are
the evidence for macOS 26.6.2 ARM64 / Darwin 25.6.0. They already settle the need
for a separate process and a limits acknowledgement before document input.

| Item | Observed evidence | Proposed initial extraction policy |
| --- | --- | --- |
| Address space | Tiny helper had about 415 GiB VM and 1.6 MiB RSS. Absolute AS limits 64/256/512 MiB and 1 GiB failed with EINVAL. | Measure the owned helper's baseline VM, add 256 MiB headroom, install and read back AS limits. Refuse extraction if installation/readback fails. |
| Relative AS enforcement | Baseline plus 32/64/96 MiB installed and refused the next 8 MiB allocation after that much memory was allocated and touched. Every experiment independently stopped at 128 MiB. | 256 MiB headroom is a proposed operating value, not an experimentally established extractor requirement. |
| DATA | 64/256 MiB failed; 1 TiB installed without enforcement testing. | Do not rely on DATA as a substitute for verified AS installation. |
| CPU | Soft 1 s / hard 2 s terminated the owned probe with SIGXCPU near 1 s. | Soft 5 s / hard 6 s, read back before ACK. |
| Parent deadline | Every probe had a parent timeout and was reaped. | Ten seconds per job, including handshake, input writing and output draining; use shorter bounded handshake/measurement deadlines. |
| Application budgets | No PDF/DOCX parser was exercised by this study. | Raw input 32 MiB; extracted text 1 MiB; 32,768 units; result frame 8 MiB; stderr 64 KiB. |

These observations do not establish an absolute RSS bound, an OS sandbox, PDF or
DOCX correctness, or behaviour on older Macs/Linux. Installing a limit alone is
not proof of its enforcement. Run the packaged helper's resource probes on each
supported platform. Maintain input, decompression, output, CPU and wall limits
independently. Routine package and bounded extraction policy choices are within
the approved spec/17 scope; no additional user approval is required for them.

## Exact dependency proposal

Put parser dependencies in a small dedicated helper crate/binary, not in the
Tauri/UI process or ordinary `qboot-core` execution path:

```toml
lopdf = { version = "=0.47.0", default-features = false }
zip = { version = "=9.3.0", default-features = false, features = ["deflate-flate2"] }
flate2 = { version = "=1.1.10", default-features = false, features = ["miniz_oxide"] }
quick-xml = { version = "=0.42.0", default-features = false }
```

Reuse the workspace's locked `rustix` 1.1.5 safe process APIs, serde/JSON and SHA
support. Keep `#![forbid(unsafe_code)]` in qboot-owned code. Pin and commit the
resolved lockfile; test the helper's feature graph separately so workspace feature
unification does not accidentally enable ZIP legacy decoders, encryption, C
compression backends, PDF parallelism or image/font-writing features.

The official tagged manifests verify `lopdf` 0.47.0 and `zip` 9.3.0, both MIT and
Rust 1.88. `quick-xml` 0.42.0 is MIT. `flate2` 1.1.10 offers MIT or Apache-2.0;
its explicit `miniz_oxide` feature selects the documented safe Rust backend.
[lopdf manifest](https://raw.githubusercontent.com/J-F-Liu/lopdf/v0.47.0/Cargo.toml),
[ZIP manifest](https://raw.githubusercontent.com/zip-rs/zip2/v9.3.0/Cargo.toml),
[quick-xml manifest](https://raw.githubusercontent.com/tafia/quick-xml/v0.42.0/Cargo.toml),
[flate2 manifest/backend documentation](https://github.com/rust-lang/flate2-rs/blob/main/Cargo.toml).

At inspection, qboot's lockfile already had quick-xml 0.42.0, rustix 1.1.5 and
flate2 1.1.10; it had no PDF or ZIP parser. The local cache contained lopdf 0.44.0
and ZIP versions through 9.2.0, so the proposed new pins still require fetching,
resolution, build and fixture validation. Do not use cached lopdf 0.44 merely to
avoid fetching: later documented changes add object-graph/xref bounds and repair
crafted-PDF crashes. [lopdf changes](https://raw.githubusercontent.com/J-F-Liu/lopdf/v0.47.0/CHANGELOG.md).

The current official ZIP advisory identifies validation-after-write behaviour in
9.0.5, patched in 9.1.0, and explicitly tests 9.3.0. qboot should nevertheless
never invoke archive filesystem extraction. Other checked ZIP advisories describe
earlier EOCD and ZIP64 parser issues patched before 9.3.0. This is a bounded
primary-source review, not a claim that the selected dependency graph has no
vulnerabilities. [validation-after-write advisory](https://github.com/zip-rs/zip2/security/advisories/GHSA-w577-2rfp-8gph),
[EOCD advisory](https://github.com/zip-rs/zip2/security/advisories/GHSA-wjr6-mhvj-cjvm),
[ZIP64 advisory](https://github.com/zip-rs/zip2/security/advisories/GHSA-2fwm-pm8w-697g).

## Verified parser APIs and honest extraction scope

PDF: call `Document::load_mem_with_options` on already bounded retained bytes.
Use `LoadOptions { strict: true, max_decompressed_size: Some(8 * 1024 * 1024),
..Default::default() }`, enumerate `get_pages()`, and call
`extract_text_with_limit(&[page_number], 8 * 1024 * 1024)` once per page. These
specific APIs/options are in the tagged source. Avoid `load(path)` and unbounded
`Read` entry points. Strict parsing may reject readable but damaged PDFs; report
that outcome rather than silently switching to recovery mode.
[load API](https://raw.githubusercontent.com/J-F-Liu/lopdf/v0.47.0/src/reader.rs),
[load options](https://raw.githubusercontent.com/J-F-Liu/lopdf/v0.47.0/src/load_options.rs),
[text API](https://raw.githubusercontent.com/J-F-Liu/lopdf/v0.47.0/src/parser_aux.rs).

Use one-based `PdfPage { page, segment }` anchors; segmentation is deterministic
under the versioned policy and preserves exact extracted text. A proposed page
count ceiling is 1,024. Do not drop an error from one page/font and claim complete
extraction from the remaining fragments. Record every page's disposition. A page
with no usable text means exactly that; it does not prove that the page is a
scan. All-empty extraction needs extraction; mixed usable/empty or unsupported
content must expose incomplete coverage. Reading order, columns, tables, form
XObjects and unusual font mappings require fixtures before claiming coverage.
Per-stream/per-page limits do not bound the whole PDF object graph or allocations
inside font/text processing; process limits remain necessary.

DOCX: use `ZipArchive` over an in-memory cursor. The public ZIP reader provides
`has_duplicate_names()`, `validate_header_consistency()` and
`by_index_with_options(..., ZipReadOptions::new().enforce_header_consistency(true))`.
Validate consistency before selected-part parsing. Inspect names/metadata and
read selected entries directly; never call `extract`, `extract_with_options` or
stream extraction, and never create filesystem paths from entry names.
[ZIP reader source](https://raw.githubusercontent.com/zip-rs/zip2/v9.3.0/src/read/zip_archive.rs),
[ZIP read options source](https://raw.githubusercontent.com/zip-rs/zip2/v9.3.0/src/read/mod.rs).

Reject duplicate/colliding names, unsafe paths, encrypted entries, symlink/special
entries and compression other than Stored/Deflate. Proposed ceilings: 2,048
archive entries, 4 MiB actual expansion per selected XML part and 16 MiB actual
aggregate selected XML expansion. Check declared sizes before reading and count
actual decompressed bytes with a limit-plus-one reader. Never preallocate from
untrusted sizes. Archive construction/metadata processing itself occurs only in
the limited helper, before application code can inspect entry counts.

Use `NsReader::read_resolved_event_into` and resolved namespace URIs, not a literal
`w:` prefix. Bound XML depth to 128, events, attributes, name lengths and text;
reject DTD/custom entities. Only documented standard XML escaping is decoded.
The minimal proposal accepts UTF-8 XML; other encodings must be explicit
unsupported outcomes unless a bounded `DecodingReader` path is implemented and
tested. quick-xml documents the need for that adapter for UTF-16/non-ASCII-
compatible encodings. [namespace reader](https://docs.rs/quick-xml/latest/quick_xml/reader/struct.NsReader.html),
[encoding support](https://raw.githubusercontent.com/tafia/quick-xml/v0.42.0/Cargo.toml).

Count all paragraph elements, including empty paragraphs, in deterministic order
within each selected story. Include table-cell paragraphs. Anchor as
`DocxParagraph { part, paragraph, segment, story_kind, note_id? }`; retain the
package-part identity so paragraph 1 in a header cannot be confused with body
paragraph 1. Read the main story and referenced headers, footers, footnotes and
endnotes as separate stories. Do not fetch external relationships or merge notes
into body sentences without explicit labels. Track comments/embedded objects/
alternate content/text boxes as supported, omitted or unsupported coverage.
Microsoft documents separate stories and paragraph/run/text structure.
[WordprocessingML structure](https://learn.microsoft.com/en-us/office/open-xml/word/structure-of-a-wordprocessingml-document).

Do not silently choose final/original text for tracked revisions. The conservative
initial policy returns extraction-needed for relevant unsupported revision
markup; it may retain diagnostic partial extraction without making it eligible
as fully processed factual evidence. Later revision-aware extraction needs a new
policy version and explicit revision labels. [revision semantics](https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.wordprocessing.insertedrun).

## Worker protocol and lifecycle

One helper handles one document and exits. Resolve the bundled/signed helper by
trusted absolute application path, never the project or PATH. Give it no project
path, parser input or network/service configuration. It performs no model calls.
This process separation is not a claim that OS filesystem/network sandboxing has
been installed.

1. Start a parent deadline and bounded stdout/stderr drains immediately. Exchange
   a small protocol-version/nonce/control frame; it contains no document bytes.
2. Measure only the owned child's baseline VM. The retained experiment used a
   parent-side measurement; the production measurement API/tool remains to be
   selected and tested. A fixed absolute `ps` invocation, without a shell, with
   only the owned PID and bounded output/deadline is an implementation option.
3. Child installs AS, CPU and zero-core limits through safe rustix
   `setrlimit(Resource::..., Rlimit { current, maximum })`, reads them back using
   `getrlimit`, and emits an ACK containing nonce, protocol/build version,
   requested/effective limits and policy ID. No parser code runs before this ACK.
   Parent checks every required field. Any refusal, timeout or mismatch means
   no document input and an explicit resource-unavailable outcome.
4. Only then send a fixed-size/bounded header containing format, byte length and
   expected raw SHA256, followed by exactly those retained bytes. The worker
   recomputes their hash before parsing. No source path is reopened by the worker.
5. Return a bounded length-prefixed result with raw hash, extractor/policy version,
   typed units, units/extraction digest, coverage and explicit outcome. Refuse
   oversized lengths before allocation, excess/trailing output, nonce mismatch,
   malformed JSON, incorrect digests and unexpected exit status. Do not treat
   partial stdout before a crash as a completed extraction.

The deadline includes a blocked stdin writer and output drains. Cancellation,
output overflow, CPU termination, protocol errors and timeout kill the owned
child when still alive and always reap it. Do not leave parser work in a detached
blocking task. Stderr is bounded diagnostic data and must not log source contents.

## Separate binary extraction provenance; preserve UTF-8 compatibility

Keep existing `TextSource`, its UTF-8/transcript verification and old receipts
unchanged. Do not call `TextSource::capture(extracted_text)` for a binary source:
that would record derived text as the original and lose the PDF/DOCX binding.

First retain the binary through the existing raw-only source receipt
(`ReceiptBody.text == None`) and content-addressed raw object. A separate,
versioned `ExtractedSource` envelope should contain:

- raw receipt ID, source ID, origin/format, raw-object SHA256 and raw byte length;
- extractor name/exact version, extraction-policy ID and protocol version;
- typed ordered units with page/paragraph anchors and exact UTF-8 text;
- coverage/outcome, deterministic units digest and extraction version.

Compute `units_digest` from canonical serialization of ordered anchors and exact
unit text. Compute `version` from a domain/schema tag, source ID, raw receipt ID,
raw hash, extractor/version, semantic policy ID, units digest and coverage/outcome.
Do not include a changing wall-clock time or runtime PID in the content version.
Resource-profile identity can be recorded separately and included when it changes
the admitted extraction semantics.

Publish the envelope as a content-addressed object, followed by a separate
append-only extraction receipt linking the immutable raw-only receipt, envelope
object hash/version and the checked worker build/policy/resource evidence. Do
not mutate the original raw receipt to attach text. Receipt publication is last;
an orphan object grants no evidence authority. Successor extractions preserve
earlier records. Unsupported/empty/limited outcomes also remain durable and never
become successful text merely because an envelope exists.

Replay performs bounded descriptor reads, validates the existing raw-receipt
chain/checkpoint and extraction-receipt chain, recomputes receipt/object hashes,
and checks source/origin/format/hash/length consistency. It validates the envelope
schema, unit ordering/anchor grammar/coverage/budgets, recomputes units digest and
version, and checks allowed extractor/policy identities. It does **not** execute
PDF/ZIP/XML parsers on reopen, citation resolution or ordinary prompt assembly.
Re-extraction is a new bounded helper job. Hash consistency establishes retained
byte identity and recorded provenance; it does not independently prove extraction
semantics or protect against replacement of every trusted authority root.

## Packet-authorized citations

The Engine constructs an immutable review input packet from validated current
inventory and extraction receipts. The packet explicitly lists source ID,
version, raw receipt ID, extraction receipt/envelope hash, and the exact supplied
unit IDs/anchors/text digests. The model cannot select which retained versions
are current or expand this population by naming an object/receipt path.

Keep the existing citation shape (`source_id`, `version`, one-based `unit`,
`quote`) compatible. Resolve it through the Engine's packet, then its validated
UTF-8 or binary-extraction representation. Check packet membership first, exact
version/unit binding and nonempty verbatim quote containment with existing
per-claim citation/quote limits. A quote in a different retained source, another
page/paragraph, or an unprovided unit is insufficient. Bounded selected unit
subsets retain original unit IDs; never renumber them after packet truncation.

Historical citations remain resolvable for viewing, but historical existence does
not authorize their use in a new draft. Packet construction and pre-publication
freshness checks determine eligibility and current source versions. Bind the
packet digest to the review ledger and revalidate its exact receipts/source
versions before accepting a proposal. Blind review still decides whether the
verified excerpt supports the claim; citation validity alone cannot turn an
inference into a fact or bypass human approval of canonical changes.

## First meaningful fixtures and remaining uncertainty

Use actual two-page Unicode text PDF, image-only PDF and mixed text/image PDF;
malformed/encrypted/decompression-heavy PDF; DOCX with empty/body/table paragraphs,
referenced headers/footnotes, alternate namespace prefixes and revisions; duplicate,
header-mismatched, encrypted and expansion-heavy ZIPs. Assert exact raw receipt
binding and page/paragraph units, plus explicit unsupported/incomplete states.
Use fake helpers for missing/incorrect ACK, wrong raw hash, stall, crash, excessive
stdout/stderr and trailing frames; prove kill/reap and no accepted extraction.
Add replay-with-parser-unavailable and packet-forged/historical-unit citation
negatives. Boundary fixtures must exercise actual byte/expansion counters.

The exact pins are source-verified proposals, not yet compiled here. Extraction
quality, the production VM measurement mechanism, packaged helper lookup/signing,
supported DOCX story/revision coverage and resource profiles on other platforms
remain implementation/fixture questions. Reuse the existing resource evidence;
do not repeat those probes merely to restate the measured macOS result.

## Follow-up: measuring the owned worker's VM baseline

Primary-source follow-up on 6 November 2026; no new processes were probed or
measurement dependencies installed for this follow-up. Neither `libproc` nor
`sysinfo` is in the inspected qboot lockfile/cache. For this slice, use bounded
trusted `/bin/ps` on macOS and bounded procfs reads on Linux. This needs no new
measurement crate or qboot-owned unsafe code.

The reasonable safe API alternative is `libproc = "=0.14.11"` (MIT):
`libproc::proc_pid::pidinfo::<libproc::task_info::TaskInfo>(pid, 0)` returns a
`Result`, and `pti_virtual_size` is the value to investigate. Its public API is
safe for that built-in type. However, the official manifest/build script adds
bindgen/libclang and generates bindings against the macOS SDK. Adding that native
build dependency for a single startup measurement is unnecessary for the bounded
`ps` design. Do not infer that an in-process syscall can be cancelled by timing
out its blocking thread. [libproc API](https://docs.rs/libproc/latest/libproc/proc_pid/fn.pidinfo.html),
[official manifest](https://raw.githubusercontent.com/andrewdavidmackenzie/libproc-rs/master/Cargo.toml),
[official build script](https://raw.githubusercontent.com/andrewdavidmackenzie/libproc-rs/master/build.rs).

`sysinfo` also offers safe `Process::virtual_memory()` in bytes, but current
0.40.1 is a much broader dependency and documents Rust 1.95 as its MSRV. It is not
recommended solely for this measurement. Its documentation independently warns
that modern macOS processes can report hundreds of gigabytes of VM.
[sysinfo API](https://docs.rs/sysinfo/latest/sysinfo/struct.Process.html#method.virtual_memory),
[sysinfo crate/MSRV](https://docs.rs/sysinfo/latest/sysinfo/).

For macOS, wait for the dedicated worker's bounded ready-for-limits message, then
spawn `/bin/ps` directly with separate literal arguments:
`["-o", "vsz=", "-p", child.id().to_string()]`. No shell, PATH lookup, user PID,
project command, or document/source path participates. Use `env_clear()`,
`LC_ALL=C`, null stdin, piped outputs and a trusted fixed working directory such
as `/`. The empty header spelling is documented; `-p` selects the exact PID.
[Apple ps manual](https://raw.githubusercontent.com/apple-oss-distributions/adv_cmds/main/ps/ps.1).

Treat the result as successful only after a zero exit status, bounded EOF and
exactly one positive ASCII decimal value surrounded by permitted ASCII
whitespace. Refuse an empty value, sign, extra token/line with another value,
overflow, nonzero exit, diagnostic failure or expired deadline. Proposed
measurement-specific bounds are one second, 256 stdout bytes and 4 KiB stderr;
these are conservative policy values, not measured latency guarantees. Drain both
pipes concurrently; do not use unbounded `Command::output()` or
`wait_with_output()` and then apply a cap after allocation.

Apple's `print.c::vsize` prints integer `virtual_size / 1024`: the output unit is
1,024 bytes, rounded down, not decimal kilobytes or raw bytes. Use checked
arithmetic, for example `baseline_upper = (vsz_kib + 1) * 1024`, then add the
policy headroom and, if needed, round upward to a validated OS page size. The
extra 1 KiB safely covers the printed truncation. Apple's older implementation
also contains a conditional adjustment of legacy shared-region mappings; thus
this is the system ps observation used by the retained host experiment, not a
universal promise of exact unadjusted Mach VM accounting. Limit installation,
readback and independent budgets remain mandatory.
[Apple formatting source](https://raw.githubusercontent.com/apple-oss-distributions/adv_cmds/main/ps/print.c),
[Apple task measurement source](https://github.com/apple-oss-distributions/adv_cmds/blob/main/ps/tasks.c).

Retain ownership of the worker and measurement children through the protocol;
never accept a PID taken from source content. A live/unreaped owned child avoids
ordinary PID-reuse ambiguity. On any measurement failure, send no input, close
the worker's control channel, terminate owned processes as needed and reap them.
Both can be spawned into their own process group using stable safe
`CommandExt::process_group(0)` (stable since Rust 1.64). Safe rustix 1.1.5
`kill_process_group(Pid, Signal::KILL)` is available with feature `process`; derive
the group only from the owned child and reject PID/group values 0 or 1. Signal
only an owned group whose lifecycle is still retained, never an arbitrary stored
numeric PID after its ownership has ended. Group cleanup does not install an OS
sandbox. The existing runner uses process groups, but a new startup measurement
must retain its own deadline and output caps.
[standard-library process-group API](https://doc.rust-lang.org/stable/src/std/os/unix/process.rs.html),
[rustix group signalling API](https://docs.rs/rustix/latest/rustix/process/fn.kill_process_group.html).

On Linux, prefer a bounded read of `/proc/<owned-pid>/stat` (or `/proc/self/stat`
inside the trusted waiting worker): field 23 `vsize` is already bytes. Field 2
`comm` is parenthesized and may contain spaces; do not index the entire record by
splitting on whitespace. Validate the PID, locate the closing parenthesis and
parse the subsequent fixed-position fields; reject zombie/dead status and zero
or overflowing values. A 16 KiB input cap is a proposed bound. `statm` is an
alternative: its first field is total program size in pages, so use a safe OS
page-size API and checked multiplication; never assume 4 KiB. Do not use its
resident/shared values as exact RSS controls. Missing/inaccessible procfs is an
explicit unavailable measurement, not permission to run without limits.
[Linux stat fields](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html),
[Linux statm units](https://man7.org/linux/man-pages/man5/proc_pid_statm.5.html).

The production worker can depend on qboot-core's evidence/protocol types plus
parser dependencies. Core/app must not depend on the parser crate. The parent
measures the waiting dedicated binary, not the UI process. After measuring, it
sends the bounded limit settings; the worker installs/readbacks them and returns
the nonce-bound limits ACK before any raw document bytes. The retained study's
VM-relative allocation/CPU results can be reused, while a packaged-worker
integration fixture must verify this exact measurement-to-ACK sequence.

## Follow-up: newly available ZIP 9.4.1 and flate2 1.1.11

Comparison on 6 November 2026, before root workspace pinning. Retain the reviewed
`zip = "=9.3.0"` and `flate2 = "=1.1.10"` proposal for this reader-only extraction
slice. The newer releases contain real changes, but no inspected change requires
expanding the dependency update for the selected decoding paths. Revisit this
decision if qboot uses decoder reset, gzip, compression/write-side decoders or
the new ZIP iterable/owned-entry API. This is an applicability decision, not a
claim that older releases have no defects.

Cargo's isolated preflight at
`/tmp/qboot-m11-extractor-dependency-preflight/` fetched the exact proposed pins;
root Cargo files were not changed by this research. The local official Cargo
sparse-index records report ZIP 9.4.0 published 5 November 2026 14:48:14 UTC,
ZIP 9.4.1 on 6 November 04:33:19 UTC, and flate2 1.1.11 on 6 November 09:20:41
UTC; none was marked yanked. Their MSRVs remain Rust 1.88 for ZIP and Rust 1.67
for flate2. These publication facts also explain why some web release/tag pages
were not yet available when checked.

ZIP's primary release notes and published source changelog agree: 9.4.0 adds
`ZipIterable::files_with_reader`; 9.4.1 adds `OwnedZipFileEntry` and replaces
some fixed-size vectors with boxed slices. The source comparison includes reader
metadata/type refactoring and disabled legacy-decoder storage refactoring, but
no identified security/decompression fix needed by qboot's selected
`ZipArchive` plus Stored/Deflate reads. The checked maintainer advisories do not
identify a new 9.3.0 issue fixed by these releases. Do not enable new APIs or
archive extraction merely to use the newest release.
[ZIP 9.4.0 release](https://github.com/zip-rs/zip2/releases/tag/v9.4.0),
[ZIP 9.4.1 release](https://github.com/zip-rs/zip2/releases/tag/v9.4.1),
[maintainer advisories](https://github.com/zip-rs/zip2/security/advisories).

For flate2, the newly published official crate archive was readable even though
the corresponding release/tag pages were unavailable. Its changelog records
gzip header/read-error handling, write-side incomplete-stream rejection,
writer output draining/flush/hang fixes and decompressor reset hardening. Source
comparison against cached 1.1.10 found no change to the shared `zio::read`
decoding function. The changed miniz reset call explicitly selects `FullReset`;
the isolated preflight already locks miniz_oxide 0.9.1, whose existing `reset`
implementation itself delegates to `FullReset`.
[official flate2 1.1.11 source archive](https://static.crates.io/crates/flate2/flate2-1.1.11.crate),
[published source commit](https://github.com/rust-lang/flate2-rs/commit/cd06529164c5447958f309e649ffe6c9d6329865),
[maintainer advisory page](https://github.com/rust-lang/flate2-rs/security/advisories).

Applicability was checked against the exact fetched parser sources: lopdf 0.47.0
uses fresh `flate2::read::ZlibDecoder` and fallback `read::DeflateDecoder` in
`src/object.rs`; ZIP 9.3.0 constructs a fresh
`flate2::bufread::DeflateDecoder` in `src/compression.rs`. These paths do not use
the changed write-side/gzip/reset functionality. A future worker should preserve
this fresh-decoder-per-stream/entry behaviour. This conclusion also depends on
the effective minimal feature graph; check the helper build graph after adding
its qboot-core dependency rather than assuming workspace builds cannot unify
another compression backend.
[lopdf decoding source](https://raw.githubusercontent.com/J-F-Liu/lopdf/v0.47.0/src/object.rs),
[ZIP decoding source](https://raw.githubusercontent.com/zip-rs/zip2/v9.3.0/src/compression.rs).

For reproducibility, both newer published archives were read into bounded
in-memory buffers, checked against the official local Cargo index checksums and
inspected without filesystem extraction or executing their code:

| Archive | SHA256 | Source commit from `.cargo_vcs_info.json` |
| --- | --- | --- |
| flate2 1.1.11 | `626d4928326b646e70f65ed36fc7cf9f206bdb68a0019ee7c6b4709da4e084c4` | `cd06529164c5447958f309e649ffe6c9d6329865` |
| ZIP 9.4.1 | `23f17fbc870bfac28c6228aed7d6e6df352e26bf7015c4313727e16a7a01ce5e` | `96e8cce6ab095ae8364eb292d5dbcee5371d5e19` |

Download admission was capped at 2 MiB for flate2 and 4 MiB for ZIP; inspected
members had explicit size bounds. The ZIP archive came from the official
[9.4.1 source archive](https://static.crates.io/crates/zip/zip-9.4.1.crate).
No additional parser build, extraction success or runtime safety result is claimed
by this release comparison. The worker's actual malformed-input and output-limit
fixtures remain required for either version choice.
