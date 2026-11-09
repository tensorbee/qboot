"""Freeze/recheck source, configuration, review tools and immutable guard evidence."""
from pathlib import Path
import hashlib,json,subprocess,sys
out=Path(__file__).resolve().parent;root=out.parents[2]
roots=['.cargo','app','assets','crates','spec','tools','xtask','Cargo.lock','Cargo.toml','clippy.toml','package.json','pnpm-lock.yaml','pnpm-workspace.yaml','rustfmt.toml']
names=set(subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--',*roots],cwd=root,text=True).splitlines())
previous=json.loads((root/'handover/work-in-progress/assurance-classification-qualification-3/source-manifest-final.json').read_text())
names.update(f['path'] for f in previous['files'] if f['path'].startswith('handover/'))
for name in ['bindings.log','typescript.log','fixture-audit.log','sources.log','qualification-config.json','capture-final-inputs.py','audit-fixtures.py','preflight-ci-tools.py','run-qualification.py','finish-qualification.py','native-worker-smoke.py','review-source-pixels.py','fixture-audit.json','source-baseline-pixel-audit.json','pixel-review-environment.json','pixel-review-environment.log','pixel-review-cleanup.json','pixel-review.log','guard-source-preflight.json']:
 names.add(str((out/name).relative_to(root)))
renewal=root/'handover/work-in-progress/scoped-field-guard-renewal'
for path in renewal.rglob('*'):
 if path.is_file() and '__pycache__' not in path.parts:names.add(str(path.relative_to(root)))
names.update(['handover/work-in-progress/assurance-classification-qualification-1/full-ci.log','handover/work-in-progress/assurance-classification-qualification-1/qualification-run.log','handover/work-in-progress/assurance-classification-qualification-1/failed-source-verification.json'])
names.update(['handover/work-in-progress/assurance-classification-qualification-2/full-ci.log','handover/work-in-progress/assurance-classification-qualification-2/qualification-run.log','handover/work-in-progress/assurance-classification-qualification-2/failed-source-verification.json'])
config=json.loads((out/'qualification-config.json').read_text())
for report in config['guard_reports']:names.add(report['path'])
for path in (out/'reviewed-source-images').glob('*.png'):names.add(str(path.relative_to(root)))
for path in out.glob('source-baseline-contact-*.png'):names.add(str(path.relative_to(root)))

for folder in ['handover/work-in-progress/critic-refinement','handover/work-in-progress/assurance-question-order', 'handover/research/qwen-live-classification-options-first-20261109', 'handover/research/qwen-explicit-classification-review-20261109','handover/research/qwen-exact-critic-refinement-20261109','handover/research/qwen-target-behaviour-refinement-20261109','handover/research/qwen-scoped-field-refinement-20261109']:
 for path in (root/folder).rglob('*'):
  if path.is_file() and '__pycache__' not in path.parts:names.add(str(path.relative_to(root)))
names.update(['handover/research/exact-critic-refinement-design-20261109.md','handover/research/single-field-critic-design-20261109.md'])

files=[]
for name in sorted(names):
 path=root/name;assert path.is_file() and not path.is_symlink(),name
 data=path.read_bytes();files.append({'path':name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)})
target=out/'source-manifest-final.json'
if '--check' in sys.argv:
 assert files==json.loads(target.read_text())['files'],'Source, tool, evidence bytes or population changed'
else:
 assert not target.exists(),'Never replace a frozen manifest'
 target.write_text(json.dumps({'baseline_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'scope':config['scope'],'files':files},indent=2)+'\n')
print(json.dumps({'inputs':len(files),'allMatch':True,'manifestSha256':hashlib.sha256(target.read_bytes()).hexdigest()}))
