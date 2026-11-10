"""Fresh classification question projection/prose only. Historical parents and
controlled classification candidate/whole critics are explicit fixtures. No fresh
author, whole classification or whole-feature qualification; no target execution.
"""
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from collections import deque
import hashlib,json,os,signal,subprocess,tarfile,threading,time,urllib.request

root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-population-question-coupled-20261110'
out.mkdir(exist_ok=False)
def digest(data): return hashlib.sha256(data).hexdigest()
def save(name,value):
    with (out/name).open('x') as f: json.dump(value,f,indent=2);f.write('\n')
def local(path,body=None):
    request=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if body is None else json.dumps(body).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(request,timeout=30) as response: return json.load(response)
def stop(signum,frame): raise KeyboardInterrupt('classification-only diagnostic interrupted')
for sig in (signal.SIGINT,signal.SIGTERM): signal.signal(sig,stop)

parent_roles={'feature-designer','reviewer','feature-task-planner','feature-task-repairer','feature-task-reviewer'}
live_roles={'assurance-question-projector','assurance-classification-question-reviewer'}
controlled_roles={'assurance-classifier','assurance-classification-reviewer','assurance-classification-repairer'}
candidate_source=root/'handover/work-in-progress/applicability-population/question-parent-passing-calls/record.json'
base_candidate=json.loads(candidate_source.read_text())['candidate']
controlled_candidate=json.loads(json.dumps(base_candidate))
# Explicit synthetic coupled-choice negative; not a Qwen-authored question or repair.
controlled_candidate['questions'][0]={'question':'Who may change the library code?','why':'This separates code-edit access from release approval.','options':['Project developers may edit the code','Project developers may edit the code and approve releases'],'proposed_default':'Project developers may edit the code','recommendation_reason':'This proposes code-edit access without silently deciding release authority.'}
save('controlled-input.json',{'source':str(candidate_source.relative_to(root)),'source_sha256':digest(candidate_source.read_bytes()),'scope':'Controlled classification with explicit synthetic coupled-choice question, NOT a fresh Qwen author/classifier or a manual target-code repair. Whole critics and unchanged classification repair are controlled fixtures. Only projection/prose question roles are fresh.','candidate':controlled_candidate})
usage_source=root/'handover/research/qwen-live-guard-applicability-scoped-review-20261110/project/.qboot/log/calls'
usage_fixtures={}
for path in sorted(usage_source.glob('*.json')):
 data=json.loads(path.read_text())
 if data['role'] in {'assurance-guard-planner','assurance-guard-reviewer'}:
  assert data['status']=='ok' and len(data['attempts'])==1
  usage=data['attempts'][0]['usage'];assert usage and not usage['estimated']
  usage_fixtures.setdefault(data['role'],{'source':str(path.relative_to(root)),'sha256':digest(path.read_bytes()),'usage':usage})
assert set(usage_fixtures)=={'assurance-guard-planner','assurance-guard-reviewer'}
save('controlled-usage-fixtures.json',{'scope':'SYNTHETIC fixture counts borrowed from historical guard calls solely for controlled classifier/whole-critic/unchanged-repair responses; NOT new request measurements or actual new Qwen outputs. Independent complete native request estimates still apply. Fresh question-call usage is measured by the actual local server.','sources':usage_fixtures})

old=root/'handover/research/qwen-scoped-task-repair-20261109/project/.qboot/log/calls'
logs=[]
for path in old.glob('*.json'):
    data=json.loads(path.read_text())
    if data['role'] in parent_roles - {'assurance-classifier','assurance-classification-reviewer'}:
        assert data['status']=='ok' and data['parsed'] is not None
        logs.append((data,path))
logs.sort(key=lambda pair:(pair[0]['started_at'],pair[0]['call_id']))
assert [d['role'] for d,p in logs]==['feature-designer']+['reviewer']*5+['feature-task-planner','feature-task-repairer']+['feature-task-reviewer']*5

