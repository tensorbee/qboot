from pathlib import Path
import hashlib,json,os,subprocess
root=Path.cwd()
out=root/'handover/work-in-progress/exact-edit-targets-continuation'
results=[]
for label,path,needle,replacement,args in [
 ('permission-inventory', 'crates/qboot-core/src/fsio/confined/inventory.rs', 'if token(&files(root)?)? != expected {', 'if false && token(&files(root)?)? != expected {', ['--test','replanning','a_code_permission_change_after_preview']),
 ('overlapping-match', 'crates/qboot-core/src/code_loop/exact/reconstruct.rs', 'if source[next..].contains(old) {', 'if false && source[next..].contains(old) {', ['--test','exact_reconstruction','ambiguous_matches_include_overlapping_occurrences']),
]:
 p=root/path; before=p.read_bytes(); text=before.decode(); assert text.count(needle)==1
 mutated=text.replace(needle,replacement).encode()
 (out/(label+'-mutation.patch')).write_text('old: '+needle+'\nnew: '+replacement+'\n')
 try:
  p.write_bytes(mutated)
  with (out/(label+'-mutation-red.log')).open('wb') as log:
   result=subprocess.run(['cargo','test','-p','qboot-core',*args,'--','--nocapture'],cwd=root,stdout=log,stderr=subprocess.STDOUT,env={**os.environ,'RUSTUP_TOOLCHAIN':'stable'},timeout=240)
  log=(out/(label+'-mutation-red.log')).read_text()
  assert result.returncode!=0 and 'test result: FAILED' in log and 'Finished `test`' in log,log[-3000:]
 finally:
  p.write_bytes(before)
 assert p.read_bytes()==before
 results.append({'name':label,'source':path,'originalSha256':hashlib.sha256(before).hexdigest(),'mutatedSha256':hashlib.sha256(mutated).hexdigest(),'sourceRestored':True,'actualFileMutation':True,'exitCode':result.returncode,'testArgs':args})
(out/'guard-mutations.json').write_text(json.dumps(results,indent=2)+'\n')
print(json.dumps(results))
