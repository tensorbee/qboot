"""Describe all actual question attempts without assigning semantic acceptance."""
from pathlib import Path
import hashlib,json,math,struct
base=Path(__file__).resolve().parent
root=base.parents[2]
def f32(n):return struct.unpack('f',struct.pack('f',n))[0]
for case in ['positive','coupled']:
 out=root/f'handover/research/qwen-population-question-{case}-20261110'
 rows=[]
 for p in sorted((out/'project/.qboot/log/calls').glob('*.json')):
  d=json.loads(p.read_text())
  if d['role'] not in {'assurance-question-projector','assurance-classification-question-reviewer'}:continue
  attempts=[]
  for a in d['attempts']:
   text=json.dumps(a['request'],ensure_ascii=False,separators=(',',':'))
   n=math.ceil(f32(f32(len(text))/f32(2.6)))
   attempts.append({'attempt':a['attempt'],'complete_native_estimate':n,'raw':a['raw'],'reasoning':a.get('reasoning'),'usage':a['usage'],'issues':a['issues'],'error':a.get('error')})
  rows.append({'path':str(p.relative_to(root)),'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'call_id':d['call_id'],'role':d['role'],'status':d['status'],'limit':d.get('input_limit_tokens'),'parsed':d['parsed'],'attempts':attempts})
 result={'scope':'Fresh question components only; historical design/task parents and synthetic classification/whole critics/repair fixtures. This report is descriptive; independent semantic qualification required. No fresh author or whole-feature qualification.','case':case,'calls':rows}
 with (out/'native-question-summary.json').open('x') as f:json.dump(result,f,indent=2);f.write('\n')
 print(case,len(rows),'actual fresh question calls')
