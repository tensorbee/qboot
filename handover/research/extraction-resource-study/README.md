# Extraction worker resource study

Bounded local research on macOS 26.6.2 ARM64 / Darwin 25.6.0, requested as part
of parallel implementation research. Original evidence:
`/tmp/qboot-rlimit-study.sCVctN`. `manifest.json` records the copied file hashes.
This is research evidence, not the application's extraction implementation.

The tiny Rust process had roughly 415 GiB of virtual mappings with about 1.6 MiB
RSS. Absolute AS limits of 64/256/512 MiB and 1 GiB failed with EINVAL. A 1 TiB
limit installed, but its enforcement was not tested at that size. DATA limits of
64/256 MiB also failed; DATA 1 TiB installed without an enforcement test.

Limits at the measured child's baseline VM plus 32/64/96 MiB installed, read back,
and refused the next 8 MiB allocation after exactly that much memory had been
allocated and touched. Each probe independently stopped at 128 MiB regardless of
whether an OS limit worked. CPU soft 1 second / hard 2 seconds terminated the
owned child with SIGXCPU at about one second. Parent timeouts bounded every child;
all were reaped. The baseline sleeper was explicitly terminated by its owner.

This supports testing a worker readiness/limit-acknowledgement protocol with
VM-relative headroom on this host. It does not prove an absolute RSS bound,
extraction correctness, an OS sandbox or behaviour on older Macs. Installing a
limit successfully is insufficient evidence of enforcement. Runtime safeguards
must keep CPU, wall time, input and output limits independently effective.

The helper uses safe `rustix` APIs and forbids unsafe code. It is a throwaway
research program, not a tool exposed by qboot or executed on project sources.
For reproduction, copy this directory outside the qboot workspace before building
with its retained Cargo.lock; the copied manifest is preserved verbatim from the
standalone experiment.
