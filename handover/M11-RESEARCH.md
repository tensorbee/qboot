# M11 research and design ideas

Read-only research requested by the user alongside implementation on 5 November
2026. Reference scripts were inspected, not executed; their current runtime
results are unverified. These findings concern practices for qboot-generated
projects. No AML-specific policy is imported into unrelated domains.

## Practices with concrete reference mechanisms

| Practice | Reference in `aml-cleanroom` | Adaptation and limit |
| --- | --- | --- |
| Separate style and terminology checks | `.claude/skills/voice-rules.md`; `scripts/prose_check.py`; `scripts/terminology_scope_check.py` | Use audience-specific prose guidance and project glossary. Report unreadable/unclassified inputs; the reference prose scanner can skip them. Punctuation house rules do not establish clarity. |
| Detect meaning changes during prose editing | `scripts/sprint_table_shape_check.py`, `check_prose_reductions` | Compare structured claims and highlight changed numbers, negation, obligations, exceptions and status. The reference compares bold claims by feature ID; this is screening, not proof of semantic equivalence. |
| Prevent overstated capabilities | `scripts/reid_claim_wording_guard.py`, positive/negative self-tests | Distinguish proposed, implemented, verified and approved statements. Require actual current evidence for delivery or test claims. Domain-specific wording rules come from the project's requirements. |
| Check the support behind assurance claims | `scripts/guard_citation_check.py`, digest-bound exceptions | Connect a claim to its guard and current execution receipt. Matching words in checker source alone does not prove enforcement. |
| Reproduce exported skills | `scripts/sync_agent_skills.py`, check mode | Record canonical source paths/hashes in adapters and reject drift. Record the exact skill clauses used for a task or review. |

The [LLM Wiki reference](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f)
supports retaining sources, maintaining persistent synthesis and cross-links, and
keeping an index plus maintenance history. qboot additionally needs its existing
review/approval gates and deterministic, version-specific source evidence.

## Ideas to refine with the user

These are proposals, not completion claims or silently added release obligations.

1. **Artefact health view.** Show missing provenance, unresolved contradictions and
   stale dependencies as concrete issues. Link each issue to evidence and a next
   action; avoid a synthetic quality percentage.
2. **Explain the next question.** Rank questions by the decisions and artefacts
   they unblock, then state the reason. The user can redirect the conversation.
3. **Show what changed and why.** Put the source excerpt, proposed artefact diff
   and required decision together so approval is reviewable.
4. **Review meaning as well as wording.** Highlight factual/contractual changes
   separately from style improvements. Preserve exact IDs, citations and code.
5. **Record evidence use.** Show which source versions, decisions and skill
   clauses informed an artefact, and what needs rechecking when one changes.

## Integration findings

- Existing project watching already observes nested `docs/` changes and records
  byte hashes. Its ordinary viewer reads UTF-8 text, so PDF/DOCX require a separate
  extraction/source view rather than being opened as plain text.
- `project::list_files` currently follows directory symlinks; `safe_join` prevents
  lexical traversal but not symlink escape. Source scanning needs bounded,
  non-following filesystem access before untrusted inputs are processed.
- The answer-analysis schema and validator require current-round question IDs.
  Documents and volunteered information need a separate typed knowledge proposal
  schema, not fabricated questions or direct calls that activate requirements.
- `review::run` can review those proposals, but acceptance as a reviewed draft
  must remain separate from promotion into approved canonical artefacts.
- The composer currently routes free text only to specific question/note/redraft
  targets. General information needs an explicit durable intake route that
  preserves question-target precedence.
- The prose lens needs registration in the project, instructions and both schema
  copies. Those changes are now implemented. Regression testing exposed unresolved
  system-template parameters; assembly now expands and budgets the system text.
- The UTF-8 provenance validator now bounds original bytes, extraction units,
  origin size, citations, quote lengths and inventory size, and verifies each
  referenced source once per claim. Hash checks detect inconsistent records;
  durable inventory/approval receipts must bind expected versions to establish
  trusted history. Receipt timestamps need their own immutable event record.

## Extraction isolation research

Use local bounded extraction rather than loading untrusted PDF/ZIP parsers into
the app's UI process. A timeout around a started blocking thread cannot terminate
it; a worker must be killed and reaped on breach. PDF page-stream limits do not
bound the whole parser's object graph/font processing.
[Tokio's blocking-task documentation](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html)
and [lopdf's document API](https://docs.rs/lopdf/latest/lopdf/struct.Document.html)
support these distinctions. Direct lopdf is a candidate; exact dependency version
and extraction quality remain to be verified during implementation.

DOCX processing should read bounded selected XML parts, not unpack arbitrary
archive paths. Check the exact patched ZIP release, disable unnecessary/legacy
formats and reject encrypted, duplicate or symlink entries. The generic extraction
allocation issue is described in [RustSec RUSTSEC-2026-0429](https://rustsec.org/advisories/RUSTSEC-2026-0429.html).
Namespace-aware WordprocessingML extraction must preserve paragraph/part anchors
and explicitly handle revisions, headers and footnotes. A raw source stays
retained when extraction is unsupported, partial or limited.

Observed macOS resource-limit results and reproduction source are retained in
`handover/research/extraction-resource-study/`. On this host, small absolute AS
limits failed because the process already had enormous virtual mappings. A
measured-VM-plus-headroom limit did constrain bounded allocation probes. This is
neither an absolute RSS guarantee nor evidence for older macOS versions. The
worker design needs a readiness handshake, verified limit installation and
independent wall/output controls; packaging and the safe VM-measurement API remain
implementation choices.
