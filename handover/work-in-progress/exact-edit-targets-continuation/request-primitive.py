import json, pathlib, urllib.request, time
base=pathlib.Path('handover/work-in-progress/exact-edit-targets-continuation')
contract=pathlib.Path('handover/work-in-progress/qwen-exact-edit-helper-20261108/runner-module/packet/contract.md').read_text()
conventions=pathlib.Path('handover/work-in-progress/qwen-exact-edit-helper-20261108/runner-module/packet/conventions.md').read_text()
packet={'model':'qwen3.8:27b','messages':[{'role':'system','content':'Implement one precisely specified pure Rust function. Return a JSON object with files:[{path:"implementation.rs",content:"complete Rust source"}] and summary. No markdown. Do not return tests. Follow every invariant and use at most 150 lines. This is an isolated development helper, not a Sprint 0 scaffold. No task, filesystem, command, review or approval authority is granted.'},{'role':'user','content':contract+'\n\n'+conventions+'\n\nImplement reconstruct fully; do not return a stub. The independent tests are already compiled and red. Return only implementation.rs.'}],'temperature':0.2,'max_tokens':6000,'reasoning_effort':'none','stream':False,'response_format':{'type':'json_object'}}
p=base/'primitive-call-1.request.json'
assert not p.exists()
p.write_text(json.dumps(packet,indent=2))
start=time.monotonic()
try:
    with urllib.request.urlopen(urllib.request.Request('http://127.0.0.1:11434/v1/chat/completions',data=json.dumps(packet).encode(),headers={'Content-Type':'application/json'}),timeout=300) as response:
        raw=response.read()
    (base/'primitive-call-1.response.json').write_bytes(raw)
    value=json.loads(json.loads(raw)['choices'][0]['message']['content'])
    (base/'primitive-call-1.artifact.json').write_text(json.dumps(value,indent=2))
    assert len(value['files'])==1 and value['files'][0]['path']=='implementation.rs'
    code=value['files'][0]['content']
    assert len(code.splitlines())<=150
    (base/'primitive-candidate.rs').write_text(code)
    (base/'primitive-call-1.timing.json').write_text(json.dumps({'elapsedSeconds':time.monotonic()-start,'usage':json.loads(raw).get('usage'),'route':'direct isolated development probe; no qboot plan or review acceptance claim'}))
    print('CANDIDATE_RETAINED',len(code.splitlines()))
except Exception as e:
    (base/'primitive-call-1.error.txt').write_text(str(e))
    raise
