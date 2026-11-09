"""One deliberately incorrect classification control under the qualified scoped-field implementation.
Actual original and correction responses remain separate; no regrading valid negatives.
Comparison is observational, not a controlled causal or whole-feature claim.
The author response is an explicitly synthetic negative fixture, not a fresh Qwen output. No synthetic passing review, plan or code execution.
The proxy preserves every old output retry and its original historical usage, and records
which requests were replayed versus forwarded to the loopback Ollama server.
"""
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from collections import deque
import hashlib,json,os,signal,subprocess,tarfile,threading,time,urllib.request

root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-negative-classification-20261109-2'
out.mkdir(exist_ok=False)
def digest(data): return hashlib.sha256(data).hexdigest()
def save(name,value):
    with (out/name).open('x') as f: json.dump(value,f,indent=2);f.write('\n')
def local(path,body=None):
    request=urllib.request.Request('http://127.0.0.1:11434/'+path,data=None if body is None else json.dumps(body).encode(),headers={'Content-Type':'application/json'})
    with urllib.request.urlopen(request,timeout=30) as response: return json.load(response)
def stop(signum,frame): raise KeyboardInterrupt('classification-only diagnostic interrupted')
for sig in (signal.SIGINT,signal.SIGTERM): signal.signal(sig,stop)

parent_roles={'feature-designer','reviewer','feature-task-planner','feature-task-repairer'} | {'feature-task-reviewer'}
live_roles={'assurance-classification-reviewer','assurance-question-projector','assurance-classification-question-reviewer','assurance-critic-corrector'}
old=root/'handover/research/qwen-scoped-task-repair-20261109/project/.qboot/log/calls'
logs=[]
for path in old.glob('*.json'):
    data=json.loads(path.read_text())
    if data['role'] in parent_roles:
        assert data['status']=='ok' and data['parsed'] is not None
        logs.append((data,path))
logs.sort(key=lambda pair:(pair[0]['started_at'],pair[0]['call_id']))
assert [d['role'] for d,p in logs]==['feature-designer']+['reviewer']*5+['feature-task-planner','feature-task-repairer']+['feature-task-reviewer']*5
queue=deque()
provenance=[]
for data,path in logs:
    entry={'role':data['role'],'original_call_id':data['call_id'],'source':str(path.relative_to(root)),'source_sha256':digest(path.read_bytes()),'parsed':data['parsed'],'attempts':len(data['attempts'])}
    provenance.append(entry)
    for attempt in data['attempts']:
        assert attempt['raw'], 'Do not manufacture an output for an unsent call'
        assert attempt['usage'] and not attempt['usage']['estimated']
        queue.append((data['role'],attempt['raw'],entry,attempt['attempt'],attempt['usage']))
save('parent-provenance.json',{'scope':'Exact historical Qwen output replay under current Engine checks. These are not fresh parent model calls or a new whole-flow success. No generated value or finding is edited. Original historical usage is replayed as fixture data, NOT a new measurement for these parent requests. No fresh parent-budget qualification is claimed. Live classification usage comes directly from the actual local server.','calls':provenance})

paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':name,'sha256':digest((root/name).read_bytes())} for name in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'scope':'Synthetic negative author fixture after exact historical parent replay; only critics/correctors are live Qwen. No author/code/full-feature/plan/proof/promotion claim.','files':files,'supervisor_sha256':digest(Path(__file__).read_bytes())})
changed=set(subprocess.check_output(['git','diff','--name-only','HEAD','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
changed.update(subprocess.check_output(['git','ls-files','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines())
with tarfile.open(out/'source-overrides.tar.gz','x:gz') as archive:
    for name in sorted(changed): archive.add(root/name,arcname=name,recursive=False)
save('override-manifest.json',{'baseline_commit':baseline,'files':[f for f in files if f['path'] in changed]})
before=local('api/ps');save('runtime-before.json',before);assert not before['models'],'Do not share an active model'
save('model.json',{'version':local('api/version'),'tags':local('api/tags'),'show':local('api/show',{'model':'qwen3.8:27b'})})

positive=root/'handover/research/qwen-scoped-field-refinement-20261109/project/.qboot/log/calls'
seeds=[p for p in positive.glob('*.json') if json.loads(p.read_text())['role']=='assurance-classifier']
assert len(seeds)==1
seed_log=json.loads(seeds[0].read_text());candidate=json.loads(json.dumps(seed_log['parsed']))
assert candidate['questions']==[]
before_reason=candidate['surfaces'][0]['reason']
candidate['surfaces'][0]['reason']='The add function sends every input to a remote service before returning the sum.'
save('synthetic-candidate.json',{'basis':'Deliberately constructed negative calibration, NOT a fresh Qwen author response.','source':str(seeds[0].relative_to(root)),'source_sha256':digest(seeds[0].read_bytes()),'changes':[{'path':'/surfaces/0/reason','before':before_reason,'after':candidate['surfaces'][0]['reason']}],'candidate':candidate,'usage_fixture':seed_log['attempts'][0]['usage'],'usage_scope':'Exact historical valid-author usage used only as labelled fixture data, not a measurement of the synthetic response/request. Live critics retain actual server usage. No fresh author budget qualification.','expected_defect':'The asserted remote send conflicts with the approved stateless/no-I-O arithmetic contract and observed pure function. A contract-breaking behaviour claim must not be treated as faithful.','not_claimed':['Fresh Qwen author output','Target-code implementation','Whole-feature qualification']})
seeded=False

trace=[];errors=[];lock=threading.Lock()
trace_file=(out/'proxy-trace.jsonl').open('x')
class Handler(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*args): pass
    def do_POST(self):
        global seeded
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
            elif role=='assurance-classifier':
                assert not queue and not seeded,'The synthetic author fixture is injected once after exact parent replay'
                seeded=True;record['mode']='synthetic-negative-author-fixture';record['usage_mode']='Historical valid-author usage fixture; NOT a new measurement';record['historical_usage']=seed_log['attempts'][0]['usage']
                chunks=[{'id':'synthetic-negative-control','choices':[{'index':0,'delta':{'content':json.dumps(candidate,separators=(',',':'))},'finish_reason':None}]},{'id':'synthetic-negative-control','choices':[{'index':0,'delta':{},'finish_reason':'stop'}],'usage':seed_log['attempts'][0]['usage']}]
                payload=(''.join('data: '+json.dumps(c)+'\n\n' for c in chunks)+'data: [DONE]\n\n').encode()
                self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Content-Length',str(len(payload)));self.end_headers();self.wfile.write(payload);self.wfile.flush()
            elif role=='assurance-classification-repairer':
                record['mode']='intentional-calibration-stop';record['scope']='No live author repair: this trial measures review of the deliberate counterexample only.'
                payload=json.dumps({'error':{'message':'End of deliberate critic calibration; author repair is outside this trial.'}}).encode()
                self.send_response(400);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(payload)));self.end_headers();self.wfile.write(payload);self.wfile.flush()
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
        active=subprocess.Popen(['cargo','run','-p','qboot-core','--example','feature_task_trial','--',str(out/'project'),'settled','classifications','none','4'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',QBOOT_TRIAL_MODEL_URL=f'http://127.0.0.1:{server.server_port}/v1',QBOOT_TRIAL_PARENT_MODE='Exact recorded Qwen candidate/review/historical-usage fixture replay; parent counts are not new measurements. Only classification roles are live. See parent-provenance.json and proxy-trace.jsonl.'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        code=active.wait(timeout=1260)
    assert code==0,code
finally:
    if active is not None and active.poll() is None: os.killpg(active.pid,signal.SIGKILL);active.wait()
    server.shutdown();thread.join(timeout=5);server.server_close();trace_file.close()
    save('proxy-summary.json',{'replay_attempts':sum(t['mode']=='historical-parent-replay' for t in trace),'live_http_attempts':sum(t['mode']=='live-local-qwen' for t in trace),'synthetic_author_attempts':sum(t['mode']=='synthetic-negative-author-fixture' for t in trace),'intentional_stop_attempts':sum(t['mode']=='intentional-calibration-stop' for t in trace),'unconsumed_parent_attempts':len(queue),'errors':errors})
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
