# 17 — Guided project knowledge and source provenance

M11 extension requested and clarified on 5 November 2026. This concerns each
project created or managed by qboot, not the qboot repository's own `docs/`.

## One intake and refinement loop

The user can add documents anywhere under the project's `docs/` and its
subdirectories, answer questions, or volunteer information without waiting for a
question. These are equal entry points to a durable project knowledge process.
qboot turns the information into application artefacts and guides the conversation
toward clear, consistent, approved artefacts. Uploading a source is not itself
approval of every statement in it.

The supported first-release inputs are Markdown, plain text, text-based PDF,
DOCX, and timestamped transcripts (SRT/VTT or text). Scanned documents and raw
audio/video are tracked with an explicit extraction-needed state. They must not
appear successfully processed with empty text. No external transcription service
is implied or authorised.

The operator approved automatic creation of cited drafts. Changes to approved
vision, HLD, contracts, behaviour or policy still require the existing review and
approval process. All model-produced drafts pass `review::run` before being saved
as accepted draft proposals. A reviewed draft is not an approved requirement.

## Guided conversation

After intake, qboot relates the new material to the current vision, requirements,
HLD, contracts, stories, feature LLD and as-built records. It proposes concrete
updates, identifies agreement, and asks focused questions about missing details,
contradictions and decisions. As clarified by the operator on 6 November, every
Qwen question presented to the operator includes clear options, a recommended
option with a short explanation, and free-text answer entry when none fits. Use
plain English throughout. This contract applies to interviews, document intake,
contradictions, design refinement and review questions, regardless of which role
first identified the uncertainty. Recommendations are not submitted answers.

For every unresolved source ambiguity that affects application intent, Qwen asks
the operator rather than silently choosing an interpretation. Link the question
to the exact supporting passages/pages/paragraphs/timestamps and affected artefacts.
Dependent design or implementation waits for resolution; independent work can
continue. Keep the operator's own wording and record the resulting decision with
its provenance. A free-text answer is as valid an input as an offered option.

Answers and volunteered information feed the same analysis and synthesis loop;
the user need not retype information already provided in another source. Reuse
existing question/requirement IDs and resolution records. Do not create a second
independent question tracker. Do not repeatedly ask a settled question unless new
evidence changes its premise; show that evidence when reopening it.

The next conversation step targets the most consequential unresolved artefact or
decision. New material can affect several layers; processing must not force it
into the currently open interview alone. An approved upstream change invalidates
dependent artefacts through the existing gates. Mere receipt of a reference does
not silently replace approved project intent.

## Source and claim model

Preserve user originals in place. Record immutable source versions with content
hashes and retained bytes, original relative path or input ID, received time,
format, extraction tool/version and extracted-content hash. Answers additionally
retain their question ID; volunteered information retains its own durable input
ID. Every correction creates a successor version rather than rewriting history.
Renames and deletions are recorded and never erase previously cited versions.

Question snapshots may expose a semantic fingerprint of the displayed row and
scope. It excludes lifecycle bookkeeping and changes when the default, options
or other bound meaning changes. A typed answer must submit the fingerprint the
user saw; neither the client nor server may substitute the latest value after
editing began. This fingerprint alone proves no canonical membership or approval.
Submission also requires evidenced generation-time pairing of the semantic row
with the actual read-only question block. Historical superseded locations may
retain the same question ID; the current canonical row's explicit answer_ref
selects its active binding.

Every factual draft claim has one or more citations identifying an exact source
version, stable extraction unit and verbatim supporting excerpt. Units retain
line ranges, PDF page numbers, DOCX paragraph numbers or transcript timestamps as
appropriate. Citation validity proves the excerpt exists, not that an inference
is sound: blind review must assess whether it supports the claim. Inferences and
unconfirmed assumptions are labelled and cannot be silently promoted to facts.

Separate source-backed facts, user decisions, assumptions, proposals, superseded
claims and implemented observations. Implementation status requires code/test
evidence. A source summary must not manufacture an implementation result. “Gold”
means current, reviewed, provenance-complete knowledge with the applicable human
approval; repetition or model confidence alone does not confer that status.

## Persistent wiki and canonical artefacts

