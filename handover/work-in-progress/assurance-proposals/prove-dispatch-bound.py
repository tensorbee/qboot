"""The public async composition boundary must keep workflow state off stack."""
from pathlib import Path
import hashlib,json,os,signal,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
source=root/'crates/qboot-core/src/engine.rs';original=source.read_bytes()
assert original==(out/'engine-stack-after.rs').read_bytes()
needle=b'Box::pin(self.run_command(cmd)).await';assert original.count(needle)==1
process=None;path=out/'dispatch-bound-mutant.log';assert not path.exists()
try:
 source.write_bytes(original.replace(needle,b'self.run_command(cmd).await'))
 with path.open('xb') as log:
  process=subprocess.Popen(['cargo','test','-p','qboot-core','--test','engine_dispatch'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
  try:code=process.wait(timeout=180)
  except BaseException:
   os.killpg(process.pid,signal.SIGKILL);process.wait();raise
finally:
 if process is not None and process.poll() is None:os.killpg(process.pid,signal.SIGKILL);process.wait()
 source.write_bytes(original)
assert source.read_bytes()==original
raw=path.read_text();assert code==101 and 'test engine_dispatch_keeps_command_futures_within_the_stack_budget ... FAILED' in raw and 'Engine command future occupies' in raw
result={'label':'dispatch-inline-state','source':str(source.relative_to(root)),'source_sha256':hashlib.sha256(original).hexdigest(),'mutant_exit':code,'source_restored_exactly':True,'oracle':'engine_dispatch_keeps_command_futures_within_the_stack_budget','bound_bytes':8192,'original_unmodified_core_regression':'core-stack-reproduction.log aborts before correction; core-stack-restored.log passes after, with identical test and stack configuration'}
(out/'dispatch-bound-proof.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
