"""Require independent behavioral failures when final admission guards are weakened."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2];proofs=[]
cases=[('positive-case-admission','crates/qboot-core/src/assurance/proof.rs',b'if case.expected == GuardVerdict::Pass {',b'if true {','a_positive_fixture_used_only_in_a_failing_case_is_not_positive_proof','a positive fixture must be exercised in a Pass-expected case'),('readonly-guard-invocation','crates/qboot-core/src/assurance/invocation.rs',b'ConfinedCheck::read_only_guard(&copy, runtime, launcher, local_services)',b'ConfinedCheck::with_application_grants(&copy, runtime, launcher, local_services)','a_checker_cannot_rewrite_its_subjects_and_claim_the_original_hashes','contains("PermissionError")')]
for label,rel,needle,replacement,oracle,marker in cases:
 source=root/rel;original=source.read_bytes();assert original.count(needle)==1
 backup=out/(label+'-original.rs');assert not backup.exists();backup.write_bytes(original)
 try:
  source.write_bytes(original.replace(needle,replacement))
  with (out/(label+'-mutant-red.log')).open('wb') as log:
   r=subprocess.run(['cargo','test','-p','qboot-check-launcher','--test','guard_proofs',oracle,'--','--exact','--nocapture'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT,check=False)
  evidence=(out/(label+'-mutant-red.log')).read_text();assert r.returncode==101 and marker in evidence,evidence[-3000:]
 finally:source.write_bytes(original)
 assert source.read_bytes()==backup.read_bytes();proofs.append(dict(label=label,source=rel,source_sha256=hashlib.sha256(original).hexdigest(),oracle=oracle,mutant_exit=r.returncode,source_restored_exactly=True))
(out/'admission-refinement-proofs.json').write_text(json.dumps(proofs,indent=2)+'\n');print(json.dumps(proofs))
