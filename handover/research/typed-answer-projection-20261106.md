# Canonical typed answers and recoverable projection

Read-only LLD, 6 November 2026. This describes the next backend slice; it does not claim activation, API/UI, cited proposals or automatic approval are implemented. No source or immutable archive is changed by this note. Existing user decisions suffice; there is no new blocking product question.

## Scope and existing pieces

Implement one private canonical-answer preparer and extend the existing input journal with answer value/clear events and an optional recoverable projection. Keep one input journal, one canonical question tracker and the existing approval/catalogue/watcher rules. Do not expose a temporary answer command that derives the user's seen fingerprint on arrival. Activation and UI wiring should wait until the complete capability path is available; do not activate legacy projects.

Reuse these concrete pieces:

- `knowledge/input.rs`: `QuestionContext::fingerprint`, `AnswerBinding::capture/verify/fingerprint`, `AnswerClass` and the reviewed evidence-version helper. These validate supplied data; they do not prove that the context is the canonical question or that its block was framework-authored.
- `knowledge/store/inputs.rs`: information receipts, committed-current/request maps, explicit checkpoint, bounded replay, durable before/after intent, `typed_inputs`, `recover_typed_inputs`, `commit_information`. Preserve current information semantics and immutable wire hashes when extending the reader.
- `formats/stores.rs::Question`, `planning::{scope_parts,in_scope}`, `interview::{dir,round_path,adhoc_path}`: canonical identity/scope and allowed locations.
- `formats/round.rs::{Answer::parse,RoundFile::parse,set_answer,write,question_block}` and `formats/markers.rs::Marked`: answer grammar and byte-preserving projection.
- `conduct.rs::set_answer`, `interview::set_answer`: current writer seam. `interview::answers` collapses records into a map and `file_of` takes the first match; neither alone is a strong binding resolver.
- `fsio::confined::{inspect,write_new,publish,same_filesystem}`, Store directory publication and `WriteTags::record`: confined payload preparation/publication. Reuse their IO mechanics, not a fabricated model-review/execution ledger.

## Exact answer capability and resolver

A direct submission needs `request_id`, `qid`, `expected_question_sha256`, `expected_previous_input_event` and exact raw UTF-8. The displayed QuestionCard/prepare-answer response supplies the semantic fingerprint. Never replace it with the current fingerprint when processing or retrying a request.

Use an additive backend `PreparedAnswer` with private fields and no untrusted deserializer. Proposed methods are `prepare_submitted_answer` and `prepare_observed_answer`; only the Engine-side resolver can produce a projection plan.

Resolver steps:

1. Recover a pending input operation, then perform request-id idempotency lookup before stale predecessor/premise checks. An identical committed request returns its original event and the current event separately, without reapplying old output. A reused request ID with different bytes/context/predecessor is a conflict.
2. Load fresh project/catalogue/state under publication locking. Check writable/activation requirements and retain existing caller phase policy. Require exact canonical `questions.toml` bytes to match its evidenced expected write, not merely its registered path.
3. Locate exactly one Question row. Derive scope from its layer/story and require any caller scope to match. Construct the existing QuestionContext and compare its fingerprint with the submitted user-seen fingerprint.
4. Resolve the row's exact `answer_ref`; allow only its canonical scope's adhoc or padded round filename. Require registered membership, matching round header scope/number, exactly one matching question block and at most one matching answer block within that bound current file. A missing answer block is permitted only as the existing unanswered/clear case or for canonical insertion. Reject ambiguity in this current binding; do not scan history and prohibit all repeated QIDs. Surface parse/read errors rather than quietly dropping malformed current bindings. Adhoc number zero need not equal Question.round.
5. Resolve an immutable generation-time context/block receipt named by the current canonical row. Verify that its semantic fingerprint equals the current QuestionContext fingerprint, its answer_ref equals the current canonical pointer, and its exact readonly-block hash equals the observed block. Do not regenerate the expected block solely from Question fields, strip decorations or bless observed bytes on arrival. The trusted producer must have paired these values when writing the question.
6. Create/verify AnswerBinding against the exact raw answer. Preserve existing Default, Skip, option matching and Free semantics. Default/Skip remain assumptions; they are not promoted to confirmed facts or project approval.

