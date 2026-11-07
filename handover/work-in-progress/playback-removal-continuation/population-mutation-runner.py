from pathlib import Path
import os,subprocess,hashlib,json
iso=Path('/private/tmp/qboot-playback-producer-20261107');path=iso/'crates/qboot-core/src/execution/publication/round.rs';out=Path('/Users/atulsharma/Documents/projects/tensorbee/qboot/handover/work-in-progress/playback-removal-continuation')
original=path.read_bytes();text=original.decode()
a='''                    || crate::context::observation::population(
                        population.as_deref().unwrap_or_default(),
                        pattern,
                    ) != *expected'''
b='''                    || (crate::context::observation::population(
                        population.as_deref().unwrap_or_default(),
                        pattern,
                    ) != *expected && self.removals.is_empty())'''
assert text.count(a)==1
assert not (out/'population-mutation-red.log').exists()
env=os.environ.copy();env['CARGO_TARGET_DIR']='/private/tmp/qboot-playback-producer-target-20261107';env['RUSTUP_TOOLCHAIN']='stable'
try:
 path.write_text(text.replace(a,b,1))
 with (out/'population-mutation-red.log').open('wb') as log:
  result=subprocess.run(['cargo','test','--offline','-p','qboot-core','--lib','a_foreign_glob_member_blocks_recovery_after_a_diagram_removal','--','--nocapture'],cwd=iso,env=env,stdout=log,stderr=subprocess.STDOUT)
finally:
 path.write_bytes(original)
assert path.read_bytes()==original
log=(out/'population-mutation-red.log').read_text()
r={'mutation':'Skip current source-population guard only for batches containing removals','test_exit_code':result.returncode,'source_restored_byte_for_byte':True,'source_sha256':hashlib.sha256(original).hexdigest(),'intended_counterexample':result.returncode!=0 and 'a file never in the reviewed source set must block every remaining write' in log and 'could not compile' not in log,'not_integrated':True}
(out/'population-mutation-audit.json').write_text(json.dumps(r,indent=2)+'\n');print(json.dumps(r));assert r['intended_counterexample']
