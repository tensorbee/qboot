"""Actual Qwen leaf source faults against frozen external controls; exact restore."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tempfile,time,shutil,stat
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'leaf-source-mutations';out.mkdir(exist_ok=False)
p=root/'crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/population/indexes.rs';test=p.with_name('index_tests.rs');original=p.read_bytes();sha=lambda b:hashlib.sha256(b).hexdigest()
assert sha(original)==json.loads((base/'leaf-application.json').read_text())['new_sha256'];test_hash=sha(test.read_bytes())
with (out/'original-indexes.rs').open('xb') as f:f.write(original);f.flush();os.fsync(f.fileno())
with (out/'original.json').open('x') as f:json.dump({'path':str(p.relative_to(root)),'sha256':sha(original),'backup':'original-indexes.rs','frozen_tests_sha256':test_hash},f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
qa=Path(tempfile.mkdtemp(prefix='qboot-population-leaf-faults-',dir='/private/tmp'));active=None;reports=[]
harness='mod population {\n#[path = '+json.dumps(str(p))+']\nmod indexes;\n#[path = '+json.dumps(str(test))+']\nmod index_tests;\n}\n';(out/'harness.rs').write_text(harness)
def stop(s,f):raise KeyboardInterrupt('population source fault interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
controls=[('omit-guards','for item in 0..guards {','for item in 0..0 {'),('disable-hard-cap','if total > HARD_LIMIT || total > caller_limit {','if total > caller_limit {'),('remove-empty-shortcut','    if total == 0 {\n        return Ok(Vec::new());\n    }\n','')]
try:
 for name,anchor,replacement in controls:
  assert original.decode().count(anchor)==1
  folder=out/name;folder.mkdir();mutant=original.decode().replace(anchor,replacement).encode();started=time.monotonic()
  try:
   p.write_bytes(mutant);binary=qa/name
   for stage,argv in [('compile',['rustc','--edition=2024','--test','-F','unsafe_code',str(out/'harness.rs'),'-o',str(binary)]),('runtime',[str(binary)])]:
    with (folder/(stage+'.log')).open('xb') as log:
     active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True);code=active.wait(timeout=30)
    if stage=='compile':assert code==0,'Compile-only failures do not count'
   text=(folder/'runtime.log').read_text();killed=code!=0 and 'test result: FAILED.' in text
   report={'case':name,'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-started,'mutant_sha256':sha(mutant),'binary_sha256':sha(binary.read_bytes())};reports.append(report);(out/'results.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True);assert killed
  finally:
   if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
   p.write_bytes(original);(folder/'restoration.json').write_text(json.dumps({'original_sha256':sha(original),'restored_sha256':sha(p.read_bytes()),'allMatch':original==p.read_bytes(),'tests_unchanged':sha(test.read_bytes())==test_hash},indent=2)+'\n')
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 p.write_bytes(original);size=sum(x.lstat().st_size for x in qa.rglob('*') if stat.S_ISREG(x.lstat().st_mode));shutil.rmtree(qa)
 (out/'cleanup-and-restoration.json').write_text(json.dumps({'path':str(qa),'owner':'qboot population leaf source-fault binaries','removed':not qa.exists(),'ordinary_bytes_removed':size,'physical_reclaim':'Unmeasured','source_restored':p.read_bytes()==original,'tests_unchanged':sha(test.read_bytes())==test_hash},indent=2)+'\n')
