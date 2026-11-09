"""One bounded developer coding probe. No qboot plan or target-code authority."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tarfile,time,urllib.request
root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-planning-schema-admission-20261109'
out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def save(name,data):
    with (out/name).open('x') as f:json.dump(data,f,indent=2);f.write('\n')
def local(path,data=None):
    r=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(r,timeout=30) as response:return json.load(response)
name='crates/qboot-core/src/planning/artifacts.rs';data=(root/name).read_bytes();text=data.decode()
start=text.index('pub fn schema(');end=text.index('\nfn traces(',start)
old=text[start:end]
prompt_path='assets/prompts/implementer.md';prompt=(root/prompt_path).read_text()
system=prompt.split('+++',2)[2].split('=== TASK ===')[0].strip()
code=(root/'crates/qboot-core/src/conduct/code.rs').read_text()
marker='author.system.push_str("\\nThe engine selected the approved exact-edit protocol'
line=next(line.strip() for line in code.splitlines() if marker in line)
protocol=json.loads(line.removeprefix('author.system.push_str(').removesuffix(');'))
system+='\nDeveloper-scoped coding control: the production exact-edit protocol below is reused as a constrained instruction, not as approval or execution of a qboot plan.\n'+protocol
scope={'path':name,'source_sha256':sha(data),'old':old,'utf8_byte_offset':len(text[:start].encode())}
test_path='crates/qboot-core/tests/planning_schema_admission.rs';tests=(root/test_path).read_bytes()
save('input.json',{'system':system,'scope':scope,'task':{
 'id':'developer-schema-admission-only','goal':'Unknown planning schema names must fail validation explicitly instead of returning an empty success list.',
 'requirements':['Change only the supplied schema function. Preserve its public signature and the exact registered-schema validation and schema-compilation error behavior.','For an unregistered name, return at least one SemanticIssue with code planning.schema and a message containing that exact name.','No new dependencies, caching, changed tests, other functions, approval policy or review-severity changes. Do not introduce unwrap, TODO or placeholders.','Return one edits entry with the supplied full-file SHA256 and one replacement whose old text is the entire supplied function. New code must fit that exact function scope. Do not return files or a dispute.'],
 'api_facts':['SchemaStore::builtin() returns Result<SchemaStore,SchemaError>.','store.validate(name, value) returns Option<Vec<qboot_model::Issue>>; None means the schema is absent.','Existing issue(code: &str, message: impl Into<String>) -> SemanticIssue; Value and SemanticIssue are already imported.'],
 'source_scope':scope,'frozen_tests':{'path':test_path,'sha256':sha(tests),'text':tests.decode()},
 'red_evidence':'The unknown-name test fails with got []; registered-schema positive/negative control passes.',
 'qualification':'Developer-scoped packet, not qboot-generated task boundaries or Engine plan execution. Human review and real frozen tests are still required.'}})
save('source-inputs.json',{'path':name,'sha256':sha(data),'bytes':len(data),'frozen_test_path':test_path,'frozen_test_sha256':sha(tests),'prompt_path':prompt_path,'prompt_sha256':sha((root/prompt_path).read_bytes()),'protocol_source':'crates/qboot-core/src/conduct/code.rs','protocol_source_sha256':sha(code.encode()),'supervisor_sha256':sha(Path(__file__).read_bytes())})
with (out/'original-source.rs').open('xb') as f:f.write(data)
paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'files':files,'scope':'Developer-scoped qboot-client coding probe; no Engine plan/execution, deployment or whole-feature qualification.'})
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
