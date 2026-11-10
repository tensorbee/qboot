"""Serial actual-source fault trials; require runtime kills and exact restoration."""
from pathlib import Path
import hashlib,json,os,subprocess,time
out=Path(__file__).resolve().parent/'producer-proofs';out.mkdir(exist_ok=False)
root=out.parents[3]
records='crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/records.rs'
meaning='crates/qboot-core/src/review/applicability_meaning.rs'
scope='crates/qboot-core/src/execution.rs'
reader='guard_producer::retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions'
trials=[
 ('lost-frozen-scope',scope,'        return Ok(true);\n    }\n    if kind == "feature_guard_applicability"', '        return Ok(false);\n    }\n    if kind == "feature_guard_applicability"','guard_producer::guard_review_scopes_require_frozen_sources_without_execution_authority'),
 ('reused-critic-call',records,'if !calls.insert(call) {\n                    return Err(fail("guard critic reuses another unit\'s call identity"));','if !calls.insert(call) && call.is_empty() {\n                    return Err(fail("guard critic reuses another unit\'s call identity"));',reader),
 ('legacy-meaning-protocol',meaning,'        let value = self.response()?;\n        if &Self::capture(field, &self.call_id, &value, artifact, inputs, config)? != self','        if self.rule == "applicability-meaning-v1" { return Ok(()); }\n        let value = self.response()?;\n        if &Self::capture(field, &self.call_id, &value, artifact, inputs, config)? != self',reader),
]
reports=[]
for name,file,old,new,test in trials:
 path=root/file;original=path.read_bytes();text=original.decode();assert text.count(old)==1,(name,text.count(old))
 (out/(name+'-original.rs')).write_bytes(original)
 started=time.monotonic()
 try:
  changed=text.replace(old,new).encode();path.write_bytes(changed)
  with (out/(name+'.log')).open('xb') as log:
   done=subprocess.run(['cargo','test','-p','qboot-core','--test','feature_assurance_classifications',test,'--','--exact'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,timeout=900)
  result=(out/(name+'.log')).read_text()
  killed=done.returncode==101 and 'test result: FAILED' in result and ('test '+test+' ... FAILED') in result and 'could not compile' not in result
 finally:
  path.write_bytes(original)
  assert path.read_bytes()==original
 report={'name':name,'file':file,'test':test,'exit':done.returncode,'runtime_kill':killed,'original_sha256':hashlib.sha256(original).hexdigest(),'mutant_sha256':hashlib.sha256(changed).hexdigest(),'exact_bytes_restored':True,'elapsed_s':time.monotonic()-started}
 reports.append(report);(out/'progress.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True)
 assert killed,report
with (out/'restored-controls.log').open('xb') as log:
 done=subprocess.run(['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','guard_producer::'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,timeout=1200)
assert done.returncode==0,'Restored guards must pass'
print('All three runtime faults killed; exact source restored; seven restored controls pass.',flush=True)
