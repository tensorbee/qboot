"""Attach validation to the already frozen source archive once."""
from pathlib import Path
import datetime
import hashlib
import json
import re
import shutil
import tarfile

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
if (OUT / 'manifest.json').exists():
    raise SystemExit('checkpoint already captured; preserve it')


def sha(data):
    return hashlib.sha256(data).hexdigest()


rows = json.loads((OUT / 'sources.json').read_text())
for row in rows:
    if sha((ROOT / row['path']).read_bytes()) != row['sha256']:
        raise SystemExit(f"source changed: {row['path']}")
with tarfile.open(OUT / 'sources.tar.gz') as archive:
    archived = {m.name: sha(archive.extractfile(m).read()) for m in archive.getmembers()}
if archived != {r['path']: r['sha256'] for r in rows}:
    raise SystemExit('frozen source archive differs')
ci = Path('/tmp/qboot-m11-generation-ci.log').read_text()
passed = re.search(r'== ci passed in ([0-9.]+)s ==', ci)
if not passed or 'test result: ok. 339 passed;' not in ci:
    raise SystemExit('full CI has not passed')
linux = Path('/tmp/qboot-m11-generation-linux.log').read_text()
checks = sum(map(int, re.findall(r'test result: ok\. (\d+) passed;', linux)))
match = json.loads(Path('/tmp/qboot-m11-generation-linux-match.json').read_text())
if checks != 401 or 'FAILED' in linux or 'error:' in linux or match != dict(checked=326, mismatches=[]):
    raise SystemExit('Linux validation is incomplete')
smoke = json.loads(Path('/tmp/qboot-m11-generation-release-smoke.json').read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256']:
    raise SystemExit('native executable changed')
logs = {
    'ci.log': 'generation-ci.log', 'linux.log': 'generation-linux.log',
    'linux-match.json': 'generation-linux-match.json', 'linux-inputs.json': 'generation-linux-inputs.json',
    'bindings.log': 'generation-bindings-approved.log', 'failures/bindings-sandbox.log': 'generation-bindings.log',
    'clippy.log': 'generation-final-clippy.log', 'generation-tests.log': 'generation-final-focused.log',
    'native-build.log': 'generation-native.log', 'native-adhoc.log': 'generation-adhoc.log',
    'native-signature.log': 'generation-signature.log', 'embedded-release-smoke.json': 'generation-release-smoke.json',
    'failures/pair-runtime-red.log': 'question-pair-red.log',
    'failures/fragment-runtime-red.log': 'fragment-parent-red.log',
    'failures/store-runtime-red.log': 'question-pair-store-red.log',
    'failures/budget-mutation-red.log': 'question-pair-budget-mutation-red.log',
    'failures/partial-read-red.log': 'question-pair-failed-read-red.log',
    'partial-read-green.log': 'question-pair-failed-read-green.log',
}
for target, suffix in logs.items():
    source = Path('/tmp') / ('qboot-m11-' + suffix)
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
    scope='Question/context pair data and immutable object retention only. Parent-authored fragment and read-budget repair; not a seventh accepted Qwen helper. No generation authority, typed activation or answer projection.',
    validation=dict(full_ci_seconds=float(passed[1]), core_unit=339, interview=41, worker_unit=19,
                    vitest=42, browser_and_performance=212, linux_selected=401, linux_inputs=326, linux_network='none'),
    native=dict(executable=smoke['application'], bytes=app.stat().st_size, sha256=smoke['application_sha256'],
                worker_sha256=smoke['executable_sha256'], signing='local ad-hoc; strict deep verification'),
    sources=rows, evidence=evidence,
)
with (OUT / 'manifest.json').open('x') as file:
    json.dump(manifest, file, indent=2)
    file.write('\n')
print(json.dumps(dict(sources=len(rows), evidence=len(evidence), ci_seconds=float(passed[1]), linux_checks=checks)))
