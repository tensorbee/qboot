"""Reproduce old auto-recovery at the new read-only route; restore exact source."""
from pathlib import Path
import hashlib, json, os, signal, subprocess

out=Path(__file__).resolve().parent
root=out.parents[2]
source=root/'crates/qboot-core/src/engine.rs'
original=source.read_bytes()
old=b'Command::Cancel | Command::PrepareFeatureAssuranceSurface { .. }'
assert original.count(old)==1
mutant=original.replace(old,b'Command::Cancel')
with (out/'pending-inspection-guard-original.rs').open('xb') as stream:stream.write(original)
active=None
def stop(signum,frame):raise KeyboardInterrupt('pending-save guard proof interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
with (out/'proof-process.json').open('x') as stream:json.dump({'pid':os.getpid(),'source':str(source),'scope':'Signal this runner so its finally block restores source and stops its child group.'},stream,indent=2)
try:
    source.write_bytes(mutant)
    with (out/'pending-inspection-red.log').open('xb') as log:
        active=subprocess.Popen(['cargo','test','-p','qboot-core','--lib','conduct::publication::tests::surface_inspection_in_a_writable_window_does_not_recover_a_pending_save','--','--exact'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        code=active.wait(timeout=900)
finally:
    if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
    source.write_bytes(original)
restored=source.read_bytes()==original
with (out/'pending-inspection-proof.json').open('x') as stream:json.dump({'source':'crates/qboot-core/src/engine.rs','source_sha256':hashlib.sha256(original).hexdigest(),'mutant_exit':code,'source_restored_exactly':restored,'oracle':'conduct::publication::tests::surface_inspection_in_a_writable_window_does_not_recover_a_pending_save'},stream,indent=2)
raw=(out/'pending-inspection-red.log').read_text()
assert restored and code==101 and 'test result: FAILED. 0 passed; 1 failed;' in raw and 'could not compile' not in raw,raw[-4000:]
print('Old auto-recovery fails the runtime oracle; exact guarded source restored.')
