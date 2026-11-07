# Semantic verification and the next implementation boundary

The local automatic GEN-001 diagnostic and two successive review protocols show
why qboot must retain negative results. Empty findings were not evidence that the
question was good. Required projections made the review observable but the first
structured replay still broadened the asked matter and assigned different action
clauses to the same recorder. Frozen evidence is in
`qwen-automatic-packet-gen001-diagnostic/`, `qwen-question-review-rubric-control/`
and `qwen-question-assessment-control/`. No developer-corrected target code or
handwritten task packet counts as a Qwen qualification.

The current isolated rule binds the axis to the exact question and instructs Who
questions to use role labels. Its mechanics can establish complete traceability
and consistency of a declared projection. They cannot prove that a label denotes
the right person or that the model noticed every added decision. Positive and
negative controls are both required. Repeated tuning against GEN-001 is development
regression, not unseen-domain generalization. Keep the original failure, each
changed protocol and model/settings/source provenance separately.

The official [Ollama structured-output guide](https://ollama.com/blog/structured-outputs)
describes constraining response format with JSON Schema and parsing that response.
Its format contract is the relevant engineering capability; treating valid JSON as
correct meaning would be our unsupported inference. The ACL Findings paper
[Small Language Models Need Strong Verifiers to Self-Correct Reasoning](https://arxiv.org/abs/2404.17140)
reports limitations with weak self-verifiers in experiments on models up to 13B
across math/commonsense datasets. That is not an evaluation of this 27B Qwen model
or qboot's software workflow. Our inference is narrower: do not assume that repeated
same-model criticism supplies an independent correctness oracle.

A useful next product slice is a reviewed feature LLD proposal from one currently
approved story and exact approved requirements/HLD/contracts. It should preserve
source witnesses, map every AC and stop readiness for unresolved decisions or
proposed upstream changes. Store the proposal privately and reopen it with its
ledger; do not rewrite approved backlog or grant execution permission. Existing
story-refinement APIs mutate backlog and existing execution authority is Sprint0
specific, so neither is a safe shortcut. After that seam, propose microtasks from
the exact LLD hash, then add explicit approved FeaturePlan authority. This moves
precision generation into qboot rather than into another developer-authored helper.
New raw answers must still go through analysis and normal design approval until
typed-answer activation is implemented.
