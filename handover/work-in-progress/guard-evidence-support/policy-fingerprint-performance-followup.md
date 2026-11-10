# Possible immutable policy-hash cache — investigate after the current gate

DesignInputs::capture (crates/qboot-core/src/execution.rs) repeatedly hashes the
compiled include_str! source population and built-in schemas before adding live
project configuration, prompt contents, lenses and project-file hashes. These are
different freshness domains. A process-local OnceLock of only the immutable compiled
source/schema hash entries may reduce repeated review/replay cost. This is an
inference from code inspection, not a measured diagnosis or implemented improvement.

Do not cache approvals, qboot.toml policy, model budgets, project prompts, lenses,
CONVENTIONS/lessons/check scripts, registries or observed bytes/modes. Those must be
re-read at every existing boundary. The final policy serialization and all resulting
keys/values must remain exact for the same build/input. The execution.rs self-source
hash changes with any implementation edit; do not claim equality to an older binary.

Before implementing, profile the owned fixture and isolate the cost. Validate an
independent uncached calculation against the cached result, warm the cache and then
change project policy/prompt/file/mode to prove current-source refusal still occurs.
Keep existing outside-change and source-bound native controls, and use actual source
faults against live-input freshness if any caching change is retained. This must not
turn into a global cache of mutable project state or relax a validation boundary.
