"""Remove the actual zero-check refusal and require the independent protocol oracle to fail."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
source=root/'crates/qboot-core/src/assurance/protocol.rs';original=source.read_bytes()
needle=b'|| row.checks == 0';assert original.count(needle)==1
backup=out/'protocol-check-count-original.rs';assert not backup.exists();backup.write_bytes(original)
oracle='a_response_is_bound_to_the_original_nonempty_manifest_and_derived_verdict'
try:
 source.write_bytes(original.replace(needle,b'|| false'))
 with (out/'protocol-check-count-mutant-red.log').open('wb') as log:
  result=subprocess.run(['cargo','test','-p','qboot-core','--test','guard_protocol',oracle,'--','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
 evidence=(out/'protocol-check-count-mutant-red.log').read_text();assert result.returncode==101 and 'test '+oracle+' ... FAILED' in evidence and '\nzero\n' in evidence,evidence[-2500:]
finally:source.write_bytes(original)
assert source.read_bytes()==backup.read_bytes()
summary=dict(mutation='Disable only the actual per-subject zero-check refusal',oracle=oracle,mutantExit=result.returncode,sourceRestoredExactly=True,sourceSha256=hashlib.sha256(original).hexdigest())
(out/'protocol-check-count-proof.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary))
