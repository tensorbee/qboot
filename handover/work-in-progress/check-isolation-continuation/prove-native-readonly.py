"""Mutate actual enforcement, require independent failures, restore exact bytes.
All tests access only owned sentinels, sockets and synthetic projects.
"""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
proofs=[]
cases=[
 ('descriptor-closure','crates/qboot-check-launcher/src/main.rs',b'    close_inherited()?;',b'    // mutation: omit inherited-capability closure',
  'inherited_non_cloexec_file_and_socket_do_not_reach_the_command','bootstrap',"test inherited_non_cloexec_file_and_socket_do_not_reach_the_command ... FAILED"),
 ('canary-outside-read','crates/qboot-core/src/runner/isolation/macos.rs',b'(deny default)\n',b'(deny default)\n(allow file-read-data (subpath "/"))\n',
  'actual_check_writes_only_its_copy_and_cannot_read_or_modify_outside','isolation','isolation canary detected an ineffective boundary'),
]
for label,rel,needle,replacement,oracle,test_bin,marker in cases:
 source=root/rel;original=source.read_bytes();assert original.count(needle)==1
 backup=out/(label+'-readonly-original.rs');assert not backup.exists();backup.write_bytes(original)
 try:
  source.write_bytes(original.replace(needle,replacement))
  with (out/(label+'-readonly-mutant-red.log')).open('wb') as log:
   r=subprocess.run(['cargo','test','-p','qboot-check-launcher','--test',test_bin,oracle,'--','--exact','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
  evidence=(out/(label+'-readonly-mutant-red.log')).read_text()
  assert r.returncode==101 and marker in evidence,evidence[-3000:]
 finally:source.write_bytes(original)
 assert source.read_bytes()==backup.read_bytes()
 proofs.append(dict(label=label,source=rel,source_sha256=hashlib.sha256(original).hexdigest(),oracle=oracle,mutant_exit=r.returncode,source_restored_exactly=True))
(out/'native-guard-readonly-proofs.json').write_text(json.dumps(proofs,indent=2)+'\n');print(json.dumps(proofs))
