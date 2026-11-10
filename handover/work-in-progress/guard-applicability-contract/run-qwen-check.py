"""One bounded developer coding probe. No qboot plan or target-code authority."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tarfile,time,urllib.request
root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-guard-applicability-check-20261109'
out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def save(name,data):
    with (out/name).open('x') as f:json.dump(data,f,indent=2);f.write('\n')
def local(path,data=None):
    r=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(r,timeout=30) as response:return json.load(response)
name='crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/applicability.rs';data=(root/name).read_bytes();text=data.decode()
start=text.index('    pub fn check(');end=text.rindex('\n}');old=text[start:end];assert text.count(old)==1
prompt_path='assets/prompts/implementer.md';prompt=(root/prompt_path).read_text()
system=prompt.split('+++',2)[2].split('=== TASK ===')[0].strip()
code=(root/'crates/qboot-core/src/conduct/code.rs').read_text()
marker='author.system.push_str("\\nThe engine selected the approved exact-edit protocol'
line=next(line.strip() for line in code.splitlines() if marker in line)
protocol=json.loads(line.removeprefix('author.system.push_str(').removesuffix(');'))
system+='\nDeveloper-scoped control: use the production exact-edit protocol below, without qboot plan or execution authority.\n'+protocol
scope={'path':name,'source_sha256':sha(data),'old':old,'utf8_byte_offset':len(text[:start].encode())}
test_path='crates/qboot-core/tests/feature_assurance_classifications/guard_applicability_contract.rs';tests=(root/test_path).read_bytes()
def witness(path,start,end=None):
    original=(root/path).read_bytes();source=original.decode();at=source.index(start);stop=len(source) if end is None else source.index(end,at)
    return {'path':path,'source_sha256':sha(original),'start_line':source[:at].count('\n')+1,'complete_selected_source':source[at:stop]}
witnesses=[
 witness('crates/qboot-core/src/feature_design/proposal.rs','fn issue(', 'fn path('),
 witness('crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal.rs','    fn citations(', '    /// Mechanical completeness'),
 witness('crates/qboot-core/src/operator_question.rs','pub fn check_array('),
 witness('crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard.rs',"struct Focus<'a>", '#[derive(Serialize)]\nstruct Envelope'),
 witness('spec/16-sprint-execution.md','### Mechanical guard applicability proposal contract'),
]
schema_path='assets/schemas/feature_guard_applicability.schema.json'
save('input.json',{'scope_id':'developer-guard-applicability-check-only','system':system,'scope':scope,'task':{
 'id':'developer-guard-applicability-check-only','goal':'Implement only the captured-source mechanical guard relevance checker; never accept applicability or grant authority.',
 'requirements':[
 'Return one edits entry with replacements:[{old,new}], exact supplied path/hash/old, no files or dispute. Replace only this check method; retain its signature, schema-first validation and all other file bytes. Never edit tests or schemas.',
 'Return existing schema issues immediately. For a schema-valid value, bind guard_id to self.guard()["definition"]["id"] and definition_sha256 to the constructor-held self.body["guard_focus"]["definition_sha256"]. Checker/registry hashes are not substitutes. self.guard() is the exact original selected observed row; its definition.traces are declared requirement strings.',
 'Check candidate traces against BOTH self.assurance().active_requirements() and the selected guard definition.traces. Do not guess or change required populations. Existing schema rejects duplicate traces. Applicable requires nonempty traces and zero questions; not_applicable requires zero traces/questions; uncertain requires zero traces and exactly one question. Any other status is invalid.',
 'Reject a whitespace-only reason. Use the existing self.assurance().citations helper on /citations and extend issues with crate::operator_question::check_array(value,"questions"). This retains source hashes/bases/quotes and complete options/exact recommended option/reason without selecting an owner answer.',
 'All checks use captured values only: no filesystem/model calls, freshness rebasing, writes, mutation of self/value, dependencies, unwrap/expect, signature/import changes or invented proof/approval/execution. Accumulate clear SemanticIssue values using existing issue(path,message). Later actors must separately require_current before/after model calls and saving.',
 ],
 'source_scope':scope,'complete_target_file':text,
 'frozen_tests':{'path':test_path,'sha256':sha(tests),'complete_test_source':tests.decode()},
 'read_only_versioned_API_witnesses':witnesses,
 'complete_guard_schema':{'path':schema_path,'sha256':sha((root/schema_path).read_bytes()),'text':(root/schema_path).read_text()},
 'available_types':'super::* already supplies Value=serde_json::Value, SemanticIssue, planning, array, text and issue. GuardFocusInputs body:Value and guard_index:usize are private immutable captures; guard()->&Value and assurance()->&AssuranceInputs are shown in the complete target. Exact helper signatures/bodies are provided above; call them without recreating their internals.',
 'red_evidence':'binding-runtime-red.log: actual Engine-made retained inputs pass the valid candidate but schema-only check incorrectly permits another-guard. Frozen positive/negative contract checks must pass unchanged.',
 'qualification':'Developer-scoped coding diagnostic through qboot client/schema only, not an application-generated microtask or approved plan execution. Independent review, compiler/runtime and mutation checks still required. Original configured two output attempts, no reset.'}})
save('source-inputs.json',{'path':name,'sha256':sha(data),'bytes':len(data),'frozen_test_path':test_path,'frozen_test_sha256':sha(tests),'prompt_path':prompt_path,'prompt_sha256':sha((root/prompt_path).read_bytes()),'protocol_source':'crates/qboot-core/src/conduct/code.rs','protocol_source_sha256':sha(code.encode()),'supervisor_sha256':sha(Path(__file__).read_bytes())})
with (out/'original-source.rs').open('xb') as f:f.write(data)
paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'files':files,'scope':'Developer-scoped guard relevance checker helper through qboot client/exact-edit schema; no Engine plan/execution or whole-feature qualification.'})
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
