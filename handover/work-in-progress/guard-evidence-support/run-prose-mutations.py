"""Prove the clipping predicate and its actual Guard admission wiring are necessary."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'prose-mutations';out.mkdir(exist_ok=False)
folder=root/'crates/qboot-core/src/review/applicability_meaning'
helper=folder/'prose.rs';parent=folder.with_suffix('.rs');original={p:p.read_bytes() for p in [helper,parent]}
assert all(p.is_file() and not p.is_symlink() for p in original)
backup=out/'original-source';backup.mkdir();manifest=[]
for p,b in original.items():
 with (backup/p.name).open('xb') as f:f.write(b);f.flush();os.fsync(f.fileno())
 manifest.append({'path':str(p.relative_to(root)),'backup':str((backup/p.name).relative_to(base)),'sha256':hashlib.sha256(b).hexdigest()})
with (out/'originals.json').open('x') as f:json.dump(manifest,f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
active=None;results=[]
def digest(b):return hashlib.sha256(b).hexdigest()
def stop(s,f):raise KeyboardInterrupt('prose source fault interrupted')
for s in (signal.SIGINT,signal.SIGTERM):signal.signal(s,stop)
text=original[helper].decode();a=text.index('pub(super) fn issue(');b=text.index('\n#[cfg(test)]',a)
noop=text[:a]+"pub(super) fn issue(_text: &str) -> Option<&'static str> { None }\n"+text[b:]
text=original[parent].decode();anchor='if self.config.stage == Stage::Guard\n            && let Some(text) = value["explanation"]';assert text.count(anchor)==1
unwired=text.replace(anchor,'if self.config.stage == Stage::Skill\n            && let Some(text) = value["explanation"]')
cases=[('clipping-predicate',helper,noop,['--lib','applicability_meaning::prose::']),('guard-admission-wiring',parent,unwired,['--test','feature_assurance_classifications','retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions'])]
try:
 for name,path,mutant,args in cases:
  assert all(p.read_bytes()==b for p,b in original.items());path.write_text(mutant);start=time.monotonic()
  with (out/(name+'.log')).open('xb') as log:
   active=subprocess.Popen(['cargo','test','-p','qboot-core']+args,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',INSTA_UPDATE='no'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True);code=active.wait(timeout=900)
  log=(out/(name+'.log')).read_text();killed=code!=0 and 'test result: FAILED.' in log and '\nerror[E' not in log
  path.write_bytes(original[path]);row={'fault':name,'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-start,'mutant_sha256':digest(mutant.encode()),'restored_sha256':digest(path.read_bytes())};results.append(row);(out/'results.json').write_text(json.dumps(results,indent=2)+'\n');print(json.dumps(row),flush=True);assert killed,row
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 for p,b in original.items():p.write_bytes(b)
 (out/'restoration.json').write_text(json.dumps({'allMatch':all(p.read_bytes()==b for p,b in original.items()),'files':[{'path':str(p.relative_to(root)),'original_sha256':digest(b),'final_sha256':digest(p.read_bytes())} for p,b in original.items()]},indent=2)+'\n')
