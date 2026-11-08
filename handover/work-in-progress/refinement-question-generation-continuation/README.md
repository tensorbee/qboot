# Test-list and task-card question publication continuation

Baseline fd4a3d4 is the fully qualified story-split checkpoint. M11 remains open.
Production generation and typed answer activation remain off. These tests use the
real initialization-backed Engine fixture with controlled mock model responses;
they establish component and recovery behaviour, not whole-feature Qwen quality.

The initial independent reds show missing generation provenance for real TestList
and TaskCards review questions. The new parent retains each actual planning kind,
story scope, candidate, ledger/report, per-artifact review and Drafted outcome.
Test-list and card author outputs contain no author-owned questions; verified
critic questions are allocated only after actual task IDs. No accepted review
ledger, approved backlog or execution plan is manufactured.

Retained original story/card bytes drive the same pure renderer during preparation
and replay. Human story sections survive. Replacement cards use fresh TASK IDs,
retain original removed cards and own only cards whose story marker matches the
selected story. Exact registered card populations and source metadata remain
required. The complete save freezes canonical questions, views, allocator, actual
outputs, readiness transition and generation journal/checkpoint in one recoverable
pending slot. Historical retries acknowledge the original outcome without undoing
later answers or reopening/closing the operator's current story interview.

refinement-recovery-controls.log records the first fifty interruption boundaries
across test lists/cards, with and without critic questions, plus historical retry.
card-owner-positive.log uses two genuinely generated/reviewed stories and cards.
Disabling only the removal-ownership check lets the first story delete the second
story's card; card-owner-mutation.log preserves that incorrect result, and the
mutation JSON proves exact source restoration at that historical checkpoint.

Additional executable reds found dangling replacement dependencies and TASK-1000
allocation outside the canonical three-digit format. Candidate dependencies on
retiring cards now enter the existing specialized task-carder repair loop. Input
capture also refuses a replacement if another retained card depends on a retiring
card. Task-ID admission checks both initial headroom and the entire candidate;
pure replay refuses invalid imported counters without allocating or overflowing.
Raw failed runs and the fixture-role correction are retained unchanged.

Additional recovery, foreign-edit, missing-evidence, explicit-override and lint
checks are underway; their logs are authoritative. Full integrated CI, generated
fixture/image review and native qualification have not yet been renewed for these
sources. The earlier story qualification applies only to its frozen sources.

Next are explicit selected-finding origins and the legacy AnswerCategory route,
then lifecycle/project transport, typed answers/information and event-aware
analysis, cited synthesis/wiki, feature microtasks, evolving skills/guards,
automatic Qwen execution and sprint verification/review/close. The original SMTP
pilot remains stopped. No new real-Qwen qualification is claimed.

Additional controls pass: all thirteen replacement recovery boundaries, foreign
edits and missing originals/payloads, actual explicit overrides, imported/exhausted
counters and complete retained-source populations despite recomputed envelope
checksums. The original fifty-boundary/history regression also passes (403.56s).
All 45 generated fixtures differ only in SHA text/hash-keyed ordering; twenty
Sources checks pass (7.1s). Twelve renewed images were inspected in two exact RGB
contact sheets: only displayed receipt hashes change, with no weakened assertions,
masks or tolerances. Integrated qualification now starts against 756 frozen inputs.

Final qualification supersedes earlier pending statements for these exact inputs:
full CI passes in 1255.6s, including both 474-unit core passes
(370.13s / 359.53s), 61 UI and 232 browser/performance
checks. All 756 frozen source/configuration hashes match after native validation.
The 26.38 MiB macOS app passes strict local ad-hoc signature and actual embedded
PDF/DOCX jobs. Keypress p95 is 4 ms; scroll is 60.00 fps with at most
38 DOM rows. Read qualification.json/native-validation.json for exact hashes
and limits. Production activation, whole-feature Qwen proof and M11 remain open.
