# Backend schema visibility and the next output contract

Research only, read 9 November 2026 while the application source is frozen for CI.
These upstream pages are moving documentation, not qualification of the installed
Ollama build or Qwen model. No runtime setting, temperature, schema or prompt was
changed during this research.

The [upstream llama.cpp grammar guide](https://github.com/ggml-org/llama.cpp/blob/master/grammars/README.md)
says a grammar constrains output without showing the schema to the model. It also
lists limitations for combinations of properties and unions, uniqueness, negation
and conditionals, and advises inspecting/testing generated grammars. Its warning,
“Unsupported features are skipped silently,” is relevant to capability qualification.
These statements describe upstream documentation, not measured local behaviour.

[Ollama's structured-output documentation](https://docs.ollama.com/capabilities/structured-outputs)
recommends including schema information in the prompt, shows application-side
validation, and documents response_format for its compatible API. It does not
establish that every qboot constraint is enforced by the installed runtime.

My inference for qboot: a native output grammar and a model-visible task contract
are separate responsibilities. Our planner clarification named behaviour[].traces
and new:<path> explicitly; that fresh trial passed the mechanical checks which had
previously failed. That observation supports the approach but is not a controlled
claim that the prompt alone caused the improvement.

Before changing backend handling, run instance-bound probes after CI: exclusive
fix-versus-question branches, exact enum choices, required fields, forbidden extra
keys, length bounds, uniqueness and complete-output termination. Keep the actual
backend/model/settings, strict schema, server projection, exact requests and raw
responses. Do not infer support from valid JSON or a profile name.

Consider a compact engine-owned output contract that names exact fields and their
meaning: candidate-only quotations with adjacent context for short defects, fix OR
question, exact offered recommendation, separate impact/reason, and proposed versus
verified claims. Measure the whole request including native schema and retry data.
Copying an entire schema into the prompt may exceed the unchanged 6,000-token cap.

If annotations are removed from a server projection, preserve their needed meaning
in visible instructions, prove validation constraints unchanged, and test each actual
backend. This is a proposal, not permission to remove instructions or rely on a
permissive server grammar. Strict local schema/evidence admission stays mandatory.

This complements [bounded critic admission](bounded-critic-admission-next-20261109.md);
it does not solve the observed 6,639-token correction request by itself. No new
whole-feature, compiler, model-default or frontier-quality qualification is claimed.
