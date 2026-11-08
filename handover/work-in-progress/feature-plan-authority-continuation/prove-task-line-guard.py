"""Mutate only the actual task-size guard and require the boundary oracle to fail."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent
root=out.parents[2]
source=root/'crates/qboot-core/src/feature_design/proposal/tasks.rs'
original=source.read_bytes()
needle=b'task.est_lines > self.line_limit()'
assert original.count(needle)==1
backup=out/'task-line-guard-original.rs'
assert not backup.exists()
backup.write_bytes(original)
oracle='task_boundaries_refuse_limits_invalid_traces_graphs_and_invented_context'
try:
    source.write_bytes(original.replace(needle,b'task.est_lines > u32::MAX'))
    with (out/'task-line-mutant-red.log').open('wb') as log:
        result=subprocess.run(['cargo','test','-p','qboot-core','--test','feature_task_proposals',oracle,'--','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
    evidence=(out/'task-line-mutant-red.log').read_text()
    assert result.returncode!=0 and 'test '+oracle+' ... FAILED' in evidence
    assert 'panicked at' in evidence and '\nlines\n' in evidence,evidence[-2500:]
finally:
    source.write_bytes(original)
assert source.read_bytes()==backup.read_bytes()
summary=dict(mutation='Disable only the actual feature-task estimated-line guard',oracle=oracle,mutantExit=result.returncode,sourceRestoredExactly=True,sourceSha256=hashlib.sha256(original).hexdigest())
(out/'task-line-proof.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps(summary))
