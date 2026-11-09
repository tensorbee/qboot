from pathlib import Path
import json,os,signal,subprocess,time
out=Path(__file__).resolve().parent;root=out.parents[2]
def stop(signum,frame):raise KeyboardInterrupt('focused validation interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
cases=[('feature-controls',['cargo','test','-p','qboot-core','--test','engine_dispatch','--test','feature_proposals','--test','feature_task_proposals','--test','feature_task_repairer','--test','feature_assurance_proposals','--test','operator_questions']),('logical-controls',['cargo','test','-p','qboot-core','--lib','review::logical_quote_tests']),('critic-controls',['cargo','test','-p','qboot-core','--lib','review::feature_critic::tests']),('legacy-evidence-controls',['cargo','test','-p','qboot-core','--lib','evidence::tests']),('schema-mirrors',['cargo','test','-p','qboot-model','--test','schemas']),('fmt',['cargo','fmt','--all','--check']),('clippy',['cargo','clippy','-p','qboot-core','-p','qboot-model','--all-targets','--','-D','warnings'])]
results=[];active=None
try:
 for name,argv in cases:
  (out/'focused-progress.json').write_text(json.dumps({'active':name,'completed':results},indent=2)+'\n')
  started=time.monotonic()
  with (out/(name+'.log')).open('xb') as log:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=600)
  active=None;assert code==0,(name,code)
  results.append({'stage':name,'exit':code,'elapsed_s':time.monotonic()-started})
 (out/'focused-results.json').write_text(json.dumps(results,indent=2)+'\n')
 print(json.dumps(results),flush=True)
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
