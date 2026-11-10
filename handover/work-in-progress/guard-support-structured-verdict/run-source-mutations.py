"""Independent runtime source faults; durable originals and exact restoration."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'source-mutations';out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def stop(s,f):raise KeyboardInterrupt('structured support source fault interrupted')
for s in (signal.SIGINT,signal.SIGTERM):signal.signal(s,stop)
controls=[
 ('open-auxiliary-prose','assets/schemas/feature_guard_evidence_support.schema.json','"additionalProperties": false','"additionalProperties": true',['cargo','test','-p','qboot-model','--test','guard_evidence_support','support_verdict_leaves_explanatory_wording_to_the_engine','--','--exact']),
 ('wrong-negative-wording','crates/qboot-core/src/review/applicability_meaning.rs','return support.explanation();','return support.explanation().map(|_| "Meaning not established.".into());',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','guard_structured_support::structured_support_keeps_actual_json_separate_from_fixed_engine_words','--','--exact']),
 ('unbound-auxiliary-field','crates/qboot-core/src/review/applicability_meaning/support.rs','if value["field"].as_str() != Some(self.subject.field) {','if false && value["field"].as_str() != Some(self.subject.field) {',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','guard_producer::retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions','--','--exact']),
]
reports=[];active=None
for name,path,anchor,replacement,argv in controls:
 p=root/path;assert p.is_file() and not p.is_symlink();original=p.read_bytes();assert original.decode().count(anchor)==1
 folder=out/name;folder.mkdir()
 with (folder/'original').open('xb') as f:f.write(original);f.flush();os.fsync(f.fileno())
 with (folder/'original.json').open('x') as f:json.dump({'path':path,'sha256':sha(original),'backup':'original'},f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
 started=time.monotonic()
 try:
  mutant=original.decode().replace(anchor,replacement).encode();p.write_bytes(mutant)
  with (folder/'runtime.log').open('xb') as log:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',INSTA_UPDATE='no'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=900)
  output=(folder/'runtime.log').read_text();killed=code!=0 and 'test result: FAILED.' in output and '\nerror[E' not in output
  report={'case':name,'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-started,'mutant_sha256':sha(mutant)}
  reports.append(report);(out/'results.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True)
  assert killed,report
 finally:
  if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
  p.write_bytes(original)
  (folder/'restoration.json').write_text(json.dumps({'path':path,'original_sha256':sha(original),'final_sha256':sha(p.read_bytes()),'allMatch':original==p.read_bytes()},indent=2)+'\n')
