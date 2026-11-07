"""Freeze the integrated question workflow and its actual verification once."""
from pathlib import Path
import datetime,hashlib,json,re,shutil,tarfile
OUT=Path(__file__).resolve().parent
ROOT=OUT.parents[2]
TMP=Path('/tmp')
if (OUT/'manifest.json').exists(): raise SystemExit('checkpoint already captured; preserve it')
def sha(data):return hashlib.sha256(data).hexdigest()
rows=json.loads((TMP/'qboot-m11-question-sources.json').read_text())
for r in rows:
 p=ROOT/r['path']
 if sha(p.read_bytes())!=r['sha256'] or p.stat().st_mode&0o777!=r['mode']:raise SystemExit('source differs: '+r['path'])
with tarfile.open(TMP/'qboot-m11-question-sources.tar.gz') as a:
 archived={m.name:sha(a.extractfile(m).read()) for m in a.getmembers()}
if archived!={r['path']:r['sha256'] for r in rows}:raise SystemExit('source archive differs')
ci=(TMP/'qboot-m11-question-root-ci-sorted.log').read_text()
if '== ci passed in 788.1s ==' not in ci or '232 passed' not in ci or 'Tests  61 passed' not in ci:raise SystemExit('full CI incomplete')
linux=(TMP/'qboot-m11-question-linux-final-sorted.log').read_text()
count=sum(map(int,re.findall(r'test result: ok\. (\d+) passed;',linux)))
match=json.loads((TMP/'qboot-m11-question-linux-match-final.json').read_text())
if count!=500 or 'FAILED' in linux or 'error:' in linux or match!=dict(checked=341,mismatches=[]):raise SystemExit('Linux incomplete')
network=(TMP/'qboot-m11-question-linux-network-final.txt').read_text()
if not network.startswith('"none" ') or '"IPAddress":""' not in network:raise SystemExit('network was not disabled')
smoke=json.loads((TMP/'qboot-m11-question-native-smoke.json').read_text())
app=ROOT/smoke['application']
if sha(app.read_bytes())!=smoke['application_sha256'] or len(smoke['jobs'])!=2:raise SystemExit('native smoke differs')
logs={
 'sources.json':'qboot-m11-question-sources.json','sources.tar.gz':'qboot-m11-question-sources.tar.gz',
 'ci.log':'qboot-m11-question-root-ci-sorted.log','linux.log':'qboot-m11-question-linux-final-sorted.log',
 'linux-inputs.json':'qboot-m11-question-linux-inputs.json','linux-match.json':'qboot-m11-question-linux-match-final.json',
 'linux-network.txt':'qboot-m11-question-linux-network-final.txt','linux-run.sh':'qboot-m11-question-linux-run.sh',
 'toolchain.json':'qboot-m11-question-toolchain.json','native-build.log':'qboot-m11-question-native-final.log',
 'native-adhoc.log':'qboot-m11-question-native-adhoc.log','native-signature.log':'qboot-m11-question-native-signature.log',
 'native-smoke.json':'qboot-m11-question-native-smoke.json','bindings.log':'qboot-m11-question-root-bindings-sorted.log',
 'integration-receipt.json':'qboot-m11-question-integration-receipt.json','browser-reviewed-baselines.log':'qboot-m11-question-browser-reviewed-baselines.log',
 'visual-census.json':'qboot-m11-question-final-visual-census.json','initial-visual-census.json':'qboot-m11-question-initial-visual-census.json',
 'initial-visual-contact.png':'qboot-m11-question-visual-review-contact.png','golden-meaning-review.json':'qboot-m11-question-reason-snapshot-review.json',
 'staged-core.log':'qboot-m11-question-final-core.log','staged-workflows.log':'qboot-m11-question-canonical-workflows-green.log',
 'staged-code-decisions.log':'qboot-m11-unanswered-code-and-test-decisions-green.log',
 'staged-client.log':'qboot-m11-model-request-guards-green.log','staged-clippy.log':'qboot-m11-question-final-staged-clippy-second.log',
 'project-type-green.log':'qboot-m11-project-type-template-green.log','catalogue-green.log':'qboot-m11-question-catalogue-fixtures-green.log',
 'failures/initial-browser.log':'qboot-m11-question-browser-initial.log',
 'failures/catalogue-fixture-ci.log':'qboot-m11-question-root-ci-final.log',
 'failures/schema-order-ci.log':'qboot-m11-question-root-ci-fixture-corrected.log',
 'failures/initial-bindings-sandbox.log':'qboot-m11-question-root-bindings.log',
 'failures/initial-workflows-sandbox.log':'qboot-m11-question-workflows-renewed.log',
 'failures/interrupted-initial-ci.log':'qboot-m11-question-root-ci-first.log',
 'failures/interrupted-native-build.log':'qboot-m11-question-native-build.log',
 'failures/before-fixture-sources.json':'qboot-m11-question-before-fixture-sources.json',
 'failures/before-fixture-sources.tar.gz':'qboot-m11-question-before-fixture-sources.tar.gz',
}
for n in ['operator-question-runtime-red','operator-question-semantic-red','question-marker-runtime-red','canonical-question-card-runtime-red','canonical-answer-reference-runtime-red','recommendation-reason-runtime-red','question-framer-corrected-runtime-red','unanswered-code-decision-corrected-runtime-red','unanswered-implementation-decision-runtime-red','extra-request-authority-runtime-red','delayed-answer-draft-runtime-red','clicked-question-selection-red','option-roundtrip-runtime-red','canonical-answer-writes-runtime-red','diagram-question-draft-fourth-runtime-red','project-type-template-runtime-red']:
 logs['runtime-red/'+n+'.log']='qboot-m11-'+n+'.log'
