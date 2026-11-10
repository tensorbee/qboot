"""One bounded developer coding probe. No qboot plan or target-code authority."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tarfile,time,urllib.request
root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-guard-selection-check-20261110-repair-1-bounded'
out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def save(name,data):
    with (out/name).open('x') as f:json.dump(data,f,indent=2);f.write('\n')
def local(path,data=None):
    r=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(r,timeout=30) as response:return json.load(response)
prior=root/'handover/research/qwen-guard-selection-check-20261109'
original=json.loads((prior/'input.json').read_text());first=json.loads((prior/'outcome.json').read_text())
assert first['output_attempts']==1 and first['transport_retries']==0
name=original['scope']['path'];data=(root/name).read_bytes();text=data.decode()
start=text.index('pub(super) fn check_selection(');end=text.index('\n#[cfg(test)]',start);old=text[start:end];assert text.count(old)==1
prompt_path='assets/prompts/implementer.md';code=(root/'crates/qboot-core/src/conduct/code.rs').read_text()
scope={'path':name,'source_sha256':sha(data),'old':old,'utf8_byte_offset':len(text[:start].encode())}
system=original['system'];task=original['task'];test_path=task['frozen_tests']['path'];tests=(root/test_path).read_bytes();assert sha(tests)==task['frozen_tests']['sha256']
# The full selected specification and frozen tests remain byte-identical.
# Remove only two engine checklist restatements already expressed by that specification.
removed=task['contract'][1:3]
assert 'canonical definition_sha256' in task['read_only_witnesses'][1]['text']
assert 'Applicable requires nonempty distinct active requirement traces' in task['read_only_witnesses'][1]['text']
assert 'reason must contain' in task['read_only_witnesses'][1]['text']
task['contract']=[task['contract'][0],task['contract'][3]]
task['scope']=scope;task.pop('red');task.pop('qualification');task.pop('id')
api_path='crates/qboot-core/src/validators.rs';api=(root/api_path).read_text();at=api.index('/// One semantic problem');stop=api.index('/// What the interviewer',at)
task['read_only_witnesses'].append({'path':api_path,'sha256':sha(api.encode()),'text':api[at:stop]})
logpath=root/'handover/work-in-progress/guard-applicability-contract/selection-diagnostic-red.log';log=logpath.read_text();at=log.index('thread ');stop=log.index('note: run with',at)
task['repair_feedback']={'actual_diagnostic':log[at:stop],'raw_log_sha256':sha(log.encode()),'validation':'The original frozen behavior control and strict core/library lint pass. Independent holdout fails the existing SemanticIssue JSON-pointer protocol.','change':'Change only issue(...) first-argument field-path string literals to /field JSON pointers. Preserve all object lookup keys, messages, checks and control flow; formatting only otherwise. The entire current candidate is the supplied old function. Do not change tests or add normalization outside this function.'}
save('engine-guidance-compaction.json',{'omitted_unused_task_handle':original['scope_id'],'omitted_engine_checklist_restatements':removed,'reason':'The complete original selected specification, original frozen test source, API witnesses and actual current candidate remain. Only duplicate engine checklist text and old diagnostic/qualification captions are omitted from the wire.','original_task_source':str((prior/'input.json').relative_to(root)),'original_task_sha256':sha((prior/'input.json').read_bytes()),'frozen_test_unchanged':True})
save('operation-budget.json',{'original_output_limit':2,'original_transport_limit':2,'outputs_used':1,'transport_retries_used':0,'remaining_outputs':1,'remaining_transport_retries':2,'first_call':first['call_id'],'no_budget_reset':True})
inputs={'scope_id':'developer-guard-selection-check-only','system':system,'scope':scope,'task':task,'attempt_budget':{'output_attempts':1,'transport_retries':2}}
save('input.json',inputs)
oldlog=json.loads(next((prior/'calls').glob('*.json')).read_text());wire_body=oldlog['attempts'][0]['request'];wire_body['messages'][0]['content']=system;wire_body['messages'][1]['content']=json.dumps(task,ensure_ascii=False,separators=(',',':'),sort_keys=True)
import math
estimate=math.ceil(len(json.dumps(wire_body,ensure_ascii=False,separators=(',',':'),sort_keys=True))/2.6)
save('offline-request-preview.json',{'estimated_tokens':estimate,'limit':6000,'method':'Exact prior native envelope with new system/user messages. Offline complete-JSON estimate, not server usage; client rechecks unchanged cap.','request':wire_body})
assert estimate<=6000,('No call; do not truncate original specification/tests/candidate',estimate)
save('source-inputs.json',{'path':name,'sha256':sha(data),'bytes':len(data),'frozen_test_path':test_path,'frozen_test_sha256':sha(tests),'prompt_path':prompt_path,'prompt_sha256':sha((root/prompt_path).read_bytes()),'protocol_source':'crates/qboot-core/src/conduct/code.rs','protocol_source_sha256':sha(code.encode()),'supervisor_sha256':sha(Path(__file__).read_bytes())})
with (out/'original-source.rs').open('xb') as f:f.write(data)
paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':p,'sha256':sha((root/p).read_bytes())} for p in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'files':files,'scope':'Developer-scoped pure guard selection checker helper through qboot client/exact-edit schema; no Engine plan/execution or whole-feature qualification.'})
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
