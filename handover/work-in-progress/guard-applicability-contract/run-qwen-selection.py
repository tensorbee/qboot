"""One bounded developer coding probe. No qboot plan or target-code authority."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,tarfile,time,urllib.request
root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-guard-selection-check-20261109'
out.mkdir(exist_ok=False)
def sha(b):return hashlib.sha256(b).hexdigest()
def save(name,data):
    with (out/name).open('x') as f:json.dump(data,f,indent=2);f.write('\n')
def local(path,data=None):
    r=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if data is None else json.dumps(data).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(r,timeout=30) as response:return json.load(response)
name='crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/applicability/selection.rs';data=(root/name).read_bytes();text=data.decode()
start=text.index('pub(super) fn check_selection(');end=text.index('\n#[cfg(test)]',start);old=text[start:end];assert text.count(old)==1
prompt_path='assets/prompts/implementer.md';prompt=(root/prompt_path).read_text()
system=prompt.split('+++',2)[2].split('=== TASK ===')[0].strip()
code=(root/'crates/qboot-core/src/conduct/code.rs').read_text()
marker='author.system.push_str("\\nThe engine selected the approved exact-edit protocol'
line=next(line.strip() for line in code.splitlines() if marker in line)
protocol=json.loads(line.removeprefix('author.system.push_str(').removesuffix(');'))
system+='\nDeveloper-scoped control: use the production exact-edit protocol below, without qboot plan or execution authority.\n'+protocol
scope={'path':name,'source_sha256':sha(data),'old':old,'utf8_byte_offset':len(text[:start].encode())}
test_path=name.removesuffix('selection.rs')+'selection_tests.rs';tests=(root/test_path).read_bytes()
def witness(path,start,end=None):
    original=(root/path).read_bytes();source=original.decode();at=source.index(start);stop=len(source) if end is None else source.index(end,at)
    return {'path':path,'sha256':sha(original),'text':source[at:stop]}
inputs={'scope_id':'developer-guard-selection-check-only','system':system,'scope':scope,'task':{
 'id':'developer-guard-selection-check-only',
 'goal':'Implement only check_selection for captured guard fields; caller retains full schema/provenance/question validation and freshness.',
 'contract':[
 'Replace only the supplied function with one exact edits/replacements entry, no files/dispute or other code. Retain function name, visibility and argument/return types; leading underscores on argument bindings may be removed.',
 'Candidate guard_id must equal definition.id; candidate definition_sha256 must equal the supplied canonical definition_hash Value. Every candidate trace must appear exactly in definition.traces. Do not compute a checker/registry hash or select new IDs.',
 'applicable requires nonempty traces and zero questions; not_applicable requires zero traces/questions; uncertain requires zero traces and exactly one question; unknown statuses fail. Reject a blank/whitespace reason. Return clear issues for every detected defect, else empty Vec.',
 'Use existing issue, array and text helpers shown below. No new imports/dependencies/unwrap/expect, I/O, model calls, mutations, authority or source rebasing. The caller validates the full schema, active requirement IDs, source citations and question framing separately; do not inspect citation/question subfields here.'
 ],
 'scope':scope,'module':'use super::* supplies serde_json::Value, SemanticIssue and the shown helpers. Three inputs are immutable Value references.',
 'frozen_tests':{'path':test_path,'sha256':sha(tests),'source':tests.decode()},
 'read_only_witnesses':[
 witness('crates/qboot-core/src/feature_design/proposal.rs','fn issue(', 'fn path('),
 witness('spec/16-sprint-execution.md','### Mechanical guard applicability proposal contract'),
 ],
 'red':'selection-runtime-red.log: the stub permits another guard identity. Original full Engine binding test is also frozen; the narrower unit is synthetic field control, not provenance acceptance.',
 'qualification':'Developer-scoped helper, not qboot-generated task/plan execution. Two original output attempts; previous oversized whole-checker packet produced zero model outputs.'}}
save('input.json',inputs)
# Exact old native envelope, with only new messages, predicts the unchanged profile.
# This is an offline estimate, not a measurement or model response. Actual client enforces the bound again.
prior=root/'handover/research/qwen-guard-applicability-check-20261109/calls'
prior_log=json.loads(next(prior.glob('*.json')).read_text());body=prior_log['attempts'][0]['request']
body['messages'][0]['content']=system
body['messages'][1]['content']=json.dumps(inputs['task'],ensure_ascii=False,separators=(',',':'),sort_keys=True)
wire=json.dumps(body,ensure_ascii=False,separators=(',',':'),sort_keys=True)
import math
estimate=math.ceil(len(wire)/2.6)
save('offline-request-preview.json',{'method':'Original native envelope with new exact system/user messages; complete JSON estimate ceil(chars/2.6), not server usage. Actual client independently enforces original cap.','estimated_tokens':estimate,'limit':6000,'request':body})
assert estimate<=5700,('Split context further before model call; no normative truncation',estimate)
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
