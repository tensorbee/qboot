"""Current-source negative controls; serial processes, immutable logs, exact restore."""
from pathlib import Path
import hashlib,json,os,signal,subprocess
out=Path(__file__).resolve().parent;root=out.parents[3]
def stop(signum,frame):raise KeyboardInterrupt('guard proof interrupted')
for sig in (signal.SIGINT,signal.SIGTERM):signal.signal(sig,stop)
critic='crates/qboot-core/src/review/feature_critic.rs'
review='crates/qboot-core/src/review.rs'
base='crates/qboot-core/src/feature_design/proposal/tasks'
cases=[
 ('schema-binding',critic,b'        if &Self::capture_for(kind, lens, &self.call_id, &response, artifact, context)? != self {',b'        let mut expected = Self::capture_for(kind, lens, &self.call_id, &response, artifact, context)?;\n        expected.schema_hash = self.schema_hash.clone();\n        if &expected != self {','lib','review::feature_critic::tests::task_replay_uses_the_engine_stage_schema_not_the_recorded_schema_hash',1),
 ('task-complete-cap',base+'.rs',b'input_limit: Some(6000),',b'input_limit: None,','task','complete_task_call_limits',3),
 ('normative-model-inputs',base+'/model_inputs.rs',b'    Ok(projected)',b'    projected["design"]["summary"] = "An unapproved rewritten design.".into();\n    Ok(projected)','task','feature_task_reviews_use_their_own_role_and_keep_the_complete_inputs',1),
 ('logical-source-lookup','crates/qboot-core/src/evidence.rs',b'    texts.extend(ctx.source_literals.iter().map(String::as_str));',b'    // mutant: omit the known logical source values','feature','logical_source_quotes_support_contradictions_and_retained_replay',1),
 ('logical-source-binding',critic,b'serde_json::to_vec(&(&context.inputs, &context.source_literals))',b'serde_json::to_vec(&context.inputs)','lib','review::feature_critic::tests::retained_inputs_bind_exact_logical_source_values_without_changing_rendered_text',1),
 ('question-pointer-scope',review,b'            Some(path) => artifact.pointer(path),',b'            Some(_) => Some(artifact),','lib','review::logical_quote_tests::a_named_question_never_inherits_other_candidate_literal_fields',1),
 ('field-separation',review,b'''                context.docs.extend(
                    strings(selected)
                        .into_iter()
                        .map(|text| (name.clone(), text)),
                );''',b'''                context.docs.push((name.clone(), strings(selected).join(" ")));''','lib','review::logical_quote_tests::separate_candidate_and_source_fields_cannot_be_joined_into_a_quote',1),
]
# Validate every mutation against the restored population before starting any process.
for name,path,old,new,kind,test,count in cases:assert (root/path).read_bytes().count(old)==1,(name,path)
reports=[]
for name,relative,old,new,kind,test,count in cases:
 source=root/relative;original=source.read_bytes();assert original.count(old)==1
 backup=out/(name+'-original.rs');assert not backup.exists();backup.write_bytes(original)
 mutant=original.replace(old,new);logpath=out/(name+'-mutant.log');assert not logpath.exists()
 argv=['cargo','test','-p','qboot-core']
 argv+=['--lib'] if kind=='lib' else ['--test','feature_task_proposals' if kind=='task' else 'feature_proposals']
 argv+=[test]
 process=None;code=None
 try:
  source.write_bytes(mutant)
  with logpath.open('xb') as log:
   process=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
   try:code=process.wait(timeout=300)
   except BaseException:
    os.killpg(process.pid,signal.SIGKILL);process.wait();raise
 finally:
  if process is not None and process.poll() is None:os.killpg(process.pid,signal.SIGKILL);process.wait()
  source.write_bytes(original)
 restored=source.read_bytes()==backup.read_bytes();assert restored
 item={'label':name,'source':relative,'source_sha256':hashlib.sha256(original).hexdigest(),'mutant_sha256':hashlib.sha256(mutant).hexdigest(),'oracle':test,'mutant_exit':code,'source_restored_exactly':restored,'log':logpath.name}
 reports.append(item);(out/'current-guard-exits.json').write_text(json.dumps(reports,indent=2)+'\n')
 raw=logpath.read_text();assert code==101 and f'test result: FAILED. 0 passed; {count} failed;' in raw and 'could not compile' not in raw,raw[-4000:]
 print(json.dumps(item),flush=True)
(out/'current-guard-proofs.json').write_text(json.dumps(reports,indent=2)+'\n')