Historical explicitly superseded locations may retain the same QID and earlier binding evidence when a question is reopened with a new premise. Require one canonical Question row and its exact CURRENT answer_ref; historical appearances do not compete with that pointer. Do not use file_of first-match or answers last-wins aggregation to select the current binding.

Do not include status/round bookkeeping in the semantic fingerprint beyond the existing QuestionContext definition. Marking a question answered must not invalidate its meaning. Binding still records the canonical location and question-block fingerprint.

## Generation-time context/block pairing

Source inspection shows that a row is not a complete rendering recipe. `interview::add_contradictions` writes `NewQuestion.why = format!("{} ({})", explanation, between.join(", "))` but stores `Question.why = explanation`. `apply_batch`, `answer_category`, `playback::add_questions`, and `conduct::finding_questions` also create questions through distinct paths. Rebuilding a block from the row alone can reject valid current output or conceal independently changed semantics.

For future typed-enabled new projects, all question producers should issue an immutable `ContextBlockReceipt` containing QID, scope, `QuestionContext::fingerprint`, exact answer_ref, full actual readonly question-block hash/object reference, and a producing framework-operation/review reference. Store a current receipt reference on the canonical Question row (an additive typed field or rigorously checked Extra entry); this is provenance for the existing tracker, not a second question tracker. The semantic helper continues to ignore Extra and proves no membership.

Issue the receipt from the final actual block buffer at generation/publication time, including intentional contradiction/review decorations. A single-question `Marked` document made from that actual block can preserve its opening/content/closing bytes while excluding answer blocks and line-number bookkeeping. Do not infer the block later from only the row. The producing write/recovery operation must publish the row/current receipt reference, round block, receipt/object and framework registration together, with exact output evidence. Avoid a hash cycle: the receipt binds the semantic row fingerprint, not full questions.toml bytes that themselves contain the receipt reference; the outer operation records final complete-file hashes.

The answer resolver must require the receipt's genuine generation/write evidence as well as its self-hash. A self-asserted receipt or pointer cannot grant trust. Whole-round expected_hash establishes unchanged framework bytes but does not by itself prove that an independently updated row and block are the pair the framework presented. If semantic fields change without a new pairing receipt, reject even if both files separately have registered framework hashes. If a readonly block changes, a new receipt is required even when the semantic fingerprint stays unchanged. Status-only bookkeeping may retain the pair when neither fingerprint nor block changes.

Historical same-QID receipts remain immutable; the sole current canonical row selects its current receipt and answer_ref. No legacy or arrival-time bootstrap is allowed. A missing pairing receipt blocks typed binding rather than weakening its block comparison. Keep activation deferred until every producer is covered.

## Separate framework projection from incoming evidence

`Project::registered_artifact(path)` proves membership, not unchanged bytes. The current `RoundFile::set_answer` preserves outside bytes, while `Engine::write` records the whole resulting file in artifact_writes. Combining those on a dirty file would adopt external notes/question edits as framework output and suppress their future intake.

Therefore use two explicit modes:

**Framework projection:** require the current WHOLE round hash to equal `Catalogue::entry(path).expected_hash`, with a known expected hash. Require the question store and question block to be trusted as above. Apply `RoundFile::set_answer` to that observed buffer, then reparse before preparing any intent. Compare the before/after documents after normalising only the target answer to an empty placeholder: every other segment must remain identical. Reject reserved-marker injection, new/duplicate question IDs, scope changes or invalid structure. The target parsed content must equal Answer::to_content under the existing marker newline convention. Preserve exact raw input separately even when the displayed projection trims/canonicalises it.

