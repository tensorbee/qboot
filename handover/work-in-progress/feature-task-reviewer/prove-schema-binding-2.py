"""Actual-source negative control; restore bytes even if the test cannot run."""
from pathlib import Path
import hashlib,json,os,subprocess,time
out=Path(__file__).resolve().parent
root=out.parents[2]
source=root/'crates/qboot-core/src/review/feature_critic.rs'
original=source.read_bytes()
(out/'feature-critic-before-mutation-2.rs').write_bytes(original)
old=b'        if &Self::capture_for(kind, lens, &self.call_id, &response, artifact, context)? != self {'
new=b'''        let mut expected = Self::capture_for(kind, lens, &self.call_id, &response, artifact, context)?;
        expected.schema_hash = self.schema_hash.clone();
        if &expected != self {'''
assert original.count(old)==1
mutated=original.replace(old,new)
log=out/'schema-binding-mutant-2.log'
assert not log.exists()
try:
 source.write_bytes(mutated)
 with log.open('xb') as stream:
  result=subprocess.run(['cargo','test','-p','qboot-core','--lib','review::feature_critic::tests::task_replay_uses_the_engine_stage_schema_not_the_recorded_schema_hash','--','--exact'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=stream,stderr=subprocess.STDOUT,timeout=300)
finally:
 source.write_bytes(original)
assert source.read_bytes()==original
(out/'schema-binding-mutant-exit-2.json').write_text(json.dumps({'exit':result.returncode,'source_restored_exactly':source.read_bytes()==original},indent=2)+'\n')
text=log.read_text()
assert result.returncode==101 and 'test result: FAILED. 0 passed; 1 failed;' in text and 'tasks.require_passing' in text and 'assertion failed' in text,text[-3000:]
proof={'source':str(source.relative_to(root)),'source_sha256':hashlib.sha256(original).hexdigest(),'mutant_sha256':hashlib.sha256(mutated).hexdigest(),'mutation':'Ignore the recorded schema-hash mismatch while retaining all other response/candidate/input checks.','oracle':'A task-schema pass cannot replay as a generic-schema pass; task-schema positive control runs first.','test':'review::feature_critic::tests::task_replay_uses_the_engine_stage_schema_not_the_recorded_schema_hash','mutant_exit':result.returncode,'source_restored_exactly':True,'log':log.name}
(out/'schema-binding-proof.json').write_text(json.dumps(proof,indent=2)+'\n')
print(json.dumps(proof))
