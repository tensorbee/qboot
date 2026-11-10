"""One bounded Qwen coding task via the real qboot client/code_change protocol.
No generated code is applied or executed by this supervisor."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tarfile,time,urllib.request
base=Path(__file__).resolve().parent;root=base.parents[2];out=root/'handover/research/qwen-applicability-population-indexes-20261110';out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def save(name,v):
 with (out/name).open('x') as f:json.dump(v,f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
def local(path,data=None):
 req=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
 with urllib.request.urlopen(req,timeout=30) as response:return json.load(response)
frozen=json.loads((base/'frozen-harness.json').read_text())
for row in frozen['files']:assert sha((root/row['path']).read_bytes())==row['sha256']
inputs=json.loads((base/'coding-input-prepared.json').read_text());target=root/inputs['scope']['path'];original=target.read_bytes();assert sha(original)==inputs['scope']['source_sha256'] and not target.is_symlink()
save('input.json',inputs);save('frozen-harness.json',frozen)
with (out/'original-source.rs').open('xb') as f:f.write(original);f.flush();os.fsync(f.fileno())
names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(names)];baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'files':files,'supervisor_sha256':sha(Path(__file__).read_bytes()),'scope':'Developer-scoped pure structural leaf with independent frozen controls. Not Engine managed-project task/plan execution or whole-feature proof.'})
changed=set(subprocess.check_output(['git','diff','--name-only','HEAD','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines());changed.update(subprocess.check_output(['git','ls-files','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
with tarfile.open(out/'source-overrides.tar.gz','x:gz') as archive:
 for p in sorted(changed):archive.add(root/p,arcname=p,recursive=False)
save('override-manifest.json',{'baseline_commit':baseline,'files':[r for r in files if r['path'] in changed]})
before=local('api/ps');save('runtime-before.json',before);assert not before['models'],'Do not share an active model allocation'
save('model.json',{'version':local('api/version'),'tags':local('api/tags'),'show':local('api/show',{'model':'qwen3.8:27b'})})
def stop(s,f):raise KeyboardInterrupt('population coding probe interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
active=None;started=time.monotonic()
try:
 with (out/'run.log').open('xb') as log:
  active=subprocess.Popen(['cargo','run','-p','qboot-core','--example','schema_guard_trial','--',str(out)],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
  code=active.wait(timeout=900)
 assert code==0,code
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 actual=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(names)];latest=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
 same=files==actual and sorted(names)==sorted(latest);save('source-verification.json',{'inputs':len(files),'allMatch':same,'target_unchanged':target.read_bytes()==original,'frozen_tests_unchanged':all(sha((root/r['path']).read_bytes())==r['sha256'] for r in frozen['files']),'elapsed_s':time.monotonic()-started})
 after=local('api/ps');save('runtime-after-run.json',after)
 if len(after['models'])==1 and after['models'][0]['name']=='qwen3.8:27b':save('owned-runtime-unload.json',local('api/generate',{'model':'qwen3.8:27b','keep_alive':0,'stream':False}))
 save('runtime-after.json',local('api/ps'));assert same,'Original source changed during coding probe'
print(str(out),flush=True)
