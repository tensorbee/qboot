# Effective verification configuration

Primary-source research checked on 9 November 2026, while the scoped-reviewer trial
was running. This is a follow-up implementation proposal, not a runtime capability.

The [rustc code-generation reference](https://doc.rust-lang.org/rustc/codegen-options/index.html#overflow-checks)
defines the explicit overflow-check switch. The [Cargo profile reference](https://doc.rust-lang.org/cargo/reference/profiles.html#overflow-checks)
says profiles can be changed through the workspace manifest and overridden by
configuration or environment. Therefore the design inference is to bind the
effective flags rather than accept a debug/release label as proof.

The [Cargo configuration reference](https://doc.rust-lang.org/cargo/reference/config.html#buildrustflags)
also describes ancestor and home configuration discovery. A disposable compiler
check must account for configuration outside the copied project, while preserving
the approved confinement policy. Proposed approach: a clean controlled tool home,
explicit allowed environment/flags, source/runtime hashes, captured actual compiler
argv, and per-variant exact test enumeration with a nonzero required population.
This is an engineering inference; these sources do not establish qboot enforcement.

A contract-dependent runtime canary may detect that a variant is ineffective, but
it must be independent of the implementation under review and may not silently
replace required tests. Unknown settings, unrun tests, skipped or zero-test runs
and an unavailable confined runtime remain unresolved. Native compiler/process-tree
qualification and the reviewed planning representation must be implemented first.
