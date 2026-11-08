"""Weaken the actual private archive reader, require its I/O oracle to fail, restore."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2];source=root/'crates/qboot-core/src/assurance/audit.rs';original=source.read_bytes()
needle=b'file.mode & 0o177 != 0';assert original.count(needle)==1
backup=out/'audit-private-mode-original.rs';assert not backup.exists();backup.write_bytes(original)
oracle='changed_archive_bytes_permissions_identities_and_rehashed_flags_are_refused'
try:
 source.write_bytes(original.replace(needle,b'false'))
 with (out/'audit-private-mode-mutant-red.log').open('wb') as log:
  r=subprocess.run(['cargo','test','-p','qboot-check-launcher','--test','guard_proofs',oracle,'--','--exact','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
 evidence=(out/'audit-private-mode-mutant-red.log').read_text();assert r.returncode==101 and 'test '+oracle+' ... FAILED' in evidence and 'assertion failed: read_guard_audit' in evidence,evidence[-3000:]
finally:source.write_bytes(original)
assert source.read_bytes()==backup.read_bytes()
proof=dict(source=str(source.relative_to(root)),source_sha256=hashlib.sha256(original).hexdigest(),oracle=oracle,mutant_exit=r.returncode,source_restored_exactly=True)
(out/'audit-private-mode-proof.json').write_text(json.dumps(proof,indent=2)+'\n');print(json.dumps(proof))
