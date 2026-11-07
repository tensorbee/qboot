# Knowledge integration: next complete slice

Read-only parallel research, 5 November 2026. This is implementation planning, not
an exposed import workflow. It follows spec/17 and the source/scanner/store work.

Build one complete path first: nested document or volunteered information →
retained source → reviewed cited draft → focused question → answer → revised draft.
Keep approved artefacts unchanged until normal design promotion and approval.

Reuse the bounded source scanner, immutable source receipts, UTF-8/SRT/VTT anchors,
citation validators, review loop, canonical question IDs/cards, document blocks,
inspector and typed IPC. The missing bridge needs:

1. A durable source-status index and generation-bound complete reconciliation.
   Retain removed/renamed sources historically while excluding them from new claims.
2. Trusted ownership registration from qboot's actual writes and review/approval
   evidence. Generated wiki/interview files must not become recursive intake.
3. Serial Engine commands for document refresh, volunteered information and answers
   to knowledge questions. Watchers enqueue bounded work, never model calls inside
   their filesystem callback.
4. A dedicated claim/citation/target/question schema. The existing answer-analysis
   schema's current-round Q-ID restriction cannot represent document provenance.
   Fresh receipt/head checks surround every normal review and repair call.
5. Knowledge-origin questions that can clarify an already approved layer without
   reopening it merely to record an answer. Reuse the tracker and answer helpers;
   promotion alone invokes normal design reopen/review/approval.
6. A Knowledge view with source status, cited drafts and next questions. Composer
   free text retains answer/note/redraft precedence, then supplies information.
   Unknown slash commands remain errors.

Retain each resolved question and its option wording alongside the answer receipt:
an answer such as “1” must retain its meaning after later question edits. A useful
inspection path is claim → exact source passage → decision → proposed artefact.
A reviewed draft is not labelled an approved requirement or gold data.

First integration can prove Markdown/text/transcript flow, but text-PDF and DOCX
extraction remain required for the approved initial release. Current anchors have
no PDF-page/DOCX-part representation, and no binary extractor exists yet. Show
honest pending/extraction-needed states; do not call these formats supported until
the bounded worker, usable-text detection and real provenance anchors pass.

Acceptance: nested add/edit/reopen keeps both versions; useful cited draft/question;
answer or volunteered input refines the same draft without duplicates; fabricated,
stale and mid-review edited citations fail; canonical approval remains untouched;
no recursive wiki ingestion; malformed/oversized/extraction-needed states visible.
