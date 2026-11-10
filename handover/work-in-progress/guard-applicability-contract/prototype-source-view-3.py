"""Offline lossless framing experiment. No installed protocol or model calls."""
from pathlib import Path
import copy,json,math,hashlib
out=Path(__file__).resolve().parent
root=out.parents[2]
trial=root/'handover/research/qwen-live-guard-applicability-compact-guide-20261110'
record=json.loads(next((trial/'project/.qboot/features/STORY-001/guard-applicability').rglob('*.json')).read_text())
original=record['model_inputs']
def compact(value):return json.dumps(value,ensure_ascii=False,separators=(',',':'))
def encode(value):
 packet=copy.deepcopy(value);texts=[]
 assert packet.pop('protocol')=='qboot-guard-applicability-inputs-v1'
 assert packet['inputs'].pop('protocol')=='qboot-assurance-model-inputs-v3'
 groups=('approved_documents','assurance_registries','guidance','manifest_declarations','repository_sources')
 for group in groups:
  for i,row in enumerate(packet['inputs']['feature_sources'].get(group,[])):
   if 'text' in row:
    assert isinstance(row['text'],str)
    assert 'engine_text_block' not in row
    texts.append((str(len(texts)),row.pop('text')))
    row['engine_text_block']=len(texts)-1
 guards=packet['inputs'].pop('guards')
 chunks=[b'qboot-guard-source-view-experiment-v3\nOnly @source blocks are literal file text; packet and guard observations are not.\n']
 def add(kind,value):
  data=value.encode();chunks.extend([f'{kind} {len(data)}\n'.encode(),data,b'\n'])
 add('@packet',compact(packet))
 add('@guard_observations',compact(guards))
 for pointer,text in texts:add('@source:'+pointer,text)
 return b''.join(chunks),texts

def decode(data):
 header,remaining=data.split(b'\n',1);assert header==b'qboot-guard-source-view-experiment-v3'
 cue,remaining=remaining.split(b'\n',1);assert cue==b'Only @source blocks are literal file text; packet and guard observations are not.'
 packet=None;guards=None;seen=set()
 while remaining:
  header,remaining=remaining.split(b'\n',1);kind,size=header.rsplit(b' ',1);size=int(size)
  assert size<=len(remaining) and remaining[size:size+1]==b'\n'
  text=remaining[:size].decode();remaining=remaining[size+1:]
  if kind==b'@packet':assert packet is None;packet=json.loads(text)
  elif kind==b'@guard_observations':assert guards is None;guards=json.loads(text)
  else:
   assert kind.startswith(b'@source:');pointer=kind[len(b'@source:'):].decode();assert pointer not in seen;seen.add(pointer)
   index=int(pointer);matches=[]
   for group in ('approved_documents','assurance_registries','guidance','manifest_declarations','repository_sources'):
    for row in packet['inputs']['feature_sources'].get(group,[]):
     if row.get('engine_text_block')==index:matches.append(row)
   assert len(matches)==1 and 'text' not in matches[0]
   assert matches[0].pop('engine_text_block')==index;matches[0]['text']=text
 assert packet is not None and guards is not None and 'guards' not in packet['inputs'];packet['inputs']['guards']=guards
 packet['protocol']='qboot-guard-applicability-inputs-v1';packet['inputs']['protocol']='qboot-assurance-model-inputs-v3'
 return packet

wire,texts=encode(original);assert decode(wire)==original
synthetic=copy.deepcopy(original)
synthetic['inputs']['feature_sources']['repository_sources'][0]['text']+='\r\n@source:/not/a/real/block 999\ncafé 👩🏽‍💻\t\\\"\n'
assert decode(encode(synthetic)[0])==synthetic
before=compact(original);replacement=wire.decode();rows=[]
for f in sorted((trial/'project/.qboot/log/calls').glob('*.json')):
 data=json.loads(f.read_text())
 if not data['role'].startswith('assurance-guard'):continue
 request=data['attempts'][0]['request'];changed=copy.deepcopy(request);occurrences=0
 for message in changed['messages']:
  occurrences+=message['content'].count(before)
  message['content']=message['content'].replace(before,replacement)
 assert occurrences==1,(data['role'],occurrences)
 estimate=lambda value:math.ceil(len(compact(value))/2.6)
 rows.append({'role':data['role'],'original_complete_estimate':estimate(request),'experimental_complete_estimate':estimate(changed),'delta':estimate(changed)-estimate(request)})
report={'scope':'OFFLINE experiment only; no production source changed, no model calls, no semantic qualification. Exact complete request estimates include unchanged actor/schema/candidate.','whole_packet_roundtrip_equal':True,'original_file_texts':len(texts),'UTF8_CRLF_tab_fake_marker_roundtrip_equal':True,'source_text_bytes':sum(len(t.encode()) for p,t in texts),'render_bytes':len(wire),'max_complete_estimate':max(r['experimental_complete_estimate'] for r in rows),'all_under_6000':all(r['experimental_complete_estimate']<=6000 for r in rows),'calls':rows,'render_sha256':hashlib.sha256(wire).hexdigest()}
with (out/'source-view-experiment-3.txt').open('x') as f:f.write(replacement)
with (out/'source-view-experiment-3.json').open('x') as f:json.dump(report,f,indent=2);f.write('\n')
print(json.dumps(report))
