"""Update existing handovers only after actual qualification succeeds."""
from pathlib import Path
import json
out=Path(__file__).resolve().parent
root=out.parents[2]
q=json.loads((out/'qualification.json').read_text())
n=json.loads((out/'native-validation.json').read_text())
assert q['mismatches']==[] and q['M11_complete'] is False
heading='Latest verified checkpoint: task-owned exact edits and code-target guards'
paragraph=f'''{heading}
pass full CI in {q['ci_seconds']:.1f}s against {q['source_inputs']} matching source/configuration inputs.
Both {q['core_unit_tests']}-unit core passes succeed ({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), alongside
{q['ui_unit_tests']} UI and {q['browser_and_performance_tests']} browser/performance checks. Keypress p95 is {q['keypress_p95_ms']:g} ms;
scroll is {q['scroll_fps']:.2f} fps with at most {q['maximum_dom_rows']} DOM rows. The {n['bundle_mib']:.2f} MiB macOS app passes
strict local ad-hoc signature verification and actual embedded PDF/DOCX jobs.

Prepared task cards can retain versioned literal edit scopes and whole-file hashes.
Those tasks explicitly select the compatible exact-edit schema; executable checks
and counterexamples use complete reconstructed candidates. Durable saves retain
originals, recover across partial writes and refuse rehashed/changed originals.
Legacy full-file outputs remain readable. Planning now lists actual code files,
binds their permission inventory and refuses existing files labelled new or
read-only write targets. Code output also refuses case aliases of protected
artifacts and ignored build trees. Independent actual-file mutations prove the
permission and overlapping-match guards. The new schema's init-report entry and
SHA changes are audited; all eleven changed screenshots were inspected as exact
RGB deltas without weakening masks, tolerances or assertions.
See the [exact-edit qualification](LINK).

The fresh real-Qwen Engine trial proposed a reviewed Sprint 0 scaffold; it was
not approved as a reconstruction feature. A separate direct two-call development
probe failed compilation and then independent Unicode/size counterexamples.
It stopped unaccepted; the framework primitive is frontier-written. The accepted
Qwen helper count stays six. The [retained trial evidence](TRIAL) records actual
routes, raw calls, immutable oracles and build/source-witness limitations.
Production generation/typed activation and whole-feature Qwen qualification stay
off. M11 remains open: automatic feature-plan/scope selection and execution, the
6,000-token microtask policy, lifecycle/typed intake and cited synthesis still
need implementation. The copied-project restore-flow choice is pending, and the
original stopped SMTP pilot remains unchanged.
'''
for name in ['HANDOVER.md','handover/CLAUDE-TRANSFER.md','handover/M11-EXECUTION-PLAN.md','handover/M11-REPORT.md']:
 p=root/name;text=p.read_text()
 assert heading not in text
 text=text.replace('Latest verified checkpoint: complete ID-allocation','Earlier verified checkpoint: complete ID-allocation',1)
 text=text.replace('Latest local-Qwen follow-up:','Earlier local-Qwen follow-up:',1)
 text=text.replace('Bounded exact edits are operator-approved but still require implementation.','Bounded exact edits were approved at that checkpoint; their later implementation is recorded above.',1)
 prefix='handover/' if name=='HANDOVER.md' else ''
 body=paragraph.replace('LINK',prefix+'work-in-progress/exact-edit-qualification-continuation/qualification.json').replace('TRIAL',prefix+'work-in-progress/exact-edit-targets-continuation/helper-evidence.json')
 first,rest=text.split('\n',1)
 p.write_text(first+'\n\n'+body+'\n'+rest.lstrip('\n'))
p=root/'handover/M11-EXECUTION-PLAN.md'
s=p.read_text().replace('The framework protocol\nis implemented and undergoing full qualification. Prepared task cards can retain','The framework protocol\npasses the qualification reported above. Prepared task cards can retain',1)
p.write_text(s)
print('Updated the four existing handovers after actual full CI and native validation.')
