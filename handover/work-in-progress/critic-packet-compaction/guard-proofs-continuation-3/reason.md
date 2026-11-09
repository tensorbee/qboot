Qualified ACs are never discovered by the current source ID tokenizer, so adding
an AC reference does not isolate replay scope. Preserve that non-killing result.
Use an actual active story assumption instead: its canonical ID is schema-valid,
source-visible and globally active, while classification traces require R-* IDs.
Assert the canonical source row exists before forging a minor finding. A healthy
replay control must reject at evidence admission; a default-scope mutant must not.
