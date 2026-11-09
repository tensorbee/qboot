"""One frozen real-Engine local-model diagnostic, never target-code qualification."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,sys,tarfile,time,urllib.request
root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-explicit-task-acs-and-classification-20261109'
out.mkdir(exist_ok=False)
def save(name,value):
 with (out/name).open('x') as file:json.dump(value,file,indent=2);file.write('\n')
def local(path,body=None):
 request=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if body is None else json.dumps(body).encode(),headers={'Content-Type':'application/json'})
 with urllib.request.urlopen(request,timeout=30) as response:return json.load(response)
def stop(signum,frame):raise KeyboardInterrupt('real model diagnostic interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':name,'sha256':hashlib.sha256((root/name).read_bytes()).hexdigest()} for name in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'scope':'Fresh synthetic actual-Engine design/task/small surface-classification diagnostic. Every stage uses actual Qwen calls; no manual task repair, plan/code authority or whole-feature qualification.','files':files})
changed=set(subprocess.check_output(['git','diff','--name-only','HEAD','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
changed.update(subprocess.check_output(['git','ls-files','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
with tarfile.open(out/'source-overrides.tar.gz','x:gz') as archive:
 for name in sorted(changed):archive.add(root/name,arcname=name,recursive=False)
save('override-manifest.json',{'baseline_commit':baseline,'files':[f for f in files if f['path'] in changed]})
before=local('api/ps');save('runtime-before.json',before);assert not before['models'],'Do not share an active model trial'
save('model.json',{'version':local('api/version'),'tags':local('api/tags'),'show':local('api/show',{'model':'qwen3.8:27b'})})
active=None;started=time.monotonic()
try:
 with (out/'run.log').open('xb') as log:
  active=subprocess.Popen(['cargo','run','-p','qboot-core','--example','feature_task_trial','--',str(out/'project'),'settled','classifications','none','4'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
  code=active.wait(timeout=1260)
 assert code==0,code
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 actual=[{'path':name,'sha256':hashlib.sha256((root/name).read_bytes()).hexdigest()} for name in sorted(paths)]
 names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
 unchanged=files==actual and sorted(names)==sorted(paths)
 save('source-verification.json',{'inputs':len(files),'allMatch':unchanged,'elapsed_s':time.monotonic()-started})
 after=local('api/ps');save('runtime-after-run.json',after)
 if len(after['models'])==1 and after['models'][0]['name']=='qwen3.8:27b':
  save('owned-runtime-unload.json',local('api/generate',{'model':'qwen3.8:27b','keep_alive':0,'stream':False}))
 save('runtime-after.json',local('api/ps'))
 assert unchanged,'Frozen source changed during trial'
print(str(out),flush=True)
