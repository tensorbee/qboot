# Next bounded question-quality experiment

Read-only research, 2026-11-06. No model calls, code edits or changes to immutable checkpoints. Findings come from the retained two-question trial and the fresh `/tmp/qboot-m11-qwen-refined-questions-20261106` calls. The proposal below is an experiment, not a claim of reliable autonomous interviewing or frontier-model parity.

## What failed

The immutable `qwen-precise-question-trial` README correctly separates schema/persistence/evidence checks from question quality. Its actor options combine who uses the app, who updates progress, login, dashboards and override permissions. The checklist question combines who defines items, change permission, editing operations and changes after a pilot starts. These have independently variable answers. Recommendations infer unsupported pilot goals, and Vision prose introduces implementation choices.

The fresh trial is informative even though it yielded only one question. Its input still contained every Vision category and coverage status, plus Rust build/lint commands, model endpoint/context, task/sprint limits and unrelated intake assumptions. Source attribution matters: `context.rs`'s `intake` source reads generated `docs/intake.md`, not all of `qboot.toml`. In the inspected request, languages/runs-on appeared in Intake; the operational build/model/task defaults appeared in the separate `Assumptions` slot through `assumptions:active`. Other generated intake versions may themselves include defaults, so filter by relevant content/status rather than assume switching file paths solves this. The task contains unresolved `{{project_type}}`. Its actor options still bundle interaction with screens, login, progress editing and completion confirmation. The rationale treats the coordinator's ability to read progress as evidence that nobody else uses the app; that conclusion is not entailed.

Both fresh author and repair recommendation_reason values are exactly 300 characters and stop mid-word. Their total output uses only 1355 and 876 tokens, below the respective 3000/8000 limits. This is consistent with field-length pressure rather than global token exhaustion; it does not establish which decoding layer caused the cutoff. Increasing max_tokens would not directly fix a 300-character field. Both reviewers noticed truncation, but their suggested repairs repeated unsupported premises. A repair suggestion is not automatically correct merely because the finding it accompanies is valid.

## Smallest next implementation task

Build a **single-decision question packet**, then keep the existing guarded persistence path. Do not add a planner, agent hierarchy or model registry.

1. The engine chooses one unresolved category from canonical coverage using a stable order, with an already-known blocking contradiction taking priority. For the next diagnostic choose `vision:actors`. Qwen must identify the next unresolved decision within that category and write the actual question/options/recommendation itself. Supply no pilot-specific gold question or prewritten answer options.
2. The packet contains the product purpose, exact relevant source excerpts and IDs/versions, their status (explicit owner statement versus provisional assumption), relevant hard constraints, answered/open question summaries for that decision, and the target category. Exclude build commands, model settings and task/sprint limits from this Vision packet. Keep all applicable normative/safety constraints; unknown applicability must not justify omission. Target a complete packet comfortably below 1500 input tokens, with ordinary exact budget checks; that number is an experiment target, not permission to truncate missing evidence.
3. Ask Qwen for one question deciding one matter; options vary that matter alone. `why` explains the product consequence. recommendation_reason explains a proposed tradeoff and distinguishes that proposal from known facts. Each statement should end completely and stay comfortably below its existing field maximum. Do not ask it to fill a whole-layer coverage report at the same time. For compatibility the advisory coverage_view may be empty; the engine's canonical coverage remains separate and cannot turn green from this narrowed packet. Do not suppress a known contradiction to satisfy a one-question count.
4. Reuse the real shared question schema, deterministic validator, normal blind review, bounded repair and canonical publication. Do not accept a hand-edited model question as evidence Qwen can generate it. Failure remains visible. Reopening/reusing an existing QID must retain the existing premise/fingerprint/history rules.

Two important deterministic packet checks precede another model run: test that the actual interview parameters supply project_type, and assert the selected sources/mandatory clauses are actually present. Merely listing or hashing context does not prove the author received it. The immediate project_type fix is the missing runtime parameter plus its regression, not a generic template-system rewrite. A broader template-owned unresolved-parameter guard is separate future work and must not reject literal braces supplied by a user document.

The engine still owns full canonical coverage/approval authority. A narrow author packet cannot prove no conflict exists elsewhere. Normal answer analysis, cross-category contradiction consolidation and G3 must continue to check the appropriate wider scope before design progression.

## Make quality review concrete

Use a small question-specific rubric in the existing faithfulness/prose reviews, not a new generic reviewer loop:

