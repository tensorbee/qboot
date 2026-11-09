"""Serial full CI and native checks on one frozen source population."""
from pathlib import Path
import json,os,signal,subprocess,sys,time
out=Path(__file__).resolve().parent;root=out.parents[2]
progress=out/'progress.json';active=None

def stop(signum,frame):
 raise KeyboardInterrupt('qualification interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)

def check_sources():
 subprocess.run([sys.executable,str(out/'capture-final-inputs.py'),'--check'],cwd=root,check=True,stdout=subprocess.DEVNULL)

app='target/release/bundle/macos/qboot.app'
stages=[
 ('ci',['cargo','xtask','ci'],'full-ci.log',3600),
 ('native-build',['pnpm','tauri','build','--bundles','app','--no-sign','--ci'],'native-build.log',1800),
 ('native-sign',['codesign','--force','--deep','--sign','-',app],'native-sign.log',60),
 ('native-sign-verify',['codesign','--verify','--deep','--strict','--verbose=2',app],'native-sign-verify.log',60),
 ('native-smoke',[sys.executable,str(out/'native-worker-smoke.py')],'native-smoke.log',60),
 ('admit',[sys.executable,str(out/'finish-qualification.py')],'finish-qualification.log',60),
]
with (out/'tool-preflight.log').open('xb') as log:
 subprocess.run([sys.executable,str(out/'preflight-ci-tools.py')],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=True)
started=time.monotonic();completed=[]
try:
 for stage,argv,filename,limit in stages:
  check_sources()
  path=out/filename;assert not path.exists(),str(path)
  progress.write_text(json.dumps({'stage':stage,'completed':completed,'elapsed_s':time.monotonic()-started},indent=2)+'\n')
  print(json.dumps({'stage':stage,'argv':argv}),flush=True)
  with path.open('xb') as log:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=limit)
  active=None
  assert code==0,(stage,code,str(path))
  check_sources();completed.append(stage)
 progress.write_text(json.dumps({'stage':'complete','completed':completed,'elapsed_s':time.monotonic()-started},indent=2)+'\n')
 print('Complete qualification passed',flush=True)
finally:
 if active is not None and active.poll() is None:
  os.killpg(active.pid,signal.SIGKILL);active.wait()
