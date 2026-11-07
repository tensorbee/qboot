# Reviewed Sprint 0 proposal and approval checkpoint

5 November 2026. This is checkpoint evidence, not completion of expanded M11.
The source/binary hashes and toolchain are in `manifest.json`.

`ci-final.log` is the passing full run: 233 core unit tests, 14 code-loop and six
proposal/replacement integrations, 42 Vitest and 212 browser/performance checks,
plus the other Rust, snapshot, binding, lint, formatting and schema checks. It
finished in 357.2 seconds. `linux-final.log` passes the corresponding focused
workflow and publication recovery cases on Ubuntu 22.04 in the existing local
image, without network access and with repository source mounted read-only.

`red-before-implementation.log` demonstrates that model review formerly activated
an unapproved plan. `retained-ledger-red.log` demonstrates that clearing a retained
test ledger formerly weakened its protection map. Their assertions remain in the
expanded integration suite; `retained-ledger-green.log` and final CI pass them.

`native-build.log` records the 2m14s/20.37 MiB macOS development app. The initial
strict bundle check found missing resource-signature metadata. The exact repair was:

```sh
codesign --force --deep --sign - --preserve-metadata=entitlements,requirements,flags,runtime target/release/bundle/macos/qboot.app
codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/qboot.app
```

The local ad-hoc signing and successful verification logs are included. This is
not a Developer ID signature or notarized release. The final bundled executable
hash includes that signature. No app was force-closed or native interaction claimed.

Earlier failed CI attempts are retained separately: a missing cargo-insta PATH,
two stylesheet blank-line lint errors, and a preview screenshot's browser-generated
scroll difference. The final run uses the existing cargo-insta 1.49.0 directory
in PATH; stylesheet lint was fixed, and the screenshot scroll position was made
explicit. No check was skipped or weakened. Earlier focused logs are checkpoints;
`ci-final.log` and `linux-final.log` cover the final implementation.

The real pilot, its failed AC00 run and pending candidate were not modified.
Feature LLD/microtasks, skill/guard registries, knowledge/extraction/UI and sprint
review/closure remain unfinished; see `handover/M11-EXECUTION-PLAN.md`.
