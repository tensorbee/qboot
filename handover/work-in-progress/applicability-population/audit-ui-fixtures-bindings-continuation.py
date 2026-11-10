"""No structural fixture changes are authorized for the complete applicability population unit."""
from pathlib import Path
import hashlib,json,re,subprocess
base=Path(__file__).resolve().parent;root=base.parents[2];baseline='809687b'
path='app/src/ipc/fixtures.gen.ts'
before=subprocess.check_output(['git','show',baseline+':'+path],cwd=root,text=True);after=(root/path).read_text()
def parse(text):
 decoder=json.JSONDecoder();result={}
 for match in re.finditer(r'^export const (\w+):[^\n]* = ',text,re.M):
  value,end=decoder.raw_decode(text,match.end());assert text[end:end+1]==';';assert match[1] not in result;result[match[1]]=value
 return result
def normalize(value):
 if isinstance(value,str):return re.sub(r'[a-f0-9]{64}','<sha256>',value)
 if isinstance(value,list):return [normalize(v) for v in value]
 if isinstance(value,dict):return sorted([(normalize(k),normalize(v)) for k,v in value.items()],key=lambda p:json.dumps(p,sort_keys=True))
 return value
old,new=parse(before),parse(after);assert len(old)==len(new)==45
assert normalize(old)==normalize(new),'Unexpected structural/content fixture delta'
result={'baseline':baseline,'exports':45,'structural_additions':[],'remaining_differences':'SHA256 text and hash-keyed order only; every other value identical.','fixtureSha256':hashlib.sha256((root/path).read_bytes()).hexdigest()}
with (base/'ui-fixture-audit-bindings-continuation.json').open('x') as f:json.dump(result,f,indent=2);f.write('\n')
print(json.dumps(result))
