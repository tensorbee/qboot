"""Freeze the validated Sources UI and test-audit repair checkpoint once."""
from pathlib import Path
import datetime
import hashlib
import json
import re
import shutil
import tarfile

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
TMP = Path('/tmp')
PREFIX = 'qboot-m11-source-audit-'
if (OUT / 'manifest.json').exists():
    raise SystemExit('checkpoint already captured; preserve it')


def sha(data):
    return hashlib.sha256(data).hexdigest()


rows = json.loads((TMP / (PREFIX + 'sources.json')).read_text())
for row in rows:
    if sha((ROOT / row['path']).read_bytes()) != row['sha256']:
        raise SystemExit(f"source changed: {row['path']}")
with tarfile.open(TMP / (PREFIX + 'sources.tar.gz')) as archive:
    archived = {m.name: sha(archive.extractfile(m).read()) for m in archive.getmembers()}
if archived != {r['path']: r['sha256'] for r in rows}:
    raise SystemExit('frozen source archive differs')
ci = (TMP / (PREFIX + 'ci.log')).read_text()
passed = re.search(r'== ci passed in ([0-9.]+)s ==', ci)
if not passed or 'test result: ok. 350 passed;' not in ci or '232 passed' not in ci:
    raise SystemExit('full CI has not passed')
linux = (TMP / (PREFIX + 'linux.log')).read_text()
checks = sum(map(int, re.findall(r'test result: ok\. (\d+) passed;', linux)))
match = json.loads((TMP / (PREFIX + 'linux-match.json')).read_text())
if checks != 418 or 'FAILED' in linux or 'error:' in linux or match != dict(checked=334, mismatches=[]):
    raise SystemExit('Linux validation is incomplete')
smoke = json.loads((TMP / (PREFIX + 'release-smoke.json')).read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256']:
    raise SystemExit('native executable changed')
logs = {
    'sources.json': PREFIX + 'sources.json',
    'sources.tar.gz': PREFIX + 'sources.tar.gz',
    'ci.log': PREFIX + 'ci.log',
    'linux.log': PREFIX + 'linux.log',
    'linux-match.json': PREFIX + 'linux-match.json',
    'linux-inputs.json': PREFIX + 'linux-inputs.json',
    'native-build.log': PREFIX + 'native.log',
    'native-adhoc.log': PREFIX + 'adhoc.log',
    'native-signature.log': PREFIX + 'signature.log',
    'embedded-release-smoke.json': PREFIX + 'release-smoke.json',
    'code-loop.log': 'qboot-m11-source-audit-code-loop-final.log',
    'worker-engine.log': PREFIX + 'worker-barrier-green.log',
    'browser.log': PREFIX + 'browser-final.log',
    'source-browser.log': 'qboot-m11-source-browser-polished.log',
    'failures/ci-timing.log': PREFIX + 'ci-timing-failure.log',
    'failures/ci-source-navigation.log': PREFIX + 'ci-source-nav-failure.log',
    'visual-diff-census.json': PREFIX + 'visual-diff-census.json',
    'synchronized-model-edit.log': PREFIX + 'synchronized-edit.log',
    'selection-mutations.json': PREFIX + 'selection-mutations.json',
    'failures/browser-heading-locator.log': 'qboot-m11-source-browser-first.log',
    'failures/binary-view-runtime-red.log': 'qboot-m11-binary-view-runtime-red.log',
    'failures/document-history-runtime-red.log': 'qboot-m11-document-history-runtime-red.log',
    'failures/parent-preview-runtime-red.log': 'qboot-m11-preview-parent-red.log',
    'failures/source-views-runtime-red.log': 'qboot-m11-source-views-runtime-red.log',
    'failures/managed-presence-runtime-red.log': 'qboot-m11-managed-source-presence-red.log',
    'failures/selected-head-mutation-red.log': PREFIX + 'isolated-head-mutation-red.log',
    'failures/selected-receipt-mutation-red.log': PREFIX + 'isolated-receipt-mutation-red.log',
    'failures/source-navigation-runtime-red.log': 'qboot-m11-source-navigation-red.log',
    'failures/fallback-cancel-runtime-red.log': 'qboot-m11-source-fallback-cancel-red.log',
    'failures/audit-blind-repair-runtime-red.log': 'qboot-m11-audit-blind-repair-runtime-red.log',
    'failures/audit-subject-runtime-red.log': 'qboot-m11-audit-subject-runtime-red.log',
    'failures/audit-first-call-publication-mutation-red.log': 'qboot-m11-audit-first-call-publication-mutation-red.log',
    'audit-first-call-green.log': 'qboot-m11-audit-first-call-green.log',
    'audit-subject-green.log': 'qboot-m11-audit-subject-green.log',
    'audit-blind-repair-green.log': 'qboot-m11-audit-blind-repair-green.log',
    'schema-green.log': 'qboot-m11-audit-schemas-green.log',
    'source-view-green.log': 'qboot-m11-source-managed-green.log',
    'ui-unit-green.log': PREFIX + 'ui-unit-settled.log',
}
for target, name in logs.items():
    source = TMP / name
    destination = OUT / target
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists() and destination.read_bytes() != source.read_bytes():
        raise SystemExit(f'partial evidence differs: {target}')
    if not destination.exists():
        shutil.copy2(source, destination)
evidence = [dict(path=p.relative_to(ROOT).as_posix(), bytes=p.stat().st_size, sha256=sha(p.read_bytes()))
            for p in sorted(OUT.rglob('*')) if p.is_file() and p.name != 'manifest.json']
manifest = dict(
    version=1, captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    scope='Sources metadata, retained history and bounded local extraction UI; strict test-auditor rulings and immutable subject binding. Parent-authored preview, not a seventh accepted Qwen helper. No typed-answer activation, knowledge proposals or feature microtask lifecycle.',
    validation=dict(full_ci_seconds=float(passed[1]), core_unit=350, interview=41, code_loop=17,
                    worker_unit=19, worker_engine=3, vitest=51, browser_and_performance=232,
                    linux_selected=418, linux_inputs=334, linux_network='none'),
    native=dict(executable=smoke['application'], bytes=app.stat().st_size, sha256=smoke['application_sha256'],
                worker_sha256=smoke['executable_sha256'], signing='local ad-hoc; strict deep verification'),
    sources=rows, evidence=evidence,
)
with (OUT / 'manifest.json').open('x') as file:
    json.dump(manifest, file, indent=2)
    file.write('\n')
print(json.dumps(dict(sources=len(rows), evidence=len(evidence), ci_seconds=float(passed[1]), linux_checks=checks)))