Freeze exactly two output payloads: the round file and complete STATE bytes. Derive after-STATE from the inspected before-STATE; update only that round's artifact_writes hash and matching artifact_removals bookkeeping. Do not reopen a layer, mark a question resolved, modify requirements or alter approval/review records. Normal post-commit reload/G11 remains authoritative.

**External observation:** when the round differs from the trusted expected whole-file hash, do not rewrite it, update its ownership hash or record a WriteTag. Retain the complete original file as incoming evidence, bind the actual question segment against its generation-time pairing receipt and extract the actual answer block. A direct UI projection over that dirty round must refuse until explicit reconciliation; it must not silently preserve-and-adopt foreign bytes.

The observation record distinguishes the original document bytes from the extracted block content. Retain full original SHA/bytes/receipt plus the answer block location/range and extraction convention. `Block::content` removes one structural trailing newline, so do not label that parsed string as a byte-identical copy of the entire user original. Verify that reparsing the retained original reproduces the exact extracted answer and bound question segment. Observation-only events perform no round/STATE output. Missing or empty observed answer blocks become an explicit observed-clear state, not a fabricated user affirmation.

## Input event and clear representation

Extend the existing journal rather than adding an answer-status tracker. Preserve the current information V1 encoding/decoder and checkpoint hashes; introduce an explicit answer event variant/version. A versioned body/entry enum can retain the existing information serialization unchanged while making answer binding and clear state mandatory by type.

An answer request hash binds operation ID, QID, user-seen semantic fingerprint, expected prior input EVENT, raw hash/length and submission mode. An answer event contains the immutable binding reference/fingerprint, raw reference, optional text receipt/content version, capture prefix, event time and a projection/observation receipt. Store the potentially 64KiB binding in a verified immutable object rather than silently raising the current 16KiB event limit. Charge binding/raw/extraction reads to replay budgets.

A value entry carries event ID, text receipt/version and REQUIRED answer binding fingerprint. Its public evidence version uses the existing reviewed derivation with Some(binding fingerprint). It must never go through the information-only None-binding path.

A clear entry retains last event ID, exact raw empty/whitespace object and binding. It has no TextSource or ordinary quote units. Never invent empty source text or a receipt/version sentinel. Current source lookup uses the tombstone event for compare-and-swap; absence of active text is not absence of history. Clearing does not delete the prior receipt or silently revoke an approved artefact. It makes old current-input capabilities stale.

Same raw `default` under a new question/default may reuse the raw TextSource receipt. It must create a new committed input event/binding, hence a different evidence version. Keep question/default text in labelled framework context; never present it as the user's original answer. Store original raw bytes before Answer::parse/to_content normalization.

## Frozen publication and recovery

Keep lock order Engine command -> publication -> Store writer. Do not hold watcher epoch/health locks across callbacks or IO. Raw watcher invalidation remains unchanged.

Extend InputIntent with a bounded projection plan: path, exact before byte/mode token, exact after byte/mode token, private payload path/hash and a permanent operational receipt of planned writes. Only the resolver's fixed round path and STATE are eligible; no model/client-supplied output paths. Preflight payload budgets and same-filesystem renames before intent publication.

Partition authority correctly. Existing `require_input_authority` expects every token unchanged; STATE cannot remain in that ordinary map while it is also an output. Keep unchanged question/init/catalogue witnesses in the authority map and validate round/STATE using their recorded before/after transitions. Do not call Engine::write during recovery: that would derive fresh metadata from possibly changed state.

Order: retain raw/binding and text receipt (or clear raw object) -> stage and sync complete round/STATE payloads -> sync intent -> append exact input event -> publish round -> publish STATE -> advance input checkpoint -> unlink/sync intent -> clean private staging. Event append is the journal commit point. A raw capture before the intent is retained but not current.

Recovery uses only frozen bytes:

