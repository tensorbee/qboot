"""Serialized coherent-source checks; stop on the first failure and retain logs."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent
out=base/'checkpoint-validation-resumed'
out.mkdir(exist_ok=False)
root=base.parents[2]
def snapshot():
 names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],cwd=root,text=True).splitlines()
 return [{'path':n,'sha256':hashlib.sha256((root/n).read_bytes()).hexdigest()} for n in sorted(names) if not n.startswith('handover/') and (root/n).is_file()]
steps=[
 ('prepare-debug-extractor',['cargo','xtask','extractor']),
 ('workspace-strict-lint',['cargo','clippy','--jobs','1','--workspace','--all-targets','--','-D','warnings']),
 ('bindings-generate',['cargo','xtask','bindings']),
 ('fixture-audit',['python3',str(base/'audit-ui-fixtures.py')]),
 ('engine-dispatch',['cargo','test','-p','qboot-core','--test','engine_dispatch']),
 ('task-regressions',['cargo','test','-p','qboot-core','--test','feature_task_proposals']),
 ('testkit-regressions',['cargo','test','-p','qboot-testkit']),
 ('schema-sync',['cargo','xtask','schemas','--check']),
 ('bindings-check',['cargo','xtask','bindings','--check']),
 ('ui-typecheck',['pnpm','-C','app','typecheck']),
 ('ui-lint',['pnpm','-C','app','lint']),
 ('ui-format',['pnpm','-C','app','format:check']),
 ('ui-tests',['pnpm','-C','app','test']),
]

steps=steps[2:]
active=None
reports=[]
baseline=snapshot()
original=json.loads((base/"checkpoint-validation/source-manifest.json").read_text())
assert baseline==original,"Retry source differs from initial frozen run"
(out/"predecessor.json").write_text(json.dumps({"run":"checkpoint-validation","completed":["prepare-debug-extractor","workspace-strict-lint"],"bindings_generation":"Owned sleeping compiler terminated; exact retry, not a pass."},indent=2)+"\n")
(out/'source-manifest.json').write_text(json.dumps(baseline,indent=2)+'\n')
def stop(s,f):raise KeyboardInterrupt('focused validation interrupted')
for s in (signal.SIGINT,signal.SIGTERM):signal.signal(s,stop)
try:
 for name,argv in steps:
  started=time.monotonic()
  with (out/(name+'.log')).open('xb') as f:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',CI='1',INSTA_UPDATE='no',QBOOT_GUARD_QUESTION_CAPTURE=str(out/'conditional-question-capture')),stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=1800)
  report={'step':name,'exit':code,'elapsed_s':time.monotonic()-started}
  reports.append(report);(out/'results.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True)
  assert code==0,report
  if name=='fixture-audit':
   original_map={r['path']:r['sha256'] for r in baseline};latest=snapshot();latest_map={r['path']:r['sha256'] for r in latest}
   changed={p for p in set(original_map)|set(latest_map) if original_map.get(p)!=latest_map.get(p)}
   assert changed <= {'app/src/ipc/bindings.gen.ts','app/src/ipc/fixtures.gen.ts'},changed
   (out/'generated-delta.json').write_text(json.dumps({'paths':sorted(changed),'fixture_audit_passed':True},indent=2)+'\n')
   baseline=latest
   with (out/'producer-coherent-source-manifest-2.json').open('x') as f:json.dump(baseline,f,indent=2);f.write('\n')
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 if 'baseline' in globals():
  match=baseline==snapshot()
  (out/'source-verification.json').write_text(json.dumps({'inputs':len(baseline),'allMatch':match},indent=2)+'\n')
  assert match,'Source changed during coherent validation'
