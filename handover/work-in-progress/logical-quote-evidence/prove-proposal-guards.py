"""Mutate actual assurance guards one at a time; preserve every raw result."""
from pathlib import Path
import hashlib,json,os,signal,subprocess
out=Path(__file__).resolve().parent
root=out.parents[2]
source=root/'crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal.rs'
def stop(signum,frame):
 raise KeyboardInterrupt('guard proof interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
original=source.read_bytes()
backup=out/'proposal-original.rs'
assert not backup.exists()
backup.write_bytes(original)
precheck='incomplete_unknown_unbound_and_uncovered_assurance_cannot_pass_precheck'
retention='assurance_is_a_reviewed_private_proposal_bound_to_the_exact_retained_tasks'
cases=[
 ('surface-population', b'if seen != expected {', b'if false {',precheck),
 ('citation-hash', b'&& text(row, "sha256") == crate::hash::sha256_hex(source.as_bytes())', b'&& true',precheck),
 ('skill-clause', b'&& s.text.contains(text(selection, "clause"))', b'&& true','observed_skill_and_guard_selection_bind_clauses_domains_and_requirement_traces'),
 ('critic-population', b'|| last.feature_critics.len() != LENSES.len()', b'|| false',retention),
 ('question-population', b'if expected != actual || last.question_assessments.len() != expected.len() {', b'if false {','a_proposed_assurance_question_needs_its_own_assessment_and_remains_unanswered'),
 ('normative-source-preservation', b'        let story_path = planning::story_path', b'        sources.remove("approved_documents");\n        let story_path = planning::story_path',retention),
 ('complete-request-cap', b'input_limit: Some(6000),', b'input_limit: None,','complete_request_budget_includes_custom_author_instructions_before_sending'),
]
reports=[]
for label,needle,replacement,oracle in cases:
 assert original.count(needle)==1,(label,needle)
 assert source.read_bytes()==original
 path=out/(label+'-mutant.log')
 assert not path.exists()
 process=None
 try:
  source.write_bytes(original.replace(needle,replacement))
  with path.open('wb') as log:
   process=subprocess.Popen(['cargo','test','-p','qboot-core','--test','feature_assurance_proposals',oracle,'--','--exact'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   try: code=process.wait(timeout=300)
   except BaseException:
    os.killpg(process.pid,signal.SIGKILL);process.wait();raise
 finally:
  if process is not None and process.poll() is None:
   os.killpg(process.pid,signal.SIGKILL);process.wait()
  source.write_bytes(original)
 assert source.read_bytes()==backup.read_bytes()
 raw=path.read_text()
 assert code==101 and 'test '+oracle+' ... FAILED' in raw and 'could not compile' not in raw,raw[-4000:]
 item=dict(label=label,source=str(source.relative_to(root)),source_sha256=hashlib.sha256(original).hexdigest(),oracle=oracle,mutant_exit=code,source_restored_exactly=True)
 reports.append(item)
 (out/'proposal-guard-proofs.json').write_text(json.dumps(reports,indent=2)+'\n')
 print(json.dumps(item),flush=True)
