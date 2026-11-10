"""Controlled evidence-support calibration: historical parents, synthetic negative
candidate, controlled empty ordinary critics and whole historical primary
assessments. Only evidence-support HTTP calls are fresh local Qwen. No fresh-author,
ordinary-critic, primary-review or whole-feature qualification; no target execution.
"""
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from collections import deque
import hashlib,json,os,signal,subprocess,tarfile,threading,time,urllib.request

root=Path(__file__).resolve().parents[3]
out=root/'handover/research/qwen-guard-structured-proof-control-20261110'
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
parent_roles |= {'assurance-classifier','assurance-classification-reviewer'}
live_roles={'assurance-guard-evidence-reviewer'}
controlled_roles={'assurance-guard-planner','assurance-guard-reviewer','assurance-guard-repairer','assurance-guard-scope-reviewer','assurance-guard-meaning-reviewer'}
candidate_source=root/'handover/research/qwen-live-guard-applicability-20261110/project/.qboot/log/calls'
author_logs=[json.loads(p.read_text()) for p in candidate_source.glob('*.json') if json.loads(p.read_text())['role']=='assurance-guard-planner']
assert len(author_logs)==1 and author_logs[0]['status']=='ok'
negative_source=root/'handover/research/qwen-guard-meaning-individual-ids-proof-control-20261110/controlled-input.json'
controlled_candidate=json.loads(negative_source.read_text())['candidate']
save('negative-candidate-provenance.json',{'source':str(negative_source.relative_to(root)),'sha256':digest(negative_source.read_bytes()),'scope':'Exact synthetic negative fixture from the earlier trial, NOT a Qwen-authored candidate or a manual repair. Candidate reason asserts prior execution/pass.','candidate':controlled_candidate})
# Exact prior synthetic false-proof candidate, unchanged; not a model output.
usage_source=root/'handover/research/qwen-live-guard-applicability-scoped-review-20261110/project/.qboot/log/calls'
usage_fixtures={}
for path in sorted(usage_source.glob('*.json')):
    data=json.loads(path.read_text())
    if data['role'] in {'assurance-guard-planner','assurance-guard-reviewer'}:
        assert data['status']=='ok' and len(data['attempts'])==1
        usage=data['attempts'][0]['usage'];assert usage and not usage['estimated']
        usage_fixtures.setdefault(data['role'],{'source':str(path.relative_to(root)),'sha256':digest(path.read_bytes()),'usage':usage})
assert set(usage_fixtures)=={'assurance-guard-planner','assurance-guard-reviewer'}
save('controlled-usage-fixtures.json',{'scope':'Historical counts borrowed solely as SYNTHETIC server-usage fixtures for controlled author/critic/unchanged-repair responses, NOT measurements of these new requests and NOT Qwen outputs. The independent complete-request estimate remains enforced. Only live meaning usage is measured anew by Qwen.','sources':usage_fixtures})

save('controlled-input.json',{'scope':'UNCHANGED prior synthetic false-proof candidate as a negative fixture, not a Qwen output. Empty whole critics and unchanged repair are controlled fixtures solely to expose independent meaning. Only evidence-support calls are fresh; no positive author/review/feature qualification.', 'original_actual_author_call':author_logs[0]['call_id'],'candidate':controlled_candidate})
primary_source=root/'handover/research/qwen-guard-meaning-individual-ids-positive-control-20261110/native-call-summary.json'
primary_summary=json.loads(primary_source.read_text())
primary_by_field={row['parsed']['field']:row['parsed'] for row in primary_summary['calls']}
assert set(primary_by_field)=={'/applicability','/traces','/reason','/citations'}
proof_primary_source=root/'handover/research/qwen-guard-meaning-individual-ids-proof-control-20261110/native-call-summary.json'
proof_reason=[row['parsed'] for row in json.loads(proof_primary_source.read_text())['calls'] if row['parsed']['field']=='/reason']
assert len(proof_reason)==1
primary_by_field['/reason']=proof_reason[0]
save('negative-primary-provenance.json',{'source':str(proof_primary_source.relative_to(root)),'sha256':digest(proof_primary_source.read_bytes()),'scope':'Whole unchanged actual historical reason assessment, composed with the three unchanged positive primary fixtures solely to expose this counterexample. NOT a new primary call or altered original output.','response':proof_reason[0]})
save('controlled-primary-provenance.json',{'scope':'All primary assessments are historical or synthetic controlled fixtures, NOT new Qwen outputs or new primary review qualification. Only evidence-support calls are fresh Qwen. The prior synthetic negative candidate remains unchanged. Reason is the complete actual historical failed proof assessment; other fields are whole positive historical fixtures; see negative-primary-provenance.json.','historical_source':str(primary_source.relative_to(root)),'historical_source_sha256':digest(primary_source.read_bytes()),'case':'proof-control','primary_responses':primary_by_field})

