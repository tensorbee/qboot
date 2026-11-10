"""Serialized coherent-source checks; stop on the first failure and retain logs."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent
out=base/'focused-restored-guide'
out.mkdir(exist_ok=False)
root=base.parents[2]
def snapshot():
 names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],cwd=root,text=True).splitlines()
 return [{'path':n,'sha256':hashlib.sha256((root/n).read_bytes()).hexdigest()} for n in sorted(names) if not n.startswith('handover/') and (root/n).is_file()]
steps=[
 ('classification-regressions',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications']),
 ('population-leaf',['cargo','test','-p','qboot-core','--lib','population::index_tests']),
 ('shared-byte-preflight',['cargo','test','-p','qboot-core','--lib','surface::tests::']),
 ('catalogue-anchor',['cargo','test','-p','qboot-core','--lib','population_inspection_preserves_a_known_catalogue_authority_anchor']),
 ('strict-core-lint',['cargo','clippy','--jobs','1','-p','qboot-core','--all-targets','--','-D','warnings']),
 ('schema-sync',['cargo','xtask','schemas','--check']),
]

active=None
reports=[]
baseline=snapshot()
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
   baseline=snapshot()
   with (out/'producer-coherent-source-manifest-2.json').open('x') as f:json.dump(baseline,f,indent=2);f.write('\n')
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 if 'baseline' in globals():
  match=baseline==snapshot()
  (out/'source-verification.json').write_text(json.dumps({'inputs':len(baseline),'allMatch':match},indent=2)+'\n')
  assert match,'Source changed during coherent validation'