for target,name in logs.items():
 p=TMP/name;dest=OUT/target;dest.parent.mkdir(parents=True,exist_ok=True)
 if dest.exists() and dest.read_bytes()!=p.read_bytes():raise SystemExit('partial proof differs: '+target)
 if not dest.exists():shutil.copyfile(p,dest)
for p in (TMP/'qboot-m11-question-visual-before').rglob('*.png'):
 dest=OUT/'visual-before'/p.relative_to(TMP/'qboot-m11-question-visual-before');dest.parent.mkdir(parents=True,exist_ok=True)
 if dest.exists() and dest.read_bytes()!=p.read_bytes():raise SystemExit('visual proof differs')
 if not dest.exists():shutil.copyfile(p,dest)
evidence=[dict(path=p.relative_to(ROOT).as_posix(),bytes=p.stat().st_size,sha256=sha(p.read_bytes())) for p in sorted(OUT.rglob('*')) if p.is_file() and p.name!='manifest.json']
manifest=dict(version=1,captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
 scope='Complete framing for existing model-question producers, reviewed finding framing, execution-decision stopping, canonical answer destinations and analysis context, scoped revision-safe drafts, reserved model request fields and project-type prompt expansion. No automatic decision packets, typed-answer journal activation, knowledge synthesis, feature LLD/microtasks, registry lifecycle or sprint close.',
 validation=dict(full_ci_seconds=788.1,core_unit=357,model_unit=25,model_client=22,interview=45,code_loop=18,question_contract=10,catalogue=6,context=3,planning=13,worker_unit=19,worker_engine=5,vitest=61,browser_performance=232,linux_selected=500,linux_inputs=341,linux_network='none'),
 native=dict(executable=smoke['application'],bytes=app.stat().st_size,sha256=smoke['application_sha256'],worker_sha256=smoke['executable_sha256'],signing='local ad-hoc; strict deep verification; exact embedded worker used for PDF/DOCX'),
 accepted_qwen_helpers=6,sources=rows,evidence=evidence)
with (OUT/'manifest.json').open('x') as p:json.dump(manifest,p,indent=2);p.write('\n')
print(json.dumps(dict(sources=len(rows),evidence=len(evidence),linux_tests=count,app_sha256=smoke['application_sha256'],archive_sha256=sha((OUT/'sources.tar.gz').read_bytes()))))
