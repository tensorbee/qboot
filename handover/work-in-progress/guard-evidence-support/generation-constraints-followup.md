# Bounded generation constraints — follow-up, not implemented

The existing model client supports chat_json_with_schema_view and separately keeps
canonical validation and full native request limits. Its SchemaView is currently a
Copy enum of two fixed static policies: ClassificationLiteral and CriticRefusal
(crates/qboot-model/src/schema_view.rs). It is not a generic dynamic-schema API.
Do not claim that current Guard calls already constrain output to the actual corpus.
They use the canonical integer bound and independent actual-corpus admission.

If fresh evidence-support trials show mechanical copying/ID failures, add a bounded,
engine-selected Guard-only constraint variant: the exact requested field, the actual
available original source IDs. The v9 Engine-derived reviewedClaim removes the
model claim-copying task; do not reintroduce claim_quote as a generated constant. Canonical schema and all source/semantic
checks stay authoritative. The constraints cannot choose a verdict, reduce source
context, change budgets, or authorize approval/execution. Count full generated
schema material in the native cap. Preserve/reconstruct the policy and constraint
hashes with actual raw calls and source/candidate/primary bindings.

This requires deliberate client/log API work: dynamic IDs/claim data cannot inherit
the current Copy-only static enum casually. Use a closed typed policy with strict
bounds and refuse schema/role mismatches. Verify genuine runtime reds for an unknown
ID, wrong field, forged retained constraints, canonical-validation
bypass and input/attempt ceilings; check native and non-native provider paths.
A grammar helps mechanical reliability; it does not establish evidence support.

Any evidence-only primary correction must reuse original attempts/transport left:
ChatResult exposes attempts and transport_retries, and client.attempt_budget plus
chat_json_with_attempt_budget already exists. Reuse the critic_refinement pattern
for actual response/correction/logical derivation, never rewrite primary output or
reset its original limits. The current support gate deliberately does not yet enable
that compound correction protocol. M11 is open and whole-feature Qwen proof remains.
