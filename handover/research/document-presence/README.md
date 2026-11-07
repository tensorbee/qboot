# Document-presence backend checkpoint

5 November 2026. Full CI passes in 273.6 seconds: 246 core unit cases, all other
Rust/integration/snapshot/binding/schema checks, 42 Vitest and 212 browser/performance
checks. Linux passes 17 store/presence unit cases and 32 knowledge, presence, scanner,
store and transcript integration cases. See `manifest.json` for exact source and
final bundled executable hashes.

The five red logs preserve the initial missing operation, budget admission,
superseded receipt, lost presence predecessor and damaged capture predecessor
failures. Final CI includes their expanded regressions. The private batch has a
counter-based complexity guard and mid-batch receipt/object corruption controls.

The native app renewed in 2m00s, 20.37 MiB. Local ad-hoc signing and strict signature
verification logs are included; no Developer ID/notarization or renewed native
interaction claim is made. This checkpoint does not expose knowledge intake or
provide PDF/DOCX extraction. Engine ownership/raw watcher integration and the
source-to-cited-draft conversation/UI remain pending. The real pilot stayed stopped.

`document-presence-design.md` in the parent directory describes authority, limits,
recovery, external head anchors, no-change observation stamps and remaining work.
