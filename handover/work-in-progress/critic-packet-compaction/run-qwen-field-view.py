"""One bounded developer coding probe. No qboot plan or target-code authority."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tarfile,time,urllib.request
root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-critic-field-view-compaction-20261109'
out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def save(name,data):
    with (out/name).open('x') as f:json.dump(data,f,indent=2);f.write('\n')
def local(path,data=None):
    r=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(r,timeout=30) as response:return json.load(response)
name='crates/qboot-core/src/review/critic_refinement/edits.rs';data=(root/name).read_bytes();text=data.decode()
start=text.index('    pub(super) fn field_view(')
end=text.index('\n    /// The wire reply',start)
old=text[start:end]
assert text.count(old)==1
prompt_path='assets/prompts/implementer.md';prompt=(root/prompt_path).read_text()
system=prompt.split('+++',2)[2].split('=== TASK ===')[0].strip()
code=(root/'crates/qboot-core/src/conduct/code.rs').read_text()
marker='author.system.push_str("\\nThe engine selected the approved exact-edit protocol'
line=next(line.strip() for line in code.splitlines() if marker in line)
protocol=json.loads(line.removeprefix('author.system.push_str(').removesuffix(');'))
system+='\nDeveloper-scoped control: use the production exact-edit protocol below, without qboot plan or execution authority.\n'+protocol
scope={'path':name,'source_sha256':sha(data),'old':old,'utf8_byte_offset':len(text[:start].encode())}
test_path='crates/qboot-core/src/review/critic_refinement/packet_budget.rs';tests=(root/test_path).read_bytes()
save('input.json',{'scope_id':'developer-critic-model-field-view-only','system':system,'scope':scope,'task':{
 'id':'developer-critic-model-field-view-only','goal':'Append one private model_field_view method beside field_view, compacting only repeated engine metadata while preserving the complete finding and error facts.',
 'requirements':[
 'Return one edits entry with replacements:[{old,new}], the exact scoped path/hash/old string, no files or dispute. New must start with the supplied old bytes unchanged, then append only pub(super) fn model_field_view(&self, response: &Value) -> Result<Value, CoreError>. Do not change field_view or other code. A caller will use the new method after independent review.',
 'Reject response when crate::review::artifact_hash(response) differs from self.response_hash. Obtain the original full field_view; do not mutate response, Plan, candidate or sources.',
 'Require exactly the six own field-view keys: view,finding,path,current_value,errors,allowed_action. Reject any different shape or view caption. Caption is exactly: one current finding, not a complete actual response.',
 'Use self.path() and its canonical /findings/N prefix to derive the relative JSON pointer inside finding. Refuse missing/wrong pointers or if current_value differs from the selected complete value. Then omit only duplicate current_value and the exact own view caption. Keep whole finding, path, errors and allowed_action.',
 'For each error string ONLY when it starts with Evidence does not verify: and ends with the exact suffix below, remove that suffix; preserve the error fact prefix byte-for-byte. Keep all unknown errors intact, even if they merely share the suffix. Refuse non-string errors. Do not trim/truncate anything or change a claim, severity, evidence kind, option or action.',
 'Use safe Rust Result propagation, no unwrap/expect, dependencies, caps, tests or public API changes. Existing imports include serde_json::Value, BTreeMap, BTreeSet, CoreError; refused(&str) returns CoreError. Plan has private response_hash:String and targets; field_view and path already exist.',
 ],
 'exact_repeat_suffix':' Use exact text from this unit or a permitted active ID/current check. Preserve valid findings and their severity; this retry requests admissible evidence, not a passing verdict.',
 'instruction_preservation':'Mandatory corrector system guidance already requires exact candidate/source quotes or permitted IDs, retained claims/severity/evidence kind/other fields, and no passing-verdict goal. Full private field view and original plan/response remain retained; this is only a model projection.',
 'source_scope':scope,'frozen_tests':{'path':test_path,'sha256':sha(tests),'complete_test_source':tests.decode()},
 'red_evidence':'runtime-red.log: existing packet builder produces the exact original refused complete request at 6070, above unchanged 6000. New method is not wired yet. Frozen test also reconstructs the whole original finding/error/action view. Unknown/protection controls follow before acceptance.',
 'qualification':'Developer-scoped qboot client/schema helper only. No generated feature task, accepted helper, actual plan execution or whole-feature success. Independent review and frozen tests remain required.'}})
save('source-inputs.json',{'path':name,'sha256':sha(data),'bytes':len(data),'frozen_test_path':test_path,'frozen_test_sha256':sha(tests),'prompt_path':prompt_path,'prompt_sha256':sha((root/prompt_path).read_bytes()),'protocol_source':'crates/qboot-core/src/conduct/code.rs','protocol_source_sha256':sha(code.encode()),'supervisor_sha256':sha(Path(__file__).read_bytes())})
with (out/'original-source.rs').open('xb') as f:f.write(data)
paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'files':files,'scope':'Developer-scoped lossless correction model-field-view helper through qboot client/exact-edit schema; no Engine plan/execution or whole-feature qualification.'})
changed=set(subprocess.check_output(['git','diff','--name-only','HEAD','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
changed.update(subprocess.check_output(['git','ls-files','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
with tarfile.open(out/'source-overrides.tar.gz','x:gz') as archive:
    for p in sorted(changed):archive.add(root/p,arcname=p,recursive=False)
save('runtime-before.json',local('api/ps'));assert not local('api/ps')['models']
save('model.json',{'version':local('api/version'),'tags':local('api/tags'),'show':local('api/show',{'model':'qwen3.8:27b'})})
active=None;started=time.monotonic()
def stop(signum,frame):raise KeyboardInterrupt('developer coding trial interrupted')
for sig in (signal.SIGTERM,signal.SIGINT):signal.signal(sig,stop)
try:
    with (out/'run.log').open('xb') as f:
        active=subprocess.Popen(['cargo','run','-p','qboot-core','--example','schema_guard_trial','--',str(out)],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
        code=active.wait(timeout=900)
    assert code==0,code
finally:
    if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
    actual=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(paths)]
    population=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
    unchanged=actual==files and sorted(population)==sorted(paths)
    save('source-verification.json',{'inputs':len(files),'allMatch':unchanged,'elapsed_s':time.monotonic()-started,'target_unchanged':sha((root/name).read_bytes())==sha(data),'frozen_tests_unchanged':sha((root/test_path).read_bytes())==sha(tests)})
    after=local('api/ps');save('runtime-after-run.json',after)
    if len(after['models'])==1 and after['models'][0]['name']=='qwen3.8:27b':save('owned-runtime-unload.json',local('api/generate',{'model':'qwen3.8:27b','keep_alive':0,'stream':False}))
    save('runtime-after.json',local('api/ps'));assert unchanged
print(str(out),flush=True)
