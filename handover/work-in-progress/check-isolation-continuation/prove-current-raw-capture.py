"""Select the wrong real capture mode, require the exact-byte oracle to fail, restore source."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
source=root/'crates/qboot-core/src/runner/process.rs';original=source.read_bytes()
needle=b'        CaptureSettings {\n            mode: CaptureMode::Raw,\n            environment: None,\n        },\n';assert original.count(needle)==1
backup=out/'raw-current-original.rs';assert not backup.exists();backup.write_bytes(original)
oracle='runner::process::tests::raw_argv_keeps_shell_text_literal_and_preserves_all_output_bytes'
try:
 source.write_bytes(original.replace(needle,needle.replace(b'CaptureMode::Raw',b'CaptureMode::Display')))
 with (out/'raw-current-mutant-red.log').open('wb') as log:
  result=subprocess.run(['cargo','test','-p','qboot-core','--lib',oracle,'--','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
 evidence=(out/'raw-current-mutant-red.log').read_text();assert result.returncode==101 and 'test '+oracle+' ... FAILED' in evidence and 'assertion `left == right` failed' in evidence,evidence[-2500:]
finally:source.write_bytes(original)
assert source.read_bytes()==backup.read_bytes()
summary=dict(mutation='Route literal argv through display capture rather than exact raw bytes',oracle=oracle,mutantExit=result.returncode,sourceRestoredExactly=True,sourceSha256=hashlib.sha256(original).hexdigest())
(out/'raw-current-proof.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary))
