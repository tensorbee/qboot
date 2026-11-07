# Isolated playback producer: predecessor checkpoint

This is unfinished M11 engineering based on `f09d925`, outside the qualified app
worktree. It does not activate production generation/typed input and is not a
real-Qwen or desktop qualification. The original SMTP pilot remains stopped.

The actual Engine test first creates a reviewed interview, submits/analyses an
answer, closes the interview with an explicit reason and invokes Playback with a
normal mock author. `playback-generation-red.log` reaches the real missing
provenance failure; the first command attempt failed to create its log destination
and did not execute a test. `playback-first-green.log` then passes the real case.

The predecessor protocol retains the actual diagram_set review kind, exact diagram
and question buffers, IDS, metadata, predecessor histories/notes and original Drawn
outcome. Empty question sets retain a genuine canonical snapshot without making
placeholder pairs. Source paths are explicit; a layer playback cannot claim story
wireframe authority. Existing foreign history destinations stop before another
model call. Dropped diagrams initially stop before any write; that restriction is
being replaced by the separately tested guarded-removal continuation.

`playback-recovery-controls.log` passes 31 focused controls. The first redraw run
contains two fixture mistakes (an unprefixed element ID and a renamed mandatory
context diagram), so it is not valid evidence for those two intended checks.
`playback-history-controls.log` is a compilation failure from two admission-test
call sites after a scoped API extension. Corrected `playback-history-final-controls.log`
passes 34 controls, including 14 initial-publication and 13 retained-redraw boundaries,
empty/retry behavior and history collisions. These failures remain unchanged.

`core-regression.log` passes all core suites, including 420 unit tests. The first
isolated lint run omitted checked-in `clippy.toml`; it is not a pass. With the exact
unchanged repository configuration restored, `clippy-with-repository-config.log`
passes strict lint in 14.92s. Test-lint rules were not changed.

The 753-input `pre-removal-source-manifest.json` includes `clippy.toml` and
`rustfmt.toml`, which the original curated 751-file copy omitted. The four changed
source files are retained byte-for-byte in `pre-removal-source.tar.gz` and as a
reviewable `pre-removal.patch`. Restore the complete Git baseline `f09d925`, then
apply the patch in an isolated checkout. Do not construct a full workspace by
copying only the old curated manifest. `pre-removal-portability.json` verifies the
archive's bytes and identity. No integration/full-CI/native proof is claimed.

Continue with `../playback-removal-continuation/`; its later sources supersede this
predecessor and must receive their own regression and integration validation.
