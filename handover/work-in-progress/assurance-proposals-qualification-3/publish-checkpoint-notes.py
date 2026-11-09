"""Publish handover status only after complete source-bound qualification."""
from pathlib import Path
import json
import subprocess
import sys

out = Path(__file__).resolve().parent
root = out.parents[2]
q = json.loads((out / "qualification.json").read_text())
n = json.loads((out / "native-validation.json").read_text())
assert q["source_inputs"] == 812
assert q["independent_current_guard_proof_count"] == 20
assert len(q["core_pass_seconds"]) == 2
assert not q["M11_complete"] and not q["Qwen_whole_feature_qualified"]
assert q["Qwen_helper_accepted_count"] == 6
subprocess.run([sys.executable, str(out / "capture-final-inputs.py"), "--check"],
               cwd=root, check=True)

summary = f'''Latest verified checkpoint: private feature-assurance proposals and bounded
command futures pass complete CI in {q['ci_seconds']:.1f}s on {q['source_inputs']}
unchanged source/configuration inputs. Both 523-test core passes succeed
({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), with 23 native
guard/audit controls per pass, {q['ui_unit_tests']} UI tests and
{q['browser_and_performance_tests']} browser/performance checks. Keypress p95 is
{q['keypress_p95_ms']:g} ms; scrolling is {q['scroll_fps']:.2f} fps with at most
{q['maximum_dom_rows']} DOM rows. The {n['bundle_mib']:.2f} MiB macOS app passes strict
local ad-hoc signature verification and actual embedded PDF/DOCX extraction jobs.

The new typed assurance command consumes exact retained feature design/task
versions. Its private proposal accounts for every planned write path, binds source
citations and observed skill clauses/guard declarations, and receives five mandatory
blind reviews plus a separate option/prose assessment for every proposed question.
Author, repair, proposal-review and question-review calls preserve all normative
source text and enforce 6,000 estimated input tokens on each complete serialized
request, including schema and retry context. Duplicate engine version indexes are
omitted from model text; the record retains the full original witnesses and actual
model representation. Outside edits, altered parents, missing critic/question units,
rehashed substitutions and unsafe retained-file paths/modes are refused. Review
leaves questions unanswered and preserves all promotion, proof and plan blockers.

Full CI exposed a stack overflow in an existing publication test. The same focused
test reproduced it before correction. Public Engine command futures now keep
workflow state on the heap, with the same async API, locking and cancellation.
The unchanged original test passes, and an 8 KiB inline-state regression catches
removal of that heap boundary. No test stack limit was increased. The failed whole
run and its original source freeze are preserved separately. A later whole run
stopped at a missing cargo-insta prerequisite; pinned 1.49.0 is now installed
normally and an early tool preflight guards subsequent qualification.

All 39 focused dispatch/feature/question regressions passed before this complete
run. Twenty actual-source mutations match their exact restored guard source bytes.
All 45 UI fixture exports were audited: four actual new prompt roles, four prompt
init paths and one schema init path are the only structural additions; remaining
changes are hashes or hash-key ordering. Eleven Sources images / 22 changed bands
were reviewed as exact RGB source-hash text deltas. Assertions, masks and tolerances
are unchanged. Temporary review environments were removed. Docker has no confirmed
obsolete qboot resources or reclaimable cache; the only worktree is active.

Three real local-Qwen synthetic Engine diagnostics stopped before assurance:
reasoning exhaustion, the explicit two-attempt diagnostic limit, and a cycle at task
attempt 3 with the normal four-attempt default. Supported no-thinking controls
completed LLD review and mechanical task repairs, but task critics still made false
inferences alongside valid missing verification-mode findings. Exact outputs and
independent assessments are retained. A separate host compiler oracle disproved
the suggested primitive-addition replacement in both explicit overflow modes.
No generated target/design/task was manually repaired. These trials establish no
new real assurance call, accepted code helper or whole-feature success. Model
defaults remain unchanged; the owned runtime allocation was released before CI.

M11 remains open. Next is the task-review slice in
`handover/research/feature-task-critic-followup-20261108.md`, followed by explicit
verification variants and a qualified compiler boundary. Independent skill/guard/
fixture meaning and applicability, promotion and proof ownership, exact feature-plan
approval/publication, complete bounded execution packets/dependency outputs, serial
execution, as-built/sprint review/close and typed intake/lifecycle/cited synthesis
remain. Whole-feature Qwen qualification from ordinary intent/answers is required.
Production generation and typed activation stay off; the SMTP pilot stays stopped;
accepted Qwen code helpers remain six. Native GUI, Linux/Windows desktop, general
compiler/process-tree execution and distribution signing are outside this evidence.
Push, merge, tag and a refreshed transfer bundle remain separate actions.
'''

names = ["HANDOVER.md", "handover/CLAUDE-TRANSFER.md",
         "handover/M11-EXECUTION-PLAN.md", "handover/M11-REPORT.md"]
backup = out / "entrypoints-before"
backup.mkdir(exist_ok=False)
for name in names:
    path = root / name
    raw = path.read_bytes()
    (backup / path.name).write_bytes(raw)
    text = raw.decode()
    assert "Latest verified checkpoint: private feature-assurance" not in text
    if name.endswith("M11-EXECUTION-PLAN.md"):
        start = text.index("Unqualified continuation after `43b0a04`:")
        end = text.index("Latest verified checkpoint:", start)
        text = text[:start] + text[end:]
    text = text.replace("Latest verified checkpoint:", "Previous verified checkpoint:", 1)
    title, rest = text.split("\n", 1)
    prefix = "handover/" if name == "HANDOVER.md" else ""
    link = prefix + "work-in-progress/assurance-proposals-qualification-3/qualification.json"
    path.write_text(title + "\n\n" + summary + "\nSee the [qualification](" + link + ").\n" + rest)
print(json.dumps({"updated": names, "M11_complete": False}))
