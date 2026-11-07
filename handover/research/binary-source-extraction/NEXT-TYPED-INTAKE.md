# Next coherent backend slice

Read-only integration research, 6 November. Existing user decisions suffice; no
new blocking product question was found. This is implementation guidance, not a
claim that the features below exist.

Implement durable typed answer/information intake, then a shared evidence packet
and a KnowledgeProposal review kind. Do not publish active requirements/design
through this path: reviewed proposals remain separate from human design approval.

## Canonical answer binding

Reuse questions.toml, Answer::parse, interview::file_of, and existing marked round /
adhoc files. A Q-* lexical check is insufficient. Require the exact existing row;
derive scope from layer/story; verify answer_ref and the question/answer markers.
Reject duplicate/mismatched bindings rather than allowing a map to hide duplicate
IDs. Adhoc file number 0 need not equal Question.round.

Retain raw submitted text and a fingerprint of the question text, options and
proposed default, so an unchanged answer such as "default" cannot acquire new
meaning after the question changes. Default and Skip retain their existing
assumption semantics; neither becomes a confirmed fact by entering knowledge.

## Durable typed input publication

Use immutable Store receipts plus an explicit input event/current-pointer journal
under .qboot/knowledge. This records provenance and does not duplicate question
status. Support create/correct/clear with idempotency keys and expected predecessor;
corrections retain the origin ID and all earlier versions. Clearing an answer
needs an event because TextSource::capture rejects empty text.

Use recoverable before/after publication for both the pointer and answer-file
projection. Retained captures from interrupted operations are not committed-current
inputs. Store::current() is latest retained receipt per origin and must not be used
as this committed-current map.

Information IDs should be Engine-assigned bounded opaque IDs. Ids::next("INFO")
alone is unsafe: Ids::observe recovers only existing trace-ID namespaces, excluding
INFO. Use a distinct opaque allocation/idempotency mechanism, or extend grammar
and recovery together with tests.

## Shared cited evidence packet

Adapt TextSource and ExtractedSource into one bounded packet while preserving
line/timestamp/page/part/paragraph anchors and the existing Citation shape. Pin
origin, receipt, exact source version, raw/extracted hashes, answer binding where
applicable, selected units, readiness and coverage. Validate bounded sources once
per packet, then validate each claim's citations separately.

Documents come from tracked Inventory.documents, not all retained captures.
Canonical artefacts are authoritative context, not recursively ingested sources.
Use existing load_text/load_extracted/resolvers. Missing or fabricated units,
versions, quotes, binary anchors or provenance fail closed; exact quote existence
still requires blind semantic support review.

## Proposal review and questions

Add KnowledgeProposal through conduct::spec/review::run, exact metadata witnesses,
bounded repairs, evidence-bound critique and the prose/meaning lens. Evidence is
a required non-truncated context slot; oversized inputs need bounded chunking,
not silent omission. Output structured claims, target artefacts and cited question
intents with explicit fact/assumption/inference/proposal labels. Implementation or
approval claims require their actual evidence.

Do not reuse accepted AnswerAnalysis: interview::apply_analysis immediately writes
active requirements/supersession within an open interview. Knowledge spans layers.
Initially publish only reviewed proposal records and a supporting wiki draft,
protected as framework outputs; normal approval gates govern later adoption.

Reuse canonical Question records and Q-ID allocation. Refactor the shared adhoc
writer so it preserves options, recommendations, blockers and evidence (the
existing playback helper currently supplies empty options/blocks). Propose an
evidenced reopening of a settled question using the same ID rather than minting
a paraphrased duplicate. An answer does not silently reopen approved design.

Before accepting a proposal, revalidate document generation/inventory, typed-input
head, exact receipts and bindings, canonical context, prompt versions and all
observed populations. Fail stale rather than silently rebasing a long review.

Essential negatives: wrong/unknown Q ID, altered default with unchanged answer,
stale correction predecessor, interrupted publication, fabricated/stale citations,
binary anchor mismatch, mid-call source edits, duplicate settled questions,
recursive wiki intake, unapproved promotion and unsupported completion claims.
