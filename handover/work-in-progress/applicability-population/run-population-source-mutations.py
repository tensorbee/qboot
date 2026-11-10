"""Source-level population binding, freshness, completeness and preflight faults."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent;root=base.parents[2];out=base/'population-source-mutations';out.mkdir(exist_ok=False)
cap='crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/population.rs'
packet=cap[:-3]+'/packet.rs';surface=cap.rsplit('/',1)[0]+'/surface.rs'
controls=[
 ('ignore-held-source-freshness',cap,'        self.parent.require_current()','        Ok(())',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','population_inputs::held_population_refuses_outside_bytes_and_modes_without_rebasing_source_values','--','--exact']),
 ('bind-partial-task',packet,'task: witness(format!("/inputs/tasks/tasks/{task_index}"), task),','task: witness(format!("/inputs/tasks/tasks/{task_index}/behaviour"), &task["behaviour"]),',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','population_inputs::every_original_surface_and_observed_registry_entry_is_bound_without_writes','--','--exact']),
 ('omit-serialized-guards',packet,'        for index in self.indices {','        for index in self.indices {\n            if index.family == Family::Guard { continue; }',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','population_inputs::every_original_surface_and_observed_registry_entry_is_bound_without_writes','--','--exact']),
 ('clone-before-byte-preflight',surface,'    let mut bytes = Counter(0);\n    serde_json::to_writer(&mut bytes, borrowed).map_err(|e| fail(e.to_string()))?;\n    let body = serde_json::to_value(borrowed).map_err(|e| fail(e.to_string()))?;','    let body = serde_json::to_value(borrowed).map_err(|e| fail(e.to_string()))?;\n    let mut bytes = Counter(0);\n    serde_json::to_writer(&mut bytes, &body).map_err(|e| fail(e.to_string()))?;',['cargo','test','-p','qboot-core','--lib','oversized_byte_preflight_stops_streaming_before_the_full_population_is_owned']),
]
sha=lambda b:hashlib.sha256(b).hexdigest()
def snap():
 names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],cwd=root,text=True).splitlines()
 return [{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(names) if not p.startswith('handover/') and (root/p).is_file()]
baseline=snap();(out/'source-manifest.json').write_text(json.dumps(baseline,indent=2)+'\n');reports=[];active=None
originals={p:(root/p).read_bytes() for _,p,_,_,_ in controls}
for path,data in originals.items():
 backup=out/('original-'+Path(path).name)
 with backup.open('xb') as f:f.write(data);f.flush();os.fsync(f.fileno())
with (out/'originals.json').open('x') as f:json.dump([{'path':p,'backup':'original-'+Path(p).name,'sha256':sha(b)} for p,b in originals.items()],f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
def stop(s,f):raise KeyboardInterrupt('population source fault interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
try:
 for name,path,anchor,replacement,argv in controls:
  original=originals[path];assert original.decode().count(anchor)==1,(name,path)
  p=root/path;folder=out/name;folder.mkdir();start=time.monotonic()
  try:
   mutant=original.decode().replace(anchor,replacement).encode();p.write_bytes(mutant)
   with (folder/'runtime.log').open('xb') as log:
    active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',INSTA_UPDATE='no'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True);code=active.wait(timeout=900)
   output=(folder/'runtime.log').read_text();killed=code!=0 and 'test result: FAILED.' in output and '\nerror[E' not in output
   report={'case':name,'exit':code,'runtime_killed':killed,'elapsed_s':time.monotonic()-start,'mutant_sha256':sha(mutant)};reports.append(report);(out/'results.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True);assert killed
  finally:
   if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
   p.write_bytes(original);(folder/'restoration.json').write_text(json.dumps({'path':path,'original_sha256':sha(original),'restored_sha256':sha(p.read_bytes()),'allMatch':original==p.read_bytes()},indent=2)+'\n')
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 for path,data in originals.items():(root/path).write_bytes(data)
 match=baseline==snap();(out/'source-verification.json').write_text(json.dumps({'inputs':len(baseline),'allMatch':match},indent=2)+'\n');assert match,'Restored source differs'
