"""Wrong Engine claim source must fail the independent whole-claim oracle."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'engine-claim-mutation';out.mkdir(exist_ok=False)
p=root/'crates/qboot-core/src/review/applicability_meaning/support.rs';assert p.is_file() and not p.is_symlink();original=p.read_bytes();text=original.decode();anchor='reviewed_claim: subject.primary["explanation"]';assert text.count(anchor)==1
with (out/'original-support.rs').open('xb') as f:f.write(original);f.flush();os.fsync(f.fileno())
def sha(b):return hashlib.sha256(b).hexdigest()
with (out/'original.json').open('x') as f:json.dump({'path':str(p.relative_to(root)),'backup':'original-support.rs','sha256':sha(original)},f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
def stop(s,f):raise KeyboardInterrupt('claim source fault interrupted')
for s in (signal.SIGTERM,signal.SIGINT):signal.signal(s,stop)
active=None;started=time.monotonic()
try:
 mutant=text.replace(anchor,'reviewed_claim: subject.artifact["reason"]').encode();p.write_bytes(mutant)
 with (out/'runtime.log').open('xb') as log:
  active=subprocess.Popen(['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','engine_binds_whole_reviewed_claim_without_asking_qwen_to_copy_it'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',INSTA_UPDATE='no'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True);code=active.wait(timeout=900)
 text=(out/'runtime.log').read_text();killed=code!=0 and 'test result: FAILED.' in text and '\nerror[E' not in text
 (out/'result.json').write_text(json.dumps({'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-started,'mutant_sha256':sha(mutant)},indent=2)+'\n');print(json.dumps({'exit':code,'runtime_killed':killed}),flush=True);assert killed
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 p.write_bytes(original);(out/'restoration.json').write_text(json.dumps({'path':str(p.relative_to(root)),'original_sha256':sha(original),'final_sha256':sha(p.read_bytes()),'allMatch':original==p.read_bytes()},indent=2)+'\n')