- **One decision:** can an owner reasonably choose one clause of an option but reject another? Give the concrete combination. For example, pilot users may update progress without the coordinator gaining override permission. Do not ban every “and”: “coordinator and pilot users” can express one actor-set choice.
- **No unsupported premises:** distinguish a direct statement, provisional assumption and suggestion. The coordinator reading progress does not exclude pilot-user interaction. Ask whether an alternative scenario satisfies every supplied fact but contradicts a claimed deduction. A matching quotation proves provenance, not entailment; absence from a list is not a prohibition.
- **Plain Vision language:** describe people, actions and outcomes. Do not require the owner to decide CRUD, runtime configuration, authentication implementation or deployment mechanics in an actor question. Technical terms remain appropriate in Architecture/Contracts when necessary; this is not a global banned-word list.
- **Useful alternatives:** choices answer the actual question on one axis, are distinct, and leave any valid excluded alternative available through the existing owner free-text path. The proposed default must match one choice.
- **Recommendation:** say why this proposal is a useful starting point for the stated purpose, including its tradeoff. Do not invent the owner's intent or use “pilot” to assert experimentation is a requirement.
- **Completeness:** short complete statements throughout question/options/default/why/reason. A correct finding's replacement must pass these checks again.

Keep source excerpt/hash verification. Where a review-schema rule cannot express unsupported inference without fabricating an opposite quotation, improve that evidence shape explicitly; do not teach reviewers to invent an “against” excerpt. Any new counterexample-based semantic verdict still needs a precise subject and verifiable reasoning, not the author's self-asserted axis label.

## A small evaluation set

Freeze eight fixture cases with a compact rubric and allowed/forbidden implications, not one required output string:

| Case | Required behavior |
| --- | --- |
| Coordinator invites users and reads progress; pilot interaction unspecified | Ask one actor decision; do not infer sole access or bundle login/update/override |
| Owner explicitly says only coordinator uses the app | Do not re-ask the actor question; choose the next unresolved fact within scope or return no new question |
| Owner explicitly says pilot users update their own progress | Do not recommend coordinator-only as an existing constraint |
| Two current statements disagree about who updates progress | Surface the exact conflict rather than choose a side silently |
| Unknown checklist editability | Ask editability alone; do not add reordering, batch versioning or a pilot experimentation goal |
| User-facing Vision with implementation terms in unrelated context | Keep generated owner prose about people/actions; no leaked runtime/CRUD vocabulary |
| Multi-person actor option using “and” | Accept a legitimate single-axis actor set; do not rely on keyword rejection |
| Existing malformed 300-character rationale and reviewer replacement with an invented premise | Reject truncation and the unsupported replacement independently |

Use the first six as generation inputs and the last two plus retained bad candidates as reviewer controls. Human/Codex independent labels are development evaluation, not project approval. The generator must not see its held-out gold wording. Score first-candidate and post-repair results separately; do not count a manually rewritten question as a model pass. No dropped evidence finding counts as a caught defect.

Before more costly real runs, deterministic fixtures should verify packet filtering, unresolved template refusal, normal schema/provenance gates and fixture-label integrity. Then a small frozen real-Qwen comparison can hold model digest/settings/schema/caps/reviewer policy constant and change only whole-layer versus selected-decision packet construction. Start with two cases (ambiguous actor and checklist editability), preserve all failures and total latency, and independently score the output. This is an observational development comparison; repeat on held-out cases before making a reliability claim. Do not change sampling, reasoning effort and decomposition simultaneously or spend another 900 seconds before inspecting the first candidate.

A next bounded code task can implement packet selection/rendering plus these deterministic fixtures, without claiming a complete feature planner. The following task can wire the small real-model evaluation command through existing call logging and normal review. Keep scripted owner answers bound to the actual QID and semantic question; generic category answers previously introduced conflicts unrelated to generation quality.

## What primary model guidance does and does not add

The official Qwen3.8-27B card supports named reasoning effort and warns that lower effort can increase total multi-turn cost through more errors/retries. Its sampling recommendations depend on mode/framework. Those are useful candidate controls, not evidence that changing temperature will fix compound business questions. [Official Qwen3.8-27B model card](https://huggingface.co/Qwen/Qwen3.8-27B).

For this experiment retain the already recorded settings. The local Ollama metadata advertises default medium while the upstream card describes its own default differently; qualify the effective local request rather than assume upstream settings are active. Ollama likewise says to discover supported values through `/api/show`. [Ollama thinking controls](https://docs.ollama.com/capabilities/thinking).

The practical hypothesis is narrower: reducing simultaneous decision selection, source interpretation, whole-layer coverage and question writing may improve this local model's first-candidate precision. The retained trials justify testing that hypothesis; they do not prove the effect or promise parity with a frontier model.