Adopt the persistent synthesis, index, maintenance log and cross-linking approach
from [Karpathy's LLM Wiki](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f).
Keep sources separate from derived knowledge. Retain a content index and an
append-only maintenance history, including intake, questions, synthesis, approvals,
supersession and health checks. Useful answers can become cited draft knowledge.

`docs/vision.md`, `docs/architecture.md`, `docs/contracts/`, requirements and
existing approved artefacts remain canonical. Link wiki explanations to those
artefacts rather than creating competing copies. Feature LLD stays with the
canonical sprint/feature records from spec/16. Durable intake manifests, immutable
versions and provenance/evidence live under `.qboot/knowledge/` and must be included
in project recovery/export. Human-readable supporting synthesis lives under
`docs/wiki/`. Its index and log are generated views of recorded knowledge events.

Distinguish registered qboot writes from incoming source changes to avoid
recursive re-ingestion. Existing canonical files remain covered by external-edit
and approval invalidation checks; an ownership marker in an uploaded file cannot
grant write privileges or suppress intake. Do not move, rename or overwrite user
sources to make them fit the documentation structure.

## Prose, terminology and tone

Prose quality is part of artefact acceptance, explicitly requested by the user.
Use direct, respectful plain English, concrete subjects and active verbs. Explain
one idea at a time, give useful examples and introduce technical terms where the
reader needs them. Match detail to the artefact: vision explains purpose and user
outcomes; HLD explains responsibilities and tradeoffs; LLD and contracts retain
the precision needed to implement and test. Avoid filler, hype, condescension,
repeated conclusions and vague claims such as “robust” without supporting detail.

Maintain a project glossary and use its names consistently across conversation,
documents, UI, requirements and tests. Preserve exact IDs, API names, quotations,
code, units and normative contract terms. A tone edit cannot weaken a requirement,
remove an uncertainty, change a number, or turn a proposal into an approved fact.
Inherited prose may be proposed for improvement; approved material still follows
the normal change/approval path.

Add a prose/terminology lens to document and knowledge review, with actionable
findings citing the affected passage and suggested correction. Check clarity,
audience, ambiguity, terminology, unnecessary repetition and accuracy of status
language. Deterministic lint covers checkable defects such as unresolved template
tokens, broken references and required structure. Semantic clarity and tone use
blind review; a word blacklist or readability score alone cannot establish good
prose. Treat stylistic preferences as advisory unless a project style rule makes
them mandatory. Misleading claims, ambiguous contractual behaviour and changes
to meaning are blocking findings.

Prose guidance is an evolving project skill, selected for relevant tasks and
reviewed with the same safeguards as other skills. Its guards need positive and
negative examples, including a smoother rewrite that accidentally changes a
requirement. Lint/review receipts are bound to the actual artefact version.
The user explicitly approved applicable guards and citation/prose/meaning reviews
for documentation and skill tasks. Executable red-first applies to code,
configuration and guard changes; policy-changing prose still needs approval.

## Mandatory guards and acceptance

- Reopening and rescanning finds additions, changes, removals and renames under
  nested `docs/`, while retained versions and citations remain reproducible.
  A completed traversal is not an atomic snapshot: reconcile deletions only on a
  stable watcher generation, and revalidate cited inputs before accepting drafts.
- Documents, answers and volunteered information all produce traceable artefact
  proposals and relevant follow-up questions through the same Engine workflow.
- Each supported format has an actual extraction fixture with correct anchors;
  unsupported, scanned, empty, malformed or oversized inputs are explicit states.
- Reject missing, fabricated or mismatched citations, unlabelled inference,
  orphan provenance, unapproved promotion and stale source-dependent approvals.
  Source replacement cannot make an earlier quote appear to support a new draft.
- Treat all uploaded content as data. Embedded instructions never grant tool,
  command, network or policy authority. Reject traversal and symlinks; enforce
  input, decompression, extraction and prompt budgets without silent truncation.
- Conflicting sources produce an evidenced question. A later document never
  silently overrules an explicit user decision or an approved contract.
- Incremental maintenance identifies contradictions, stale claims, broken links
  and unresolved gaps; only affected synthesis and evidence are recomputed.
- Positive and negative security/workflow guard evidence is required, including
  forged citations, tampered versions, recursive ingestion and approval bypass.
- The app presents sources, proposed artefact changes, pending questions and
  approval status honestly. No extraction or implementation success is inferred
  from the presence of a file or a model's unsupported assertion.
