"""Mutate two actual guards serially, retain process exits and restore exact bytes."""
from pathlib import Path
import hashlib,json,os,subprocess
out=Path(__file__).resolve().parent;root=out.parents[2]
cases=[
 ('complete-call-cap','crates/qboot-core/src/feature_design/proposal/tasks.rs',b'input_limit: Some(6000),',b'input_limit: None,','complete_task_call_limits','3','oversized'),
 ('normative-model-inputs','crates/qboot-core/src/feature_design/proposal/tasks/model_inputs.rs',b'    Ok(projected)',b'    projected["design"]["summary"] = "An unapproved rewritten design.".into();\n    Ok(projected)','feature_task_reviews_use_their_own_role_and_keep_the_complete_inputs','1','every remaining normative field'),
]
results=[]
for name,relative,old,new,test,count,oracle in cases:
 source=root/relative;original=source.read_bytes();assert original.count(old)==1
 backup=out/(name+'-original.rs');assert not backup.exists();backup.write_bytes(original)
 mutant=original.replace(old,new);path=out/(name+'-mutant.log');assert not path.exists()
 try:
  source.write_bytes(mutant)
  with path.open('xb') as stream:
   r=subprocess.run(['cargo','test','-p','qboot-core','--test','feature_task_proposals',test],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',RUST_TEST_THREADS='4'),stdout=stream,stderr=subprocess.STDOUT,timeout=300)
 finally:source.write_bytes(original)
 restored=source.read_bytes()==original;assert restored
 item={'name':name,'source':relative,'source_sha256':hashlib.sha256(original).hexdigest(),'mutant_sha256':hashlib.sha256(mutant).hexdigest(),'mutant_exit':r.returncode,'source_restored_exactly':restored,'test_filter':test,'log':path.name}
 results.append(item);(out/'task-mutation-exits.json').write_text(json.dumps(results,indent=2)+'\n')
 text=path.read_text()
 assert r.returncode==101 and f'test result: FAILED. 0 passed; {count} failed;' in text and oracle in text,text[-3500:]
 print(json.dumps(item),flush=True)
(out/'task-source-guard-proofs.json').write_text(json.dumps(results,indent=2)+'\n')
