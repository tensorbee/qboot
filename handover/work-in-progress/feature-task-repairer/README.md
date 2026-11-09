# Complete task repair context within the existing budget

Complete [CI and native qualification](../feature-planning-qualification-1/qualification.json)
passes on 851 unchanged inputs: CI 1,934.8s, both 529-test core runs (460.40s /
455.23s), 61 UI and 242 browser/performance checks, and 27 current-source mutation
proofs. The 27.97 MiB macOS app passes strict local ad-hoc signature verification
and actual embedded PDF/DOCX jobs. M11 remains open. Source predecessor: c532ea6.

The task stage now has dedicated planner, repairer and reviewer roles. Repair keeps
all original normative inputs, the whole current plan, actual failures and earlier
attempts. Compact candidate serialization and shorter repeated instructions allow
the saved real-Qwen failure packet to reach repair and every critic without raising
the 6,000-token cap or dropping source text. Legacy code/test repair stays unchanged.
The retained reader also requires the planner on attempt 1 and the dedicated task
repairer on subsequent attempts; rehashing a relabelled record cannot bypass it.

## Evidence

- `real-packet-red.log` reproduces an oversized repair on the real saved design/card;
  `role-dispatch-red.log` reproduces the old generic role. The provenance-bound input
  fixture remains distinct from its controlled repaired mock response.
- `attempt-provenance-red.log` records the actual rehashed-role acceptance defect.
  `attempt-provenance-green.log` records the guarded reader passing afterward.
- `custom-context-controls.log`: 19 task controls plus the real-packet replay pass.
  Omitted custom-prompt slots cannot remove sources, candidate, failures or history;
  wrong producer roles/schemas refuse before authoring; stale repair templates refuse
  retained work. State and global IDs remain unchanged.
- `focused-results.json`: 54 integration controls; 4 logical-field, 6 critic-record,
  18 legacy-evidence and 7 schema controls;fmt and strict core/model all-target clippy.
- `current-guard-proofs.json`: 7 deliberate source mutations fail their independent
  controls and restore exact original bytes. These renew the task budget, schema,
  normative-input and logical quotation/scope proofs for the final source versions.
  Seven current assurance proposal proofs and 13 unchanged earlier proofs bring the
  complete admission population to 27. This is developer guard evidence, not live
  project guard promotion or reusable production proof.

## Actual local Qwen

[Fresh trial](../../research/qwen-scoped-task-repair-20261109/independent-assessment.json):
247.179s; 14 call records / 16 logged attempts, 15 with HTTP output; 494 source inputs
unchanged. Actual dedicated task repair corrected the missing new: path marker.
All five task critics ran. Gaps rejected two invalid quotations before a corrected
third. Two missing overflow-check execution-setting findings were retained as major
advisories, following existing policy. Private review grants no execution readiness.

Assurance authoring then refused 7,201 estimated input tokens before HTTP (cap 6,000).
No assurance output, new accepted code helper or whole-feature qualification exists.
No generated design, task or target code was manually repaired. The owned model
allocation was unloaded; installed weights remain. See the immutable trial outputs
and source override archive, not an inferred success from a Model Started event.

Continue with [smaller assurance composition](../../research/assurance-composition-budget-next-20261109.md),
[required-obligation preservation](../../research/contract-obligation-preservation-next-20261109.md)
and the remaining M11 readiness/authority/execution work. Preserve the stopped SMTP
pilot and production/typed-activation gates. Accepted real-Qwen code helpers remain 6.

Qualification preparation note: the first fixture audit ran before bindings had
finished regenerating and failed on the still-old prompt population. Its raw log
is retained. The later audit, after successful regeneration, checks all 45 exports
and passes without removing original fields or changing assertions.
