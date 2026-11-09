"""Offline reconstruction on one immutable observed request, not a fresh model call."""
from pathlib import Path
import copy,hashlib,json,math,re
root=Path(__file__).resolve().parents[3]
old=root/'handover/research/qwen-live-classification-options-first-20261109/project/.qboot/log/calls'
p=next(p for p in old.glob('*.json') if json.loads(p.read_text())['role']=='assurance-classification-reviewer')
body=json.loads(p.read_text())['attempts'][0]['request']
class_path=root/'crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification.rs'
review_path=root/'crates/qboot-core/src/review.rs'
guidance=json.loads(re.search(r'const REVIEW_GUIDANCE: &str = ("(?:[^"\\]|\\.)*");',class_path.read_text())[1])
block=re.search(r'fn stage_lens_instructions.*?match lens \{(.*?)\n        \}',review_path.read_text(),re.S)[1]
lenses={name:json.loads(text) for name,text in re.findall(r'"(faithfulness|gaps|scope|testability|prose)" =>\s*(?:\{\s*)?("(?:[^"\\]|\\.)*")',block)}
assert len(lenses)==5
results=[]
for lens,instruction in lenses.items():
 candidate=copy.deepcopy(body)
 candidate['messages'][0]['content']='Review proposed surface classifications.'+guidance+f'\nRequired classification lens: {lens}\n'+instruction
 candidate['messages'][1]['content']=candidate['messages'][1]['content'].replace('for faithfulness.','for '+lens+'.')
 chars=len(json.dumps(candidate,ensure_ascii=False,separators=(',',':')))
 results.append({'lens':lens,'complete_json_characters':chars,'estimated_tokens':math.ceil(chars/2.6),'under_6000':math.ceil(chars/2.6)<=6000})
record={'scope':'Offline reconstruction using one observed actual complete request, current stage instructions and unchanged normative source/candidate text. Only the task lens changes. Python ceil(chars/2.6) approximates the Rust f32 estimator; it is not fresh HTTP usage, a new candidate measurement, or full-flow qualification. Runtime cap still decides every actual request.','observed_call':str(p.relative_to(root)),'observed_call_sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'current_instruction_sources':{str(p.relative_to(root)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [class_path,review_path]},'lenses':results}
out=Path(__file__).resolve().parent/'recorded-request-preflight.json'
with out.open('x') as f:json.dump(record,f,indent=2);f.write('\n')
assert all(r['under_6000'] for r in results)
print(json.dumps(results))
