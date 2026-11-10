"""Review only the exact new shipped roles/schema and SHA-key changes."""
from pathlib import Path
import hashlib,json,re,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
path='app/src/ipc/fixtures.gen.ts'
before=subprocess.check_output(['git','show','HEAD:'+path],cwd=root,text=True)
after=(root/path).read_text()
def parse(text):
 decoder=json.JSONDecoder();result={}
 for match in re.finditer(r'^export const (\w+):[^\n]* = ',text,re.M):
  value,end=decoder.raw_decode(text,match.end());assert text[end:end+1]==';'
  assert match[1] not in result;result[match[1]]=value
 return result
roles={'assurance-guard-planner','assurance-guard-reviewer','assurance-guard-repairer','assurance-guard-question-reviewer','assurance-guard-meaning-reviewer'}
new_paths={'.qboot/prompts/'+r+'.md' for r in roles}|{'.qboot/schemas/'+name+'.schema.json' for name in ['feature_guard_applicability','feature_guard_findings','feature_guard_applicability_meaning']}
missing_copies={'demoBoot','brokenBoot','staleBoot','lockedBoot','backlogBoot','sprintStaleProposalBoot','sprintProposedBoot','sprintPlannedBoot','sprintReadyBoot'}
changes=[]
def strip_new(value,path=''):
 if isinstance(value,list):
  if path.endswith('/prompts'):
   additions=[x for x in value if isinstance(x,dict) and x.get('role') in roles]
   assert {x['role'] for x in additions}==roles and len(additions)==5,path
   expected=path.split('/')[1] in missing_copies
   assert all(x=={'role':x['role'],'customised':expected} for x in additions),path
   changes.append({'path':path,'added':additions})
   value=[x for x in value if x not in additions]
  if path=='/initReport/written':
   additions=[x for x in value if x in new_paths]
   assert set(additions)==new_paths and len(additions)==8
   changes.append({'path':path,'added':additions})
   value=[x for x in value if x not in new_paths]
  return [strip_new(x,path+'/'+str(n)) for n,x in enumerate(value)]
 if isinstance(value,dict): return {k:strip_new(v,path+'/'+k) for k,v in value.items()}
 return value
def normalize(value):
 if isinstance(value,str):return re.sub(r'[a-f0-9]{64}','<sha256>',value)
 if isinstance(value,list):return [normalize(v) for v in value]
 if isinstance(value,dict):return sorted([(normalize(k),normalize(v)) for k,v in value.items()],key=lambda p:json.dumps(p,sort_keys=True))
 return value
old,new=parse(before),parse(after);assert len(old)==len(new)==45
for role in roles:
 assert (root/'assets/prompts'/f'{role}.md').read_bytes()==(root/'spec/08-prompts'/f'{role}.md').read_bytes()
assert normalize(old)==normalize(strip_new(new)), 'Unexpected structural/content fixture change'
assert any(c['path']=='/initReport/written' for c in changes)
result={'prompt_status_basis':'Nine declared demo/backlog/sprint fixtures lack project prompt copies and therefore preserve existing is_customised(None != default) true semantics. Init-based fixtures carry exact default copies and report false. Only the five new guard role statuses are removed for comparison; all original statuses are compared unchanged.','baseline':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'exports':45,'exact_structural_additions':changes,'remaining_differences':'SHA256 text or hash-keyed order only; every other value identical','fixtureSha256':hashlib.sha256((root/path).read_bytes()).hexdigest()}
with (out/'fixture-audit-2.json').open('x') as f:json.dump(result,f,indent=2);f.write('\n')
print(json.dumps(result))
