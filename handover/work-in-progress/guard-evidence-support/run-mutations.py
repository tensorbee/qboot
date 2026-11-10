"""Serial actual source faults. Restore every original byte on success/error/interrupt."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'mutations';out.mkdir(exist_ok=False)
folder='crates/qboot-core/src/review/applicability_meaning/'
paths=[root/(folder+'support.rs'),root/(folder[:-1]+'.rs')]
assert all(p.is_file() and not p.is_symlink() and p.resolve().is_relative_to(root) for p in paths)
original={p:p.read_bytes() for p in paths};active=None;results=[]
# Durable originals permit recovery even if the machine/session dies before finally.
backup=out/'original-source';backup.mkdir()
backup_rows=[]
for p,b in original.items():
 with (backup/p.name).open('xb') as f:f.write(b);f.flush();os.fsync(f.fileno())
 backup_rows.append({'path':str(p.relative_to(root)),'backup':str((backup/p.name).relative_to(base)),'sha256':hashlib.sha256(b).hexdigest()})
with (out/'originals.json').open('x') as f:json.dump(backup_rows,f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
def digest(b):return hashlib.sha256(b).hexdigest()
def stop(s,f):raise KeyboardInterrupt('source fault probe interrupted')
for s in (signal.SIGTERM,signal.SIGINT):signal.signal(s,stop)
cases=[
 ('claim-echo-binding',paths[0],'|| value["claim_quote"].as_str() != claim','|| value["claim_quote"].as_str().is_none()','retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions'),
 ('primary-response-binding',paths[0],'primary_response_hash: artifact_hash(subject.primary),','primary_response_hash: artifact_hash(subject.artifact),','clean_guard_meanings_require_separate_source_bound_evidence_reviews'),
 ('auxiliary-call-uniqueness',paths[1],'.chain(self.evidence_review.iter().map(|r| r.call_id.as_str()))','.chain(std::iter::empty())','retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions'),
 ('negative-support-admission',paths[0],'Ok(self.response()?["ruling"] == "supported")','Ok(self.response()?.is_object())','negative_support_blocks_acceptance_even_with_remaining_valid_replies'),
]
try:
 for name,path,before,after,test in cases:
  assert all(p.read_bytes()==b for p,b in original.items())
  text=original[path].decode();assert text.count(before)==1,(name,'exact source anchor changed')
  mutant=text.replace(before,after).encode();path.write_bytes(mutant);start=time.monotonic()
  with (out/(name+'.log')).open('xb') as f:
   active=subprocess.Popen(['cargo','test','-p','qboot-core','--test','feature_assurance_classifications',test],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',INSTA_UPDATE='no'),stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=900)
  log=(out/(name+'.log')).read_text();killed=code!=0 and 'test result: FAILED.' in log and '\nerror[E' not in log
  path.write_bytes(original[path]);row={'fault':name,'test':test,'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-start,'mutant_sha256':digest(mutant),'restored_sha256':digest(path.read_bytes())}
  results.append(row);(out/'results.json').write_text(json.dumps(results,indent=2)+'\n');print(json.dumps(row),flush=True);assert killed,row
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 for p,b in original.items():p.write_bytes(b)
 (out/'restoration.json').write_text(json.dumps({'allMatch':all(p.read_bytes()==b for p,b in original.items()),'files':[{'path':str(p.relative_to(root)),'original_sha256':digest(b),'final_sha256':digest(p.read_bytes())} for p,b in original.items()]},indent=2)+'\n')
