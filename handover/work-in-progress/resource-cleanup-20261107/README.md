# Development resource cleanup, 7 November 2026

Removed nine stopped qboot validation containers with docker rm --volumes. None
had associated volumes. Removed four unused qboot image tags and 20.78 GB of
dangling build cache. No running container or unknown/data volume was removed.
The unrelated Compose project's PostgreSQL service remains running and healthy.

Docker reports images 72.17 GB -> 15.43 GB; writable containers 47.75 GB -> 237.2 MB;
build cache 20.86 GB -> 80.25 MB. Shared layer accounting is not additive. Host
available space increased from roughly 759 GiB to 870 GiB. Detailed inventory and
removal results are retained alongside this note.

Git has one registered worktree, the active qboot tree. No stale worktree was
found, and no worktree/code/evidence/pilot/bundle was deleted. Future validations
must rebuild local Docker images rather than assuming the deleted cache exists.
Continue inspecting and reclaiming obsolete task resources as requested.

The resume inventory found eight containers belonging to other projects and no
qboot container to remove. Current validation created no Docker stack or worktree.
Temporary source-proof trees, frozen model probe and both CI scheduling wrappers
were removed after their checks. Preserve the active build caches and evidence.
