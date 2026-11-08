"""Compare each generated JSON fixture to the committed baseline without hiding fields."""
from pathlib import Path
import subprocess, re, json, hashlib
out=Path(__file__).resolve().parent
root=out.parents[2]
path='app/src/ipc/fixtures.gen.ts'
before=subprocess.check_output(['git','show','19fc325:'+path],cwd=root,text=True)
after=(root/path).read_text()
def parse(text):
    decoder=json.JSONDecoder(); result={}
    for match in re.finditer(r'^export const (\w+):[^\n]* = ',text,re.M):
        value,end=decoder.raw_decode(text,match.end())
        assert text[end:end+1]==';'
        assert match[1] not in result
        result[match[1]]=value
    return result
def norm(value):
    if isinstance(value,str):return re.sub(r'[a-f0-9]{64}','<sha256>',value)
    if isinstance(value,list):return [norm(item) for item in value]
    if isinstance(value,dict):
        pairs=[(norm(k),norm(v)) for k,v in value.items()]
        return sorted(pairs,key=lambda p:json.dumps(p,sort_keys=True))
    return value
b=parse(before);a=parse(after)
assert len(b)==len(a)==45
expected=json.loads(json.dumps(b))
added='.qboot/schemas/code_change_exact.schema.json'
assert added not in expected['initReport']['written']
position=expected['initReport']['written'].index('.qboot/schemas/code_change.schema.json')+1
expected['initReport']['written'].insert(position,added)
assert norm(a)==norm(expected), 'A change beyond the reviewed new schema entry and SHA values remains.'
r={'baseline':'19fc325','exports':len(a),'differences':'Exactly one reviewed initReport.written addition for .qboot/schemas/code_change_exact.schema.json, plus SHA256 text and hash-keyed ordering; every other recursive value and snapshot version matches.','fixture_sha256':hashlib.sha256((root/path).read_bytes()).hexdigest()}
(out/'fixture-diff-audit.json').write_text(json.dumps(r,indent=2)+'\n')
print(json.dumps(r))