queue=deque()
provenance=[]
for data,path in logs:
    entry={'role':data['role'],'original_call_id':data['call_id'],'source':str(path.relative_to(root)),'source_sha256':digest(path.read_bytes()),'parsed':data['parsed'],'attempts':len(data['attempts'])}
    provenance.append(entry)
    for attempt in data['attempts'][-1:]:
        assert attempt['raw'], 'Do not manufacture an output for an unsent call'
        assert attempt['usage'] and not attempt['usage']['estimated']
        queue.append((data['role'],attempt['raw'],entry,attempt['attempt'],attempt['usage']))
save('parent-provenance.json',{'scope':'Exact final actual historical Qwen design/task responses as fixtures under current Engine checks. Classification candidate, whole critics and unchanged repair are separate controlled fixtures, not historical classification responses. Current source identity checks still run, but no fresh blind parent/source-meaning or parent-budget qualification is claimed; original invalid/retry histories are NOT replayed or qualified. Original findings and severity remain unchanged. These are not fresh parent model calls or a new whole-flow success. No generated value or finding is edited. Original historical usage is replayed as fixture data, NOT a new measurement for these parent requests. No fresh parent-budget qualification is claimed. Only fresh question-component usage comes directly from the actual local server.','calls':provenance})

paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':name,'sha256':digest((root/name).read_bytes())} for name in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'scope':'Live question-only Engine diagnostic after recorded Qwen design/task fixtures and explicit controlled classification fixtures. No full-flow, skill/guard promotion, plan or code authority.','files':files,'supervisor_sha256':digest(Path(__file__).read_bytes())})
changed=set(subprocess.check_output(['git','diff','--name-only','HEAD','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
changed.update(subprocess.check_output(['git','ls-files','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
with tarfile.open(out/'source-overrides.tar.gz','x:gz') as archive:
    for name in sorted(changed): archive.add(root/name,arcname=name,recursive=False)
save('override-manifest.json',{'baseline_commit':baseline,'files':[f for f in files if f['path'] in changed]})
before=local('api/ps');save('runtime-before.json',before);assert not before['models'],'Do not share an active model'
save('model.json',{'version':local('api/version'),'tags':local('api/tags'),'show':local('api/show',{'model':'qwen3.8:27b'})})
trace=[];errors=[];lock=threading.Lock()
trace_file=(out/'proxy-trace.jsonl').open('x')
class Handler(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*args): pass
    def do_POST(self):
        try:
            assert self.path=='/v1/chat/completions'
            count=int(self.headers['Content-Length']);assert 0<count<=1024*1024
            body=self.rfile.read(count);role=self.headers['X-Qboot-Role']
            record={'sequence':len(trace)+1,'role':role,'request_sha256':digest(body)}
            if role in parent_roles:
                assert queue,'No unrecorded parent repair or review is allowed'
                expected,raw,source,attempt,usage=queue.popleft();assert role==expected,(role,expected)
                record.update(mode='historical-parent-replay',source=source['source'],source_sha256=source['source_sha256'],original_attempt=attempt,usage_mode='historical fixture count for original request; not a new measurement',historical_usage=usage)
                chunks=[{'id':'recorded-parent-replay','choices':[{'index':0,'delta':{'content':raw},'finish_reason':None}]},{'id':'recorded-parent-replay','choices':[{'index':0,'delta':{},'finish_reason':'stop'}],'usage':usage}]
                data=''.join('data: '+json.dumps(c)+'\n\n' for c in chunks)+'data: [DONE]\n\n'
                payload=data.encode()
                self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Content-Length',str(len(payload)));self.end_headers()
                self.wfile.write(payload);self.wfile.flush()
            elif role in controlled_roles:
                assert not queue,'All historical setup fixtures must be consumed first'
                import re
                if role=='assurance-classification-reviewer':
                    system=json.loads(body)['messages'][0]['content']
                    match=re.search(r'Required classification lens: (\w+)',system)
                    assert match,'Controlled critic needs the fixed requested lens'
                    value={'lens':match[1],'findings':[]}
                else:
                    value=controlled_candidate
                raw=json.dumps(value,ensure_ascii=False,separators=(',',':'))
                fixture=usage_fixtures['assurance-guard-reviewer' if role=='assurance-classification-reviewer' else 'assurance-guard-planner']
                record.update(mode='controlled-synthetic-fixture',response_sha256=digest(raw.encode()),usage_mode='SYNTHETIC historical count fixture, NOT new measurements or an actual Qwen response.',usage_fixture=fixture)
                chunks=[{'id':'controlled-negative-calibration','choices':[{'index':0,'delta':{'content':raw},'finish_reason':None}]},{'id':'controlled-negative-calibration','choices':[{'index':0,'delta':{},'finish_reason':'stop'}],'usage':fixture['usage']}]
                payload=(''.join('data: '+json.dumps(c)+'\n\n' for c in chunks)+'data: [DONE]\n\n').encode()
                self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Content-Length',str(len(payload)));self.end_headers();self.wfile.write(payload);self.wfile.flush()
            else:
                assert not queue,'All original parent attempts must be consumed first'
                assert role in live_roles,role
                record['mode']='live-local-qwen'
                request=urllib.request.Request('http://127.0.0.1:11434/v1/chat/completions',data=body,headers={'Content-Type':'application/json','X-Qboot-Role':role,'X-Qboot-Call-Id':self.headers['X-Qboot-Call-Id']})
                with urllib.request.urlopen(request,timeout=660) as response:
                    self.send_response(response.status);self.send_header('Content-Type','text/event-stream');self.send_header('Connection','close');self.end_headers()
                    while True:
                        chunk=response.read1(65536)
                        if not chunk: break
                        self.wfile.write(chunk);self.wfile.flush()
                self.close_connection=True
            with lock:
                trace.append(record);trace_file.write(json.dumps(record)+'\n');trace_file.flush()
        except Exception as error:
            with lock: errors.append(repr(error))
            self.close_connection=True
            try: self.send_error(502,str(error))
            except Exception: pass

server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
save('proxy-setup.json',{'loopback_port':server.server_port,'parent_usage_mode':'Original historical fixture usage, not new parent-request measurements. No parent-budget or full-flow qualification.','expected_replayed_calls':len(logs),'expected_replayed_http_attempts':len(queue),'live_roles':sorted(live_roles)})
active=None;started=time.monotonic()
try:
    with (out/'run.log').open('xb') as log:
        active=subprocess.Popen(['cargo','run','-p','qboot-core','--example','feature_task_trial','--',str(out/'project'),'settled','guard-classifications','none','2'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',QBOOT_TRIAL_MODEL_URL=f'http://127.0.0.1:{server.server_port}/v1',QBOOT_TRIAL_PARENT_MODE='Exact final recorded Qwen candidate/review/historical-usage fixtures; original retry histories are not replayed; parent counts are not new measurements. Only question projection/prose roles are live. Controlled classification/question, whole critics and unchanged repair are fixtures, not fresh Qwen outputs. Design/task parents are historical; classification candidate, whole critics and unchanged repair are controlled fixtures, not fresh current-source review. See parent-provenance.json and proxy-trace.jsonl.'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        code=active.wait(timeout=1260)
    assert code==0,code
finally:
    if active is not None and active.poll() is None: os.killpg(active.pid,signal.SIGKILL);active.wait()
    server.shutdown();thread.join(timeout=5);server.server_close();trace_file.close()
    save('proxy-summary.json',{'replay_attempts':sum(t['mode']=='historical-parent-replay' for t in trace),'live_http_attempts':sum(t['mode']=='live-local-qwen' for t in trace),'controlled_fixture_attempts':sum(t['mode']=='controlled-synthetic-fixture' for t in trace),'unconsumed_parent_attempts':len(queue),'errors':errors})
    actual=[{'path':name,'sha256':digest((root/name).read_bytes())} for name in sorted(paths)]
    names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
    unchanged=files==actual and sorted(names)==sorted(paths)
    save('source-verification.json',{'inputs':len(files),'allMatch':unchanged,'elapsed_s':time.monotonic()-started})
    after=local('api/ps');save('runtime-after-run.json',after)
    if len(after['models'])==1 and after['models'][0]['name']=='qwen3.8:27b': save('owned-runtime-unload.json',local('api/generate',{'model':'qwen3.8:27b','keep_alive':0,'stream':False}))
    save('runtime-after.json',local('api/ps'))
    assert unchanged,'Frozen source changed during trial'
    assert not errors,errors
print(str(out),flush=True)
