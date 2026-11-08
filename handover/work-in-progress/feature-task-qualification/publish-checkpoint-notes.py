"""Update existing repository handovers only after current complete qualification."""
from pathlib import Path
import json
out=Path(__file__).resolve().parent
root=out.parents[2]
q=json.loads((out/'qualification.json').read_text());n=json.loads((out/'native-validation.json').read_text())
trial=json.loads((root/'handover/work-in-progress/feature-plan-authority-continuation/qwen-live-1/trial-summary.json').read_text())
assert q['source_inputs']==781 and q['M11_complete'] is False and trial['Qwen_whole_feature_qualified'] is False
old='Latest verified checkpoint: scoped model inputs and explicit copied-project restoration'
heading='Latest verified checkpoint: reviewed private feature-task proposals and retained critic evidence'
body=f'''{heading}
passes full CI in {q['ci_seconds']:.1f}s against {q['source_inputs']} matching source/configuration inputs.
Both {q['core_unit_tests']}-unit core passes succeed ({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), alongside
{q['ui_unit_tests']} UI and {q['browser_and_performance_tests']} browser/performance checks. Keypress p95 is {q['keypress_p95_ms']:g} ms;
scroll is {q['scroll_fps']:.2f} fps with at most {q['maximum_dom_rows']} DOM rows. The {n['bundle_mib']:.2f} MiB macOS app passes
strict local ad-hoc signature verification and real embedded PDF/DOCX jobs.

Feature reviews retain complete admitted whole-candidate critic responses, including
passes, with their actual call IDs, candidate/input/schema/response hashes and
protocol version. Retained design/task handles replay their checks against original
source witnesses; a status flag, changed blocker list or newly claimed file hash
cannot substitute for missing or negative review evidence. An unanswered feature
reviewer question stops planning without rewriting its original severity. Legacy
review wire encoding remains unchanged when the new evidence population is empty.

`ProposeFeatureTasks` now generates and reviews private code-task proposals from an
exact retained feature design. Deterministic preflight preserves approved story and
design tests exactly once, checks criterion/trace coverage, earlier-task dependency
order, inspected context, ordinary permitted targets and literal edit scopes, and
limits estimates to 150 changed lines or the lower project limit. Its card/context
6,000-token preflight is an early refusal check; the final complete per-role feature
execution packets and their compulsory bound are not implemented. The model client
also enforces a lower configured input budget for calls that select a bound. Real
red-first oracles and actual-file quotation/task-size mutations demonstrate the new
guards. All 45 fixture exports differ only in hash text/key ordering; ten changed
Sources screenshots were inspected as exact RGB hash-only differences. Their
baseline refresh preceded the full CI browser phase; production sources stayed fixed.
See the [qualification](QUALIFICATION) and [implementation evidence](IMPLEMENTATION).

The real local-Qwen diagnostic made 11 calls: ten completed and one was cancelled
at its fixed 20-minute developer deadline. Blind review found missing lower-bound
overflow tests and an uncovered verification profile; Qwen repaired both without
manual draft/task/code changes. Mandatory re-review did not finish, no design or task
proposal was published, and task generation was never reached. This synthetic,
developer-settled arithmetic sample is not intent/interview or whole-feature coding
qualification. The shared driver SHA observed during the trial is retained, but concurrent CI
replaced that target and the loaded executable image was not independently pinned;
byte-identical runtime reproduction is not claimed.
See the [raw trial and limitations](TRIAL). Accepted Qwen helper count remains six.

M11 remains open. Feature plan approval, canonical sprint LLD/task publication,
complete skill/guard selection, serial feature execution, as-built evidence and
sprint review/close remain required. Current preflight also does not model context
created by earlier dependency outputs. Complete typed intake/lifecycle and cited
synthesis are still required. Production generation/typed activation stays off,
and the original SMTP pilot stays stopped. The [next vertical slice](NEXT) records
actual remaining authority boundaries, not delivered functionality. This checkpoint
does not qualify native GUI interaction, Linux/Windows desktop or distribution
signing. Push/merge/tag and a refreshed transfer bundle remain separate actions.
'''
for name in ['HANDOVER.md','handover/CLAUDE-TRANSFER.md','handover/M11-EXECUTION-PLAN.md','handover/M11-REPORT.md']:
    path=root/name;text=path.read_text();assert heading not in text and old in text
    text=text.replace(old,old.replace('Latest','Earlier',1),1)
    prefix='handover/' if name=='HANDOVER.md' else ''
    paragraph=body.replace('QUALIFICATION',prefix+'work-in-progress/feature-task-qualification/qualification.json').replace('IMPLEMENTATION',prefix+'work-in-progress/feature-plan-authority-continuation/').replace('TRIAL',prefix+'work-in-progress/feature-plan-authority-continuation/qwen-live-1/trial-summary.json').replace('NEXT',prefix+'work-in-progress/feature-task-qualification/next-vertical-slice.json')
    title,rest=text.split('\n',1);path.write_text(title+'\n\n'+paragraph+'\n'+rest.lstrip('\n'))
print(json.dumps(dict(updated=4,M11_complete=False,Qwen_helper_accepted_count=6)))
