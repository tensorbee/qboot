"""Compare all exported fixture values; admit only SHA256/key-order changes."""
from pathlib import Path
import hashlib,json,re,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
path='app/src/ipc/fixtures.gen.ts'
def parse(text):
 decoder=json.JSONDecoder();result={}
 for match in re.finditer(r'^export const (\w+):[^\n]* = ',text,re.M):
  value,end=decoder.raw_decode(text,match.end());assert text[end:end+1]==';'
  assert match[1] not in result;result[match[1]]=value
 return result
def normalize(value):
 if isinstance(value,str):return re.sub(r'[a-f0-9]{64}','<sha256>',value)
 if isinstance(value,list):return [normalize(v) for v in value]
 if isinstance(value,dict):return sorted([(normalize(k),normalize(v)) for k,v in value.items()],key=lambda p:json.dumps(p,sort_keys=True))
 return value
def strip_new(value):
 paths={'.qboot/schemas/'+name+'.schema.json' for name in ('feature_classification_literal_findings','feature_critic_refusal')}
 written=value['initReport']['written']
 additions=[p for p in written if p in paths]
 assert len(additions)==2 and set(additions)==paths,additions
 value['initReport']['written']=[p for p in written if p not in paths]
 return value
old=parse(subprocess.check_output(['git','show','HEAD:'+path],cwd=root,text=True));new=parse((root/path).read_text())
assert len(old)==len(new)==45
assert normalize(old)==normalize(strip_new(new)),'Unexpected structural/content fixture change'
report={'baseline':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'exports':45,'differences':'Exactly two added bundled schema paths in initReport/written; remaining changes SHA256 text or hash-keyed order only; all other values identical','fixture_sha256':hashlib.sha256((root/path).read_bytes()).hexdigest()}
with (out/'fixture-audit.json').open('x') as f:json.dump(report,f,indent=2);f.write('\n')
print(json.dumps(report))
