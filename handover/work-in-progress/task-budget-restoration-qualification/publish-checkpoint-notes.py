"""Update the existing handovers only after complete source-bound qualification."""
from pathlib import Path
import json

out = Path(__file__).resolve().parent
root = out.parents[2]
q = json.loads((out / "qualification.json").read_text())
n = json.loads((out / "native-validation.json").read_text())
assert q["source_inputs"] == 775 and q["M11_complete"] is False
heading = "Latest verified checkpoint: scoped model inputs and explicit copied-project restoration"
body = f'''{heading}
passes full CI in {q['ci_seconds']:.1f}s against {q['source_inputs']} matching source/configuration inputs.
Both {q['core_unit_tests']}-unit core passes succeed ({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), with
{q['ui_unit_tests']} UI and {q['browser_and_performance_tests']} browser/performance checks. Keypress p95 is {q['keypress_p95_ms']:g} ms;
scroll is {q['scroll_fps']:.2f} fps with at most {q['maximum_dom_rows']} DOM rows. The {n['bundle_mib']:.2f} MiB macOS app passes
strict local ad-hoc signature verification and real embedded PDF/DOCX jobs.

Explicit edit-scope code/test tasks now retain complete author, repair, review and
dispute inputs. The model client estimates the entire serialized request, including
native schema and corrective retries, against the 6,000-token ceiling before every
send. It requires valid measured input usage before accepting the response.
Missing/invalid usage or over-budget input stops acceptance; a critic that cannot
fit leaves its candidate unreviewed and cannot freeze tests. Legacy calls remain
readable. Automatic feature-task generation and selection of these scopes are still
absent; this checkpoint does not demonstrate Qwen-generated task boundaries.

The operator's restore choice is settled and implemented: Welcome offers an explicit
Restore copied project action on supported platforms, with a read-only verified
preview and separate apply/open steps. Existing canonical validators run in a
disposable copy before metadata repairs can be proposed. Apply binds the physical
copy and full observed population, holds both writer leases and retains a separate
recoverable intent/audit. It preserves document/code bytes and the original pending
publication; normal opening performs that publication's existing recovery afterward.
Read-only opening never repairs, and ordinary writable opening refuses an unfinished
restoration. Actual Git/archive tests cover all recorded metadata savepoints,
another copy, committed/pending projects, outside replacements, altered originals
and missing nonempty source history. A real guard mutation proves unreferenced
hash-named objects cannot acquire repair authority.

All 45 generated fixture exports differ only in SHA text/key ordering. Fifteen
existing screenshots were inspected as exact RGB differences: eleven source-hash
updates and four Welcome layouts; two new restoration previews were also inspected.
Accessibility exposed and fixed an incomplete button name and a real startup
black-on-black heading; checks and pixel tolerances were not weakened.
See the [qualification](QUALIFICATION) and [implementation evidence](IMPLEMENTATION).

M11 remains open. Production generation/typed activation stays off, the original
SMTP pilot stays stopped, and the accepted Qwen helper count stays six. There is no
new real-Qwen helper or whole-feature qualification. Next are the approved feature
vertical slice's canonical LLD/plan authority, automatically precise task/context
selection, evolving skills/guards, serial execution and sprint review/close; complete
typed intake/lifecycle and cited synthesis remain required too. The
[next-unit assessment](NEXT) records actual API boundaries and proposed negative
controls, not delivered functionality. Git push/merge/tag and a refreshed transfer
bundle are not part of this checkpoint.
'''
for name in ["HANDOVER.md", "handover/CLAUDE-TRANSFER.md", "handover/M11-EXECUTION-PLAN.md", "handover/M11-REPORT.md"]:
    path = root / name
    text = path.read_text()
    assert heading not in text
    text = text.replace("Latest verified checkpoint: task-owned exact edits", "Earlier verified checkpoint: task-owned exact edits", 1)
    text = text.replace("The copied-project restore-flow choice is pending, and the\noriginal stopped SMTP pilot remains unchanged.", "The copied-project restore-flow choice was pending at that checkpoint; its\nlater implementation is recorded above. The stopped SMTP pilot is unchanged.", 1)
    text = text.replace("project restoration flow choice remains pending.", "project restoration flow choice was pending then; the explicit action is implemented above.")
    prefix = "handover/" if name == "HANDOVER.md" else ""
    paragraph = body.replace("QUALIFICATION", prefix + "work-in-progress/task-budget-restoration-qualification/qualification.json").replace("IMPLEMENTATION", prefix + "work-in-progress/project-restoration-implementation/").replace("NEXT", prefix + "work-in-progress/task-budget-restoration-qualification/next-feature-slice.json")
    title, rest = text.split("\n", 1)
    path.write_text(title + "\n\n" + paragraph + "\n" + rest.lstrip("\n"))

path = root / "handover/research/project-copy-restoration-20261108.md"
text = path.read_text()
text = text.replace("Implementation and qualification are still required. The latest qualified\ncheckpoint is b6372fc; no restore action or automatic permission repair is shipped.", "The explicit action now passes the [source-bound CI and native qualification](../work-in-progress/task-budget-restoration-qualification/qualification.json).\nAutomatic permission repair during ordinary opening remains absent; that opening\nkeeps its existing strict checks. The earlier b6372fc checkpoint did not ship restoration.")
text = text.replace("## Why a choice is requested", "## Original choice boundary, now settled")
text = text.replace("The recommendation keeps ordinary and read-only checks strict. Independent archive\nand other M11 work can continue while this choice is pending.", "The selected explicit action keeps ordinary and read-only checks strict. The\noperator's decision is recorded above and must not be asked again.")
path.write_text(text)

continuation = json.loads((out / "continuation.json").read_text())
continuation.update(state="Full CI and native validation passed; frozen population unchanged", fullCIPassed=True,
                    ciSeconds=q["ci_seconds"], curatedHandoversUpdated=True,
                    writeTiming="Before the authorized local commit; consult Git HEAD for the final commit identity.")
(out / "continuation.json").write_text(json.dumps(continuation, indent=2) + "\n")
print("Updated the four existing handovers and the settled restore proposal after full qualification.")
