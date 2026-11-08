import json,pathlib,urllib.request,time
base=pathlib.Path('handover/work-in-progress/exact-edit-targets-continuation')
packet=json.loads((base/'primitive-call-1.request.json').read_text())
packet['messages'][1]['content'] += '\n\nRepair this candidate within the same exact contract; return the entire corrected implementation.rs.\n\nCandidate:\n'+(base/'primitive-candidate.rs').read_text()+'\n\nActual compiler output:\n'+(base/'primitive-compile-1.log').read_text()+'\n\nIndependent source review: Rust str::matches does not count overlapping matches. Matching must include every UTF-8 character boundary. Sort each replacement together with its original range; sorting ranges alone breaks request-order independence and can panic. Compute the exact final byte count by checked removal of all matched original lengths and checked addition of all replacement lengths; shrinking edits must allow the final bound to pass. Recheck every declared invariant.'
assert not (base/'primitive-call-2.request.json').exists()
(base/'primitive-call-2.request.json').write_text(json.dumps(packet,indent=2))
start=time.monotonic()
with urllib.request.urlopen(urllib.request.Request('http://127.0.0.1:11434/v1/chat/completions',data=json.dumps(packet).encode(),headers={'Content-Type':'application/json'}),timeout=300) as response:raw=response.read()
(base/'primitive-call-2.response.json').write_bytes(raw)
value=json.loads(json.loads(raw)['choices'][0]['message']['content'])
(base/'primitive-call-2.artifact.json').write_text(json.dumps(value,indent=2))
assert len(value['files'])==1 and value['files'][0]['path']=='implementation.rs'
code=value['files'][0]['content']
assert len(code.splitlines())<=150
(base/'primitive-candidate-2.rs').write_text(code)
(base/'primitive-call-2.timing.json').write_text(json.dumps({'elapsedSeconds':time.monotonic()-start,'usage':json.loads(raw).get('usage'),'route':'direct isolated development probe; human/frontier source-review feedback included; no Qwen-only or qboot acceptance claim'}))
print('REPAIRED_CANDIDATE_RETAINED',len(code.splitlines()))
