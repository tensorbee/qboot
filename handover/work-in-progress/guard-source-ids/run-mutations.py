"""Owned serial source faults; exact originals restored even on interruption."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'mutations';out.mkdir(exist_ok=False)
target=root/'crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/source_view/catalogue.rs'
original=target.read_bytes();source=original.decode();active=None;results=[]
def digest(b):return hashlib.sha256(b).hexdigest()
def stop(s,f):raise KeyboardInterrupt('mutation interrupted')
for s in (signal.SIGTERM,signal.SIGINT):signal.signal(s,stop)
cases=[
 ('wrong-block-quotation','let quote = &selected.text;','let quote = &self.parts[0].text;'),
 ('duplicate-admission','|| refs.iter().collect::<BTreeSet<_>>().len() != refs.len()','|| refs.iter().collect::<BTreeSet<_>>().len() > refs.len()'),
 ('wrong-source-identity','let identity = &self.identities[selected.document];','let identity = &self.identities[0];'),
]
try:
 for name,before,after in cases:
  assert target.read_bytes()==original and source.count(before)==1
  mutant=source.replace(before,after).encode();target.write_bytes(mutant);started=time.monotonic()
  with (out/(name+'.log')).open('xb') as log:
   active=subprocess.Popen(['cargo','test','-p','qboot-core','--lib','source_view::'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',INSTA_UPDATE='no'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=600)
  text=(out/(name+'.log')).read_text();killed=code!=0 and 'test result: FAILED.' in text and '\nerror[E' not in text
  target.write_bytes(original)
  row={'fault':name,'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-started,'mutant_sha256':digest(mutant),'restored_sha256':digest(target.read_bytes())};results.append(row);(out/'results.json').write_text(json.dumps(results,indent=2)+'\n');print(json.dumps(row),flush=True)
  assert killed,row
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 target.write_bytes(original)
 (out/'restoration.json').write_text(json.dumps({'path':str(target.relative_to(root)),'original_sha256':digest(original),'final_sha256':digest(target.read_bytes()),'allMatch':original==target.read_bytes()},indent=2)+'\n')
