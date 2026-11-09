"""Serial current-source mutations; require runtime oracle failures and exact restore."""
from pathlib import Path
import hashlib,json,os,signal,subprocess
out=Path(__file__).resolve().parent;root=out.parents[3]
def stop(signum,frame):raise KeyboardInterrupt('guard proof interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
base='crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification'
review='crates/qboot-core/src/review.rs';split='crates/qboot-core/src/review/question_assessment/split.rs'
test='feature_assurance_classifications'
cases=[
 ('live-cycle',review,b'if spec.kind == "feature_assurance_classification"\n                    && ledger',b'if spec.kind == "removed_classification_guard"\n                    && ledger',test,'an_honest_uncertain_projection_is_not_retried_into_a_pass'),
 ('retained-repeat',base+'/records.rs',b'.any(|attempt| !candidates.insert(&attempt.artifact_hash))\n        {',b'.any(|attempt| !candidates.insert(&attempt.artifact_hash)) && false\n        {',test,'a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface'),
 ('question-pointer',split,b'original question {path}; parent candidate SHA256',b'original question omitted; parent candidate SHA256','lib','review::question_assessment::split::tests::identical_question_text_cannot_substitute_a_different_pointers_prose_call'),
 ('unseen-projection',split,b'literal_artifact: Some(question),',b'literal_artifact: None,',test,'unseen_candidate_content_is_not_question_prose_evidence'),
 ('unseen-sibling',split,b'literal_artifact: Some(question),',b'literal_artifact: Some(artifact.clone()),',test,'unseen_candidate_content_is_not_question_prose_evidence'),
 ('projection-admission',split,b'author_admission: Some(Box::new(ProjectionCheck(artifact, path))),',b'author_admission: None,',test,'invalid_question_components_retry_within_limits_and_never_repair_the_author'),
 ('complete-cap',base+'/stage.rs',b'input_limit: Some(6000),',b'input_limit: None,',test,'oversized_complete_classification_requests_stop_before_http'),
 ('private-mode',base+'/records.rs',b'if file.mode & 0o177 != 0',b'if false',test,'a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface'),
 ('producer-call',base+'/records.rs',b'|| a.call_id.is_empty()',b'|| false',test,'a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface'),
 ('whole-population',base+'/checks.rs',b'if seen != expected {',b'if false {',test,'a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface'),
 ('citation-routing',base+'/checks.rs',b'''            self.citations(
                array(row, "citations"),
                &format!("{at}/citations"),
                &mut issues,
            );''',b'            // Mutant omits citation provenance admission.',test,'a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface'),
 ('mandatory-question-lens',base+'.rs',b'Review lens: prose. Review only this original question',b'Review only this original question',test,'custom_question_prompts_keep_complete_scope_sources_and_review_instructions'),
 ('schema-constraints','assets/schemas/feature_assurance_findings.schema.json',b'"maxItems": 20',b'"maxItems": 21','model-schemas','compact_assurance_annotations_preserve_documentary_review_constraints'),
 ('dispatch-inline','crates/qboot-core/src/engine.rs',b'Box::pin(self.run_command(cmd)).await',b'self.run_command(cmd).await','engine_dispatch','engine_dispatch_keeps_command_futures_within_the_stack_budget'),
]
for label,path,old,new,suite,oracle in cases:assert (root/path).read_bytes().count(old)==1,(label,path)
reports=[]
for label,path,old,new,suite,oracle in cases:
 source=root/path;original=source.read_bytes();mutant=original.replace(old,new)
 backup=out/(label+'-original'+source.suffix);assert not backup.exists();backup.write_bytes(original)
 logpath=out/(label+'-mutant.log');assert not logpath.exists()
 argv=(['cargo','test','-p','qboot-model','--test','schemas'] if suite=='model-schemas' else ['cargo','test','-p','qboot-core']+(['--lib'] if suite=='lib' else ['--test',suite]))+[oracle,'--','--exact']
 active=None;code=None
 try:
  source.write_bytes(mutant)
  with logpath.open('xb') as log:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   try:code=active.wait(timeout=300)
   except BaseException:os.killpg(active.pid,signal.SIGKILL);active.wait();raise
 finally:
  if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
  source.write_bytes(original)
 assert source.read_bytes()==backup.read_bytes()
 item={'label':label,'source':path,'source_sha256':hashlib.sha256(original).hexdigest(),'mutant_sha256':hashlib.sha256(mutant).hexdigest(),'oracle':oracle,'mutant_exit':code,'source_restored_exactly':True,'log':logpath.name}
 reports.append(item);(out/'guard-exits.json').write_text(json.dumps(reports,indent=2)+'\n')
 raw=logpath.read_text();assert code==101 and 'test result: FAILED. 0 passed; 1 failed;' in raw and 'could not compile' not in raw,raw[-5000:]
 print(json.dumps(item),flush=True)
(out/'guard-proofs.json').write_text(json.dumps(reports,indent=2)+'\n')
