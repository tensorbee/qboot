# Safe initialization and write provenance

6 November 2026. This checkpoint implements successful-write evidence for new
projects. It does not complete the trusted artefact catalogue or change how older
documents are classified. Exact final source/binary hashes and validation results
are recorded in `manifest.json` and `ci-final.log`.

Initialization renders a bounded create/keep/append plan before data publication.
Fixed configuration, stores, views, prompt and schema paths must be absent. Existing
ordinary template files remain untouched and unowned. A collision, linked parent,
non-ordinary target, oversized capabilities file or invalid receipt population
stops before project file writes. New files use descriptor-relative exclusive
creation; script permission bits are set on staged descriptors before publication.
A destination created after preflight cannot be overwritten.

Existing `.gitignore` files retain their append behaviour. Bounded reads reject
links and additional hard links. A held append descriptor preserves the user prefix
and appends only the planned missing-line suffix. Concurrent replacement/content
changes are explicit conflicts, never newly adopted bytes. The operation follows
[Rust's append semantics](https://doc.rust-lang.org/std/fs/struct.OpenOptions.html#method.append);
it is not a conditional replacement operation or a security-coverage check for
Git ignore rules. Existing negations and lower-level rules are not audited here.

A private pending record is durable before append. An uncertain append retains it
and prevents blind retry; it is removed only after successful receipt publication.
This is not a multi-file initialization transaction. An I/O failure after creation
begins can leave partial files, possibly including a config marker. No automatic
partial-initialization recovery is implemented or claimed. A cleanup error can
leave a completed receipt and pending marker requiring inspection.

`.qboot/knowledge/init.json` retains the exact planned hashes of successfully
created files, explicit executable scripts, kept paths and append before/suffix/
after hashes. Kept and amended files are not adopted as wholly qboot-owned. The
record is validated and encoded before any data writes and published after created
outputs still match. Later edits, including Git-hook edits, do not refresh the
recorded write hashes. Receipts are local integrity records, not authenticated
history or human approval of requirements.

The loader uses bounded no-follow reads and rejects changed digests/encoding,
invalid or virtual paths, overlapping populations and invalid executable members.
Missing evidence stays missing; matching templates or generated headers cannot
manufacture it. Returning expected hashes requires receipt validation.

The red evidence covers overwritten originals, linked-parent writes, absent
provenance, virtual-path admission and publication before invalid-plan rejection.
Two deliberate mutation logs show that tests reject a disabled append conflict
guard and disabled receipt-path validation. Positive tests retain prefixes/newlines,
kept files and executable modes, preserve concurrent writer bytes, reject late
collisions, keep old expected hashes after edits and prevent blind append retry.
The generated Rust skeleton still passes G12 in its isolated workspace.

Next: record accepted document/diagram outputs, project verified approval membership
without recomputing it, and connect a trusted catalogue across canonical enumeration,
parsing, badges and intake. Catalogue/receipt versions must be watched and bound to
model-call/publication inputs when they become authorities. The legacy-document
adoption choice remains pending. The real Sprint 0 pilot stayed stopped; no
current-project Git commit, merge, tag or push was performed.
