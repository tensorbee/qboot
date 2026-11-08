"""Disable only empty-selector refusal, require the independent oracle to fail, restore exact bytes."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
source=root/'crates/qboot-core/src/assurance.rs';original=source.read_bytes()
needle=b'if matched.is_empty() {';assert original.count(needle)==1
backup=out/'assurance-empty-population-current.rs';assert not backup.exists();backup.write_bytes(original)
oracle='incomplete_or_unbound_guard_declarations_cannot_be_observed_as_complete'
try:
 source.write_bytes(original.replace(needle,b'if false {'))
 with (out/'empty-subject-mutant-current-red.log').open('wb') as log:
  result=subprocess.run(['cargo','test','-p','qboot-core','--test','assurance_registries',oracle,'--','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
 evidence=(out/'empty-subject-mutant-current-red.log').read_text();assert result.returncode==101 and 'test '+oracle+' ... FAILED' in evidence and '\nmissing_subjects\n' in evidence,evidence[-2500:]
finally:source.write_bytes(original)
assert source.read_bytes()==backup.read_bytes()
summary=dict(mutation='Disable only the actual empty-subject selector refusal',oracle=oracle,mutantExit=result.returncode,sourceRestoredExactly=True,sourceSha256=hashlib.sha256(original).hexdigest())
(out/'empty-subject-current-proof.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary))
