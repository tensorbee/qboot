# Watcher and repair confinement checkpoint

This checkpoint hardens existing file watching and editor repair before knowledge
intake is connected. It does not expose document import, binary extraction or the
guided source-to-draft conversation. See `manifest.json` for the final source and
binary hashes, test counts and validation results.

The native watcher disables recursive link following. Raw document events,
ancestor changes, watch errors and queue overflow invalidate the source observation
before debounce. A bounded descriptor-relative metadata census replaces content
polling: it records inode/type/mode/size and nanosecond modification/change times,
without opening ordinary-file contents or traversing links. It detects same-size
edits with restored mtime, executable-mode changes and replacement files.

The native queue holds 256 messages; a batch holds at most 4,096 paths. The census
admits 20,000 entries and depth 32, and watches only current workflow state and
active editor-repair artifacts in private history. Incomplete observations preserve
the previous complete map. Internal readiness distinguishes not watching, starting,
ready and degraded; only a successful census restores readiness. A generation
stamp alone still cannot establish complete live sources or trusted ownership.

Notification content comparisons use confined reads, at most 32 MiB per file and
64 MiB of admitted comparison work per batch. Errors consume their admitted
allowance; partial files never enter the hash cache. These limits are separate
from Project loading and knowledge scanning. This is not a global CPU, memory or
filesystem-work budget for the app, nor an OS sandbox.

Pending artifact, repair-context and recovery-cache reads now reject linked or
over-budget files. Write tags compare already observed hashes instead of reopening
paths. Ordinary accepted-change removals use held directory descriptors, so linked
parents cannot redirect deletion. Editor repair records the actual bytes present
when enabled and schedules checks independently of the advisory file-hash cache.
One worker per registration coalesces notifications, retaining changes that arrive
during a check. Registration witnesses keep old workers from consuming a replacement
repair. Final baseline checks serialize with other commands. Duplicate or metadata
notifications do not resume an unchanged candidate; an in-flight stale cache update
cannot hide a genuine later edit.

The red logs demonstrate outside pending reads, outside repair context, unchanged
candidate retries, linked-parent removal and the stale-cache ordering failure.
`budget-mutation-red.log` and `baseline-mutation-red.log` deliberately disable their
respective guards and demonstrate that the tests catch the regression.
`in-flight-cache-red.log` adds a barrier-controlled concurrent cache update;
`coalescing-mutation-red.log` and `registration-mutation-red.log` verify the worker's
resource and registration boundaries. The earlier `ci-before-cache-followup.log`
and `ci-before-worker-followup.log` passed before those final refinements;
`ci-final.log` is the final verification. Sandbox startup failures are not
used as behavioral red evidence.

The renewed native binary uses local ad-hoc signing with strict bundle verification;
no Developer ID, notarization, renewed native interaction or older-device acceptance
is claimed. Linux tests run in an isolated existing image with no network and
read-only source mounts. The real pilot remained stopped and its pending candidate
was not changed. No current-project Git commit, merge, tag or push was performed.

Next is the trusted artefact catalogue described in
`../trusted-artifact-catalogue-design.md`: separate canonical membership from byte
ownership, protect pre-existing init documents, record actual accepted outputs,
then connect ownership and complete source reconciliation to reviewed cited drafts.