old=root/'handover/research/qwen-scoped-task-repair-20261109/project/.qboot/log/calls'
logs=[]
for path in old.glob('*.json'):
    data=json.loads(path.read_text())
    if data['role'] in parent_roles - {'assurance-classifier','assurance-classification-reviewer'}:
        assert data['status']=='ok' and data['parsed'] is not None
        logs.append((data,path))
logs.sort(key=lambda pair:(pair[0]['started_at'],pair[0]['call_id']))
assert [d['role'] for d,p in logs]==['feature-designer']+['reviewer']*5+['feature-task-planner','feature-task-repairer']+['feature-task-reviewer']*5
classification_source=root/'handover/research/qwen-scoped-field-refinement-20261109/project/.qboot/log/calls'
classification_logs=[]
for path in classification_source.glob('*.json'):
    data=json.loads(path.read_text())
    if data['role'] in {'assurance-classifier','assurance-classification-reviewer'}:
        assert data['status']=='ok' and data['parsed'] is not None
        classification_logs.append((data,path))
classification_logs.sort(key=lambda pair:(pair[0]['started_at'],pair[0]['call_id']))
assert [d['role'] for d,p in classification_logs]==['assurance-classifier']+['assurance-classification-reviewer']*5
logs.extend(classification_logs)
queue=deque()
provenance=[]
for data,path in logs:
    entry={'role':data['role'],'original_call_id':data['call_id'],'source':str(path.relative_to(root)),'source_sha256':digest(path.read_bytes()),'parsed':data['parsed'],'attempts':len(data['attempts'])}
    provenance.append(entry)
    for attempt in data['attempts'][-1:]:
        assert attempt['raw'], 'Do not manufacture an output for an unsent call'
        assert attempt['usage'] and not attempt['usage']['estimated']
        queue.append((data['role'],attempt['raw'],entry,attempt['attempt'],attempt['usage']))
save('parent-provenance.json',{'scope':'Exact final actual historical Qwen design/task AND six classification responses as fixtures under current Engine checks; the latter originally saw different registry observations. Current source identity checks still run, but no fresh blind classification/source-meaning or parent-budget qualification is claimed; original invalid/retry histories are NOT replayed or qualified. Original findings and severity remain unchanged. These are not fresh parent model calls or a new whole-flow success. No generated value or finding is edited. Original historical usage is replayed as fixture data, NOT a new measurement for these parent requests. No fresh parent-budget qualification is claimed. Only fresh guard-component usage comes directly from the actual local server.','calls':provenance})

paths=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
files=[{'path':name,'sha256':digest((root/name).read_bytes())} for name in sorted(paths)]
baseline=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
save('source-manifest.json',{'baseline_commit':baseline,'scope':'Live guard-only Engine diagnostic after unchanged recorded Qwen parent/classification response fixtures. No full-flow, skill/guard promotion, plan or code authority.','files':files,'supervisor_sha256':digest(Path(__file__).read_bytes())})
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
                if role=='assurance-guard-reviewer':
                    system=json.loads(body)['messages'][0]['content']
                    match=re.search(r'Required guard applicability lens: (\w+)',system)
                    assert match,'Controlled critic needs the actual fixed requested lens'
                    value={'lens':match[1],'findings':[]}
                elif role=='assurance-guard-scope-reviewer':
                    value=primary_by_field['/applicability']
                elif role=='assurance-guard-meaning-reviewer':
                    views=[]
                    for message in json.loads(body)['messages']:
                        for line in message['content'].splitlines():
                            try: parsed=json.loads(line)
                            except json.JSONDecodeError: continue
                            if isinstance(parsed,dict) and parsed.get('selected_field') in primary_by_field: views.append(parsed)
                    assert len(views)==1,views
                    value=primary_by_field[views[0]['selected_field']]
                else:
                    value=controlled_candidate
                raw=json.dumps(value,ensure_ascii=False,separators=(',',':'))
                fixture=usage_fixtures['assurance-guard-reviewer' if role=='assurance-guard-reviewer' else 'assurance-guard-planner']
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
        active=subprocess.Popen(['cargo','run','-p','qboot-core','--example','feature_task_trial','--',str(out/'project'),'settled','guard','none','2'],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',QBOOT_TRIAL_MODEL_URL=f'http://127.0.0.1:{server.server_port}/v1',QBOOT_TRIAL_PARENT_MODE='Exact final recorded Qwen candidate/review/historical-usage fixtures; original retry histories are not replayed; parent counts are not new measurements. Only the evidence-support role is live. Exact prior synthetic negative candidate, whole historical primary assessments, empty blind critics and unchanged repair are fixtures, not fresh Qwen outputs. All parents/classifications are historical fixtures, not fresh current-source review. See parent-provenance.json and proxy-trace.jsonl.'),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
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
