"""Freeze the integrated resolver and native revalidation checkpoint once."""
from pathlib import Path
import datetime,hashlib,json,re,shutil,tarfile
OUT=Path(__file__).resolve().parent
ROOT=OUT.parents[2]
TMP=Path('/tmp')
if (OUT/'manifest.json').exists(): raise SystemExit('checkpoint already captured; preserve it')
def sha(data): return hashlib.sha256(data).hexdigest()
rows=json.loads((TMP/'qboot-m11-plan-authority-final-sources.json').read_text())
for row in rows:
 if sha((ROOT/row['path']).read_bytes())!=row['sha256']: raise SystemExit('source changed: '+row['path'])
with tarfile.open(TMP/'qboot-m11-plan-authority-final-sources.tar.gz') as a:
 archived={m.name:sha(a.extractfile(m).read()) for m in a.getmembers()}
if archived!={r['path']:r['sha256'] for r in rows}: raise SystemExit('archive differs')
ci=(TMP/'qboot-m11-plan-authority-revalidated-ci.log').read_text()
if '== ci passed in 639.7s ==' not in ci or 'test result: ok. 357 passed;' not in ci or '232 passed' not in ci: raise SystemExit('full CI incomplete')
linux=(TMP/'qboot-m11-plan-authority-final-linux-verified.log').read_text()
checks=sum(map(int,re.findall(r'test result: ok\. (\d+) passed;',linux)))
match=json.loads((TMP/'qboot-m11-plan-authority-final-linux-match.json').read_text())
if checks!=429 or 'FAILED' in linux or 'error:' in linux or match!=dict(checked=335,mismatches=[]): raise SystemExit('Linux incomplete')
network=(TMP/'qboot-m11-plan-authority-final-linux-network.txt').read_text()
if not network.startswith('"none" ') or '"IPAddress":""' not in network: raise SystemExit('network was not disabled')
smoke=json.loads((TMP/'qboot-m11-plan-authority-final-release-smoke.json').read_text())
app=ROOT/smoke['application']
if sha(app.read_bytes())!=smoke['application_sha256'] or len(smoke['jobs'])!=2: raise SystemExit('native smoke differs')
logs={
 'sources.json':'qboot-m11-plan-authority-final-sources.json',
 'sources.tar.gz':'qboot-m11-plan-authority-final-sources.tar.gz',
 'ci.log':'qboot-m11-plan-authority-revalidated-ci.log',
 'linux.log':'qboot-m11-plan-authority-final-linux-verified.log',
 'linux-inputs.json':'qboot-m11-plan-authority-final-linux-inputs.json',
 'linux-match.json':'qboot-m11-plan-authority-final-linux-match.json',
 'linux-network.txt':'qboot-m11-plan-authority-final-linux-network.txt',
 'native-build.log':'qboot-m11-plan-authority-native.log',
 'native-adhoc.log':'qboot-m11-plan-authority-adhoc.log',
 'native-signature.log':'qboot-m11-plan-authority-final-signature.log',
 'embedded-release-smoke.json':'qboot-m11-plan-authority-final-release-smoke.json',
 'fixture-semantic-diff.json':'qboot-m11-plan-authority-fixture-semantic-diff.json',
 'fixture-diff.patch':'qboot-m11-plan-authority-fixture-diff.patch',
 'fixture-before.ts':'qboot-m11-plan-authority-fixtures-before.ts',
 'source-visual-diff-census.json':'qboot-m11-plan-authority-source-visual-review.json',
 'source-browser.log':'qboot-m11-plan-authority-sources-browser.log',
 'bindings.log':'qboot-m11-plan-authority-bindings-final.log',
 'failures/initial-integration-ci.log':'qboot-m11-plan-authority-ci.log',
 'failures/initial-integration-sources.json':'qboot-m11-plan-authority-sources.json',
 'failures/initial-integration-sources.tar.gz':'qboot-m11-plan-authority-sources.tar.gz',
 'failures/linux-image-missing-cache.log':'qboot-m11-plan-authority-final-linux.log',
}
for target,name in logs.items():
 p=TMP/name;dest=OUT/target;dest.parent.mkdir(parents=True,exist_ok=True)
 if dest.exists() and dest.read_bytes()!=p.read_bytes(): raise SystemExit('partial proof differs: '+target)
 if not dest.exists(): shutil.copyfile(p,dest)
watch=Path('/private/tmp/qboot-m11-watch-observation-probe')
for name in ['head-mutation-compile.log','head-mutation-native.log','receipt-mutation-compile.log','receipt-mutation-native.log']:
 dest=OUT/'native-watch-revalidation'/name
 if dest.exists() and dest.read_bytes()!=(watch/name).read_bytes(): raise SystemExit('mutation proof differs')
 if not dest.exists(): shutil.copyfile(watch/name,dest)
for p in (TMP/'qboot-m11-plan-authority-source-baselines-before').glob('*.png'):
 dest=OUT/'source-baselines-before'/p.name;dest.parent.mkdir(exist_ok=True)
 if not dest.exists(): shutil.copyfile(p,dest)
 if dest.read_bytes()!=p.read_bytes(): raise SystemExit('visual proof differs')
evidence=[dict(path=p.relative_to(ROOT).as_posix(),bytes=p.stat().st_size,sha256=sha(p.read_bytes())) for p in sorted(OUT.rglob('*')) if p.is_file() and p.name!='manifest.json']
manifest=dict(version=1,captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
 scope='Private synchronous Sprint 0 approved-plan/task authority, exact state identity and test-only native extraction revalidation. No feature LLD/task generation, question-framing integration, typed-answer activation, registry lifecycle or sprint close. Original pilot untouched; six accepted Qwen helpers.',
 validation=dict(full_ci_seconds=639.7,core_unit=357,interview=41,code_loop=17,worker_unit=19,worker_engine=5,vitest=51,browser_and_performance=232,linux_selected=429,linux_inputs=335,linux_network='none'),
 native=dict(executable=smoke['application'],bytes=app.stat().st_size,sha256=smoke['application_sha256'],worker_sha256=smoke['executable_sha256'],signing='local ad-hoc; strict deep verification'),sources=rows,evidence=evidence)
with (OUT/'manifest.json').open('x') as p: json.dump(manifest,p,indent=2);p.write('\n')
print(json.dumps(dict(sources=len(rows),evidence=len(evidence),linux_checks=checks,app_sha256=smoke['application_sha256'],archive_sha256=sha((OUT/'sources.tar.gz').read_bytes()))))