| Observed checkpoint/journal | Required projection state | Action |
| --- | --- | --- |
| before / before | every output before; original guards exact | Publish recorded event, outputs and checkpoint. |
| before / exact after event | each output exactly before or after | Complete remaining outputs, then checkpoint. |
| after / exact after event | every output after | Remove leftover intent; no output rewrite. |
| anything else | foreign tokens, wrong/missing event/object, extra tail or inconsistent mix | Preserve evidence and block typed recovery. |

A before target needs its intact private payload. An after target does not: rename legitimately consumed that payload. Do not rebuild content from a fresh project or normalize an outside edit into a known state. Missing payload plus a before target is corruption, not permission to recapture it. Never roll back over outside edits. Unlink the durable intent before best-effort staging cleanup; never delete mismatched foreign staging bytes blindly.

Register WriteTags only for actual framework publications, using their frozen after bytes. Reload/bump after completion. Recover pending projections before answer-dependent commands, analysis or G11 can consume partial round/STATE state. Read-only input views report pending recovery rather than accepting a mixed state. Existing document tracking/extraction remains independently available.

## Safe preparatory snapshot integration

The row-to-context helper may supply an optional semantic fingerprint on each actual `QuestionCard` snapshot, computed from the exact semantic row and scope displayed. This is a display context capability only; it does not prove canonical membership, the row/block generation pairing, or permission to mutate answers. It may be integrated before typed intake activation and must not introduce a temporary typed write command.

A future client must retain the fingerprint present when the user began editing or saw the question. Submit that retained value with the answer; do not replace it with updated component props, a fresh snapshot value, or a fingerprint computed on arrival. A later question/default change must therefore produce a stale-input refusal even when the raw answer token (for example `default`) is unchanged. Snapshot exposure neither creates a generation receipt nor adopts old or dirty rounds.

## Activation boundary and acceptance tests

Reserve a separate typed_inputs_version marker and inputs.json initialization receipt for eventual new-init activation. Missing/corrupt activated anchors block typed operations; missing typed activation on existing knowledge_version=1 projects does not disable document tracking/extraction or create a checkpoint. Do not wire a legacy or arrival-time-fingerprint fallback.

Required tests before exposing this path:

- Stale user-seen fingerprint, including unchanged `default` after default/options/text change; same raw receipt with a new binding gets a new capability.
- Exact raw spaces, case, Unicode and line endings survive while projected grammar uses existing normalization; Default/Skip stay distinct.
- Unknown/wrong-scope QID; wrong answer_ref/header; duplicate markers or canonical rows/ambiguous current binding; legitimate same-QID superseded history remains readable; unregistered marker forgery; modified canonical question segment.
- Valid contradiction/review decorated blocks pass through genuine generation-time pairing receipts; independently changed row/default or block without a new pair fails even if each file is separately framework-registered. Forged/missing pair references fail.
- Reserved marker injection is refused before intent; non-target segments remain byte-identical.
- UI projection over external answer edits or outside notes refuses and leaves round/STATE/ownership unchanged. Observation-only capture retains full original, binds the extracted answer and performs zero framework writes/tags.
- Clear retains history/tombstone; stale expected_previous=None cannot recreate it. Clear has no ordinary textual citation capability.
- Identical committed retry after a later correction returns old acknowledgement without restoring old output; changed bytes under the same request ID conflict.
- Faults after capture, intent, event, round, STATE, checkpoint and cleanup; repeat recovery does not duplicate events or writes.
- Every projection target in a foreign state, missing required payload, symlink/FIFO/cross-filesystem target, altered binding/raw object, checkpoint loss/truncation, and read-only recovery all fail closed.
- A pending projection cannot be consumed by analysis/approval. Recovery never changes layer/approval fields beyond the exact frozen STATE registration. Old information-only journals still replay unchanged.

Implementation can remain in a private `engine/answers.rs` preparer plus extensions to `knowledge/store/inputs.rs` and small canonical-block helpers in `interview.rs`/`formats/round.rs`. No parallel question tracker, ownership-glob relaxation, approval shortcut or temporary UI behavior is needed.
