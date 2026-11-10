"""Collect exact native evidence; semantic/prose acceptance remains independent."""
from pathlib import Path
import hashlib,json,math,struct
root=Path(__file__).resolve().parents[3]
def f32(v):return struct.unpack('f',struct.pack('f',v))[0]
def estimate(request):return math.ceil(f32(f32(len(json.dumps(request,ensure_ascii=False,separators=(',',':'))))/f32(2.6)))
for case in ['heading-control','direct-control']:
 out=root/f'handover/research/qwen-guard-evidence-engine-claim-{case}-20261110';rows=[]
 for p in sorted((out/'project/.qboot/log/calls').glob('*assurance-guard-evidence-reviewer*.json')):
  v=json.loads(p.read_text());rows.append({'file':str(p.relative_to(out)),'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'status':v['status'],'parsed':v['parsed'],'attempts':[{'raw':a['raw'],'error':a['error'],'issues':a['issues'],'usage':a['usage'],'complete_native_tokens':estimate(a['request'])} for a in v['attempts']]})
 record_rows=[]
 for p in (out/'project/.qboot/features').glob('*/guard-applicability/*/*/*.json'):
  v=json.loads(p.read_text());record_rows.append({'file':str(p.relative_to(out)),'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'candidate':v['candidate'],'status':v['ledger']['status'],'stop':v['ledger']['stop'],'attempts':v['ledger']['attempts']})
 result={'scope':'Only evidence-support HTTP calls are fresh local Qwen. Parents, whole critics and primary responses are historical/controlled fixtures; no fresh-author/primary-review or whole-feature qualification.','source_verification':json.loads((out/'source-verification.json').read_text()),'runtime_after':json.loads((out/'runtime-after.json').read_text()),'proxy_summary':json.loads((out/'proxy-summary.json').read_text()),'support_calls':rows,'guard_records':record_rows,'independent_assessment':'Pending. No automatic semantic/prose pass assigned.'}
 with (out/'native-call-summary.json').open('x') as f:json.dump(result,f,indent=2);f.write('\n')
 print(json.dumps({'case':case,'support_calls':len(rows),'live_http_attempts':result['proxy_summary']['live_http_attempts'],'source_unchanged':result['source_verification']['allMatch'],'models_released':result['runtime_after']['models']==[],'verdicts':[(r['parsed'] or {}).get('ruling',r['status']) for r in rows]}))
