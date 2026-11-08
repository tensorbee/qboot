"""Describe the actual bounded live run without converting partial reviews into acceptance."""
from pathlib import Path
import hashlib,json
out=Path(__file__).resolve().parent
project=out/'project'
files=sorted((project/'.qboot/log/calls').glob('*.json'))
rows=[];findings=[];drafts=[]
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
for f in files:
    call=json.loads(f.read_text());value=call.get('parsed');attempts=call['attempts']
    rows.append(dict(path=str(f.relative_to(out)),sha256=sha(f),call_id=call['call_id'],role=call['role'],status=call['status'],error_code=call['error_code'],attempts=len(attempts),total_ms=call['total_ms'],usage=[a.get('usage') for a in attempts]))
    if isinstance(value,dict):
        for finding in value.get('findings',[]):findings.append(dict(call=call['call_id'],lens=value['lens'],finding=finding))
        if call['role'] in ['feature-designer','repairer']:drafts.append(dict(call=call['call_id'],role=call['role'],candidate=value))
outcome=json.loads((out/'outcome.json').read_text())
assert outcome['timed_out'] and outcome['result']=={'error':'the call was cancelled'}
assert len(rows)==11 and sum(r['status']=='ok' for r in rows)==10 and rows[-1]['status']=='cancelled'
assert [r['role'] for r in rows].count('task-carder')==0 and len(findings)==2 and len(drafts)==2
assert not (project/'.qboot/features').exists()
completed=[u for r in rows for u in r['usage'] if u is not None]
assert all(not u['estimated'] for u in completed)
assert sha(project/'src/lib.rs')=='a33db20869249b28af01c8e0cde00b70a603f5aa4bb715aae2044b84dbdd9c8e'
source=json.loads((out/'source-witness.json').read_text())
root=out.parents[3]
assert all(sha(root/r['path'])==r['sha256'] for r in source['source_files'])
driver_current_sha=sha(root/source['driver']['path'])
driver_current_matches=driver_current_sha==source['driver']['sha256']
summary=dict(driver_witness=dict(captured=source['driver'],current_sha256=driver_current_sha,current_matches_captured=driver_current_matches,limitation='The SHA was observed from the shared target executable while the trial was live; the loaded executable image was not independently pinned. Concurrent CI may replace that target. Exact source witnesses and the observed SHA are retained, but original executable bytes were not archived and byte-identical runtime reproduction is not claimed.'),scope='Synthetic developer-approved arithmetic story through the real ProposeFeatureDesign Engine command; planned ProposeFeatureTasks was never reached. Not an intent/interview or whole-feature coding qualification.',model='Local qwen3.8:27b via Ollama profile; weights not cryptographically pinned; no Doctor qualification',calls=rows,elapsed_ms=outcome['elapsed_ms'],deadline_seconds=1200,outcome='Diagnostic deadline cancelled the fourth critic of the repaired design; no reviewed proposal was published.',observed_first_pass_findings=findings,draft_responses=drafts,measured_completed_input_tokens=dict(min=min(u['prompt_tokens'] for u in completed),max=max(u['prompt_tokens'] for u in completed)),positive_observation='Blind review found missing lower-bound overflow tests and default-command/profile coverage. Qwen repaired both without manual draft/task/code changes, then re-review began.',limits=['The repaired design did not complete its mandatory review','No task-carder call occurred','No plan approval, task execution, compiler check or independent target-code acceptance occurred','The 6000-token code-task bound is not qualified by these design-role measurements','This sample starts with a fictitious developer-settled contract, not an operator interview','The fixed diagnostic time allowance, rather than a proven planning or code defect, ended the run'],proposed_framework_lessons=['Carry exact test setup and verification profiles into generated execution packets, rather than retaining names alone','Measure real critic latency and allocate a sufficient development-trial time allowance without dropping mandatory review lenses or weakening evidence checks','Retain original input witnesses and completed call evidence across long-running work; never invent a passing status after cancellation'],Qwen_helper_accepted_count=6,Qwen_whole_feature_qualified=False,M11_complete=False)
(out/'trial-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps(dict(calls=len(rows),completed=10,cancelled=1,admitted_blocking_findings=len(findings),task_calls=0,published_proposals=0,deadline_seconds=1200,measured_completed_prompt_tokens=summary['measured_completed_input_tokens'],source_files_match=True,driver_matches=driver_current_matches)))
