"""Aggregate only completed tests from the two byte-identical corrected-source runs."""
from pathlib import Path
import hashlib,json
base=Path(__file__).resolve().parent
partial=base/'focused-restored-guide'
rest=base/'focused-remaining'
report=json.loads((base/'restored-guide-timeout-and-resume.json').read_text())
def passed(path):
 text=path.read_text()
 assert ' ... FAILED' not in text
 return {line[5:-7] for line in text.splitlines() if line.startswith('test ') and line.endswith(' ... ok')}
first=passed(partial/'classification-regressions.log')
second=passed(rest/'classification-remaining.log')
assert first==set(report['passed']) and second==set(report['pending'])
assert not first&second and len(first|second)==68
assert json.loads((partial/'source-manifest.json').read_text())==json.loads((rest/'source-manifest.json').read_text())
assert json.loads((partial/'source-verification.json').read_text())['allMatch']
assert json.loads((rest/'source-verification.json').read_text())['allMatch']
steps=json.loads((rest/'results.json').read_text())
assert len(steps)==6 and all(s['exit']==0 for s in steps)
leaf=json.loads((base/'leaf-application.json').read_text())
root=base.parents[2]
assert hashlib.sha256((root/leaf['path']).read_bytes()).hexdigest()==leaf['new_sha256']
result={'scope':'Focused corrected-source coverage only, not full CI/native/platform/whole-feature qualification. The initial restored-guide run timed out; it is not reported as a completed suite. Its55 completed passing controls plus13 completed passing continuation controls cover all68 enumerated tests on byte-identical source.','classification_tests_passed':68,'partial_run_passed':55,'continuation_passed':13,'source_inputs':998,'source_manifests_identical':True,'allMatch':True,'remaining_steps':steps,'qwen_leaf_sha256':leaf['new_sha256'],'qwen_leaf_frontier_edits':'rustfmt only'}
with (base/'focused-aggregate.json').open('x') as f:json.dump(result,f,indent=2);f.write('\n')
print(json.dumps(result,indent=2))
