# Candidate small Qwen coding task: immutable schema-validator reuse

Observed source: crates/qboot-core/src/planning/artifacts.rs, function schema,
currently calls SchemaStore::builtin for every validation. The private FeatureCritic
already uses OnceLock for its immutable builtin store. No change is implemented here.

Inference: repeated parent/record validation may pay repeated schema-compilation
cost. The eight-control run took 321.33s, but that is not attribution or a benchmark;
it includes complete parent/replay controls and machine contention. Measure the
isolated repeated-validation cost before claiming a speedup.

Potential bounded task: reuse the same immutable builtin validators while preserving
all returned validation issues, existing stage semantics and source-version rules.
This is compiled schema caching, never hidden model conversation or stale project
state. Do not cache project inputs or freshness decisions. Unknown-schema behaviour
needs a separate explicit fail-closed audit; avoid mixing it into a pure performance
change. Review actual Qwen edits and rerun relevant admission/negative controls.
This note creates no execution, guard-promotion or plan authority.
