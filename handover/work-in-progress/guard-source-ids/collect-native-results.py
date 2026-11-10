"""Retain exact native call values without assigning semantic pass/fail."""
from pathlib import Path
import hashlib,json,math,struct
root=Path(__file__).resolve().parents[3]
def f32(v):return struct.unpack('f',struct.pack('f',v))[0]
def estimate(request):
 text=json.dumps(request,ensure_ascii=False,separators=(',',':'))
 return math.ceil(f32(f32(len(text))/f32(2.6)))
for case in ['proof-control','status-contrast','positive-control']:
 out=root/f'handover/research/qwen-guard-meaning-individual-ids-{case}-20261110';rows=[]
 for path in sorted((out/'project/.qboot/log/calls').glob('*.json')):
  value=json.loads(path.read_text())
  if value['role'] not in ['assurance-guard-scope-reviewer','assurance-guard-meaning-reviewer']:continue
  rows.append({'file':str(path.relative_to(out)),'sha256':hashlib.sha256(path.read_bytes()).hexdigest(),'role':value['role'],'status':value['status'],'parsed':value['parsed'],'attempts':[{'raw':a['raw'],'error':a['error'],'usage':a['usage'],'complete_request_estimate':estimate(a['request'])} for a in value['attempts']]})
 records=[]
 for path in (out/'project/.qboot/features').glob('*/guard-applicability/*/*/*.json'):
  v=json.loads(path.read_text());records.append({'file':str(path.relative_to(out)),'version':v['version'],'candidate':v['candidate'],'status':v['ledger']['status'],'stop':v['ledger']['stop'],'attempts':v['ledger']['attempts']})
 result={'scope':'Only listed scope/meaning calls are fresh Qwen. Historical parents/classifications and controlled author/critics/unchanged repair are fixtures; this is no fresh-author or whole-feature qualification.','source_verification':json.loads((out/'source-verification.json').read_text()),'runtime_after':json.loads((out/'runtime-after.json').read_text()),'calls':rows,'guard_records':records,'semantic_assessment':'Pending independent inspection; no automatic pass assigned.'}
 with (out/'native-call-summary.json').open('x') as f:json.dump(result,f,indent=2);f.write('\n')
 print(json.dumps({'case':case,'calls':len(rows),'statuses':[(r['parsed'] or {}).get('field',r['status'])+':'+str((r['parsed'] or {}).get('ruling',(r['parsed'] or {}).get('assessed_scope',r['status']))) for r in rows],'source_unchanged':result['source_verification']['allMatch'],'models_released':result['runtime_after']['models']==[]}))
