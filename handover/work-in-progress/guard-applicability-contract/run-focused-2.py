"""Serialized coherent-source checks; stop on the first failure and retain logs."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
out=Path(__file__).resolve().parent
root=out.parents[2]
def snapshot():
 names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],cwd=root,text=True).splitlines()
 return [{'path':n,'sha256':hashlib.sha256((root/n).read_bytes()).hexdigest()} for n in sorted(names) if not n.startswith('handover/') and (root/n).is_file()]
steps=[
 ('format',['cargo','fmt','--all','--check']),
 ('bindings',['cargo','xtask','bindings']),
 ('fixture-audit',['python3',str(out/'audit-fixtures-2.py')]),
 ('workspace-strict-lint',['cargo','clippy','--workspace','--all-targets','--','-D','warnings']),
 ('engine-dispatch',['cargo','test','-p','qboot-core','--test','engine_dispatch']),
 ('model-regressions',['cargo','test','-p','qboot-model']),
 ('guard-producer-controls',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','guard_producer::']),
 ('assurance-regressions',['cargo','test','-p','qboot-core','--test','feature_assurance_proposals']),
 ('task-regressions',['cargo','test','-p','qboot-core','--test','feature_task_proposals']),
 ('testkit-regressions',['cargo','test','-p','qboot-testkit']),
 ('schema-sync',['cargo','xtask','schemas','--check']),
 ('ui-typecheck',['pnpm','-C','app','typecheck']),
 ('ui-lint',['pnpm','-C','app','lint']),
 ('ui-format',['pnpm','-C','app','format:check']),
 ('ui-tests',['pnpm','-C','app','test']),
]
active=None
reports=[]
def stop(s,f):raise KeyboardInterrupt('focused validation interrupted')
for s in (signal.SIGINT,signal.SIGTERM):signal.signal(s,stop)
try:
 for name,argv in steps:
  started=time.monotonic()
  with (out/(name+'-producer-coherent-2.log')).open('xb') as f:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4',CI='1',INSTA_UPDATE='no'),stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=1800)
  report={'step':name,'exit':code,'elapsed_s':time.monotonic()-started}
  reports.append(report);(out/'producer-coherent-progress-2.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True)
  assert code==0,report
  if name=='fixture-audit':
   baseline=snapshot()
   with (out/'producer-coherent-source-manifest-2.json').open('x') as f:json.dump(baseline,f,indent=2);f.write('\n')
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 if 'baseline' in globals():
  match=baseline==snapshot()
  (out/'producer-coherent-source-verification-2.json').write_text(json.dumps({'inputs':len(baseline),'allMatch':match},indent=2)+'\n')
  assert match,'Source changed during coherent validation'
