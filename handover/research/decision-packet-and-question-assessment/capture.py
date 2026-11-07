"""Capture once, only after complete CI/native/offline checks pass."""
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
PREFIX = 'qboot-m11-decision-packet-integration-'

def sha(data):
    return hashlib.sha256(data).hexdigest()

def temp(name):
    return TMP / (PREFIX + name)

if (OUT / 'manifest.json').exists():
    raise SystemExit('already captured; preserve this checkpoint')
rows = json.loads(temp('sources.json').read_text())
for row in rows:
    p = ROOT / row['path']
    if sha(p.read_bytes()) != row['sha256'] or p.stat().st_mode & 0o777 != row['mode']:
        raise SystemExit('source differs: ' + row['path'])
with tarfile.open(temp('sources.tar.gz')) as archive:
    archived = {m.name: sha(archive.extractfile(m).read()) for m in archive.getmembers()}
if archived != {r['path']: r['sha256'] for r in rows}:
    raise SystemExit('source archive differs')
ci = temp('ci.log').read_text()
elapsed = re.search(r'== ci passed in ([\d.]+)s ==', ci)
if not elapsed or '232 passed' not in ci or 'Tests  61 passed' not in ci:
    raise SystemExit('full CI incomplete')
linux = temp('linux.log').read_text()
linux_count = sum(map(int, re.findall(r'test result: ok\. (\d+) passed;', linux)))
match = json.loads(temp('linux-match.json').read_text())
network = temp('linux-network-final.txt').read_text()
if linux_count != 543 or 'FAILED' in linux or 'error:' in linux or match != dict(checked=350, mismatches=[]):
    raise SystemExit('Linux incomplete')
if not network.startswith('"none" ') or '"IPAddress":""' not in network or '"exited"' not in network:
    raise SystemExit('Linux must be offline and stopped')
if json.loads(temp('initial-linux-inputs.json').read_text()) != json.loads(temp('linux-inputs.json').read_text()):
    raise SystemExit('tested Linux inputs changed')
smoke = json.loads(temp('native-smoke.json').read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256'] or len(smoke['jobs']) != 2:
    raise SystemExit('native smoke differs')
if 'valid on disk' not in temp('native-signature.log').read_text():
    raise SystemExit('native signature incomplete')

logs = [
    'sources.json', 'sources.tar.gz', 'ci.log', 'bindings.log',
    'typecheck-green.log', 'initial-ci-typecheck-failure.log',
    'initial-native-typecheck-failure.log', 'initial-sources.json',
    'initial-sources.tar.gz', 'linux.log', 'linux-inputs.json',
    'initial-linux-inputs.json', 'linux-match.json', 'linux-network-final.txt',
    'linux-run.sh', 'linux-startup-failure.txt', 'linux-startup-failure.log',
    'native.log', 'native-adhoc.log', 'native-signature.log', 'native-smoke.json',
    'browser-initial.log', 'browser-reviewed-baselines.log',
]
for name in logs:
    shutil.copyfile(temp(name), OUT / name)
for name in ['visual-initial', 'visual-before', 'visual-final']:
    shutil.copytree(temp(name), OUT / name)
extra = {
    'runtime-red/missing-assessment.log': 'qboot-m11-question-assessment-missing-runtime-red.log',
    'runtime-red/axis-substitution.log': 'qboot-m11-question-axis-binding-runtime-red.log',
    'runtime-red/unprepared-source.log': 'qboot-m11-unprepared-packet-slot-runtime-red.log',
    'focused-workflows.log': 'qboot-m11-integrated-question-workflow-green.log',
    'focused-clippy.log': 'qboot-m11-integrated-question-workflow-clippy.log',
    'assessment-unit.log': 'qboot-m11-question-axis-binding-unit-green.log',
}
for dest, source in extra.items():
    p = OUT / dest
    p.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(TMP / source, p)
baseline = {r['path']: r for r in json.loads((ROOT / 'handover/research/prompt-parameter-and-literal-context/sources.json').read_text())}
delta = [dict(path=r['path'], before=baseline.get(r['path'], {}).get('sha256'), after=r['sha256'])
         for r in rows if baseline.get(r['path'], {}).get('sha256') != r['sha256']]
(OUT / 'integration-receipt.json').write_text(json.dumps(delta, indent=2) + '\n')
qwen = []
for name in ['qwen-question-assessment-control', 'qwen-question-axis-controls', 'qwen-automatic-guarded-packet-gen001']:
    p = ROOT / 'handover/research' / name / 'manifest.json'
    qwen.append(dict(path=p.relative_to(ROOT).as_posix(), sha256=sha(p.read_bytes())))
(OUT / 'qwen-evidence.json').write_text(json.dumps(qwen, indent=2) + '\n')
evidence = [dict(path=p.relative_to(ROOT).as_posix(), bytes=p.stat().st_size, sha256=sha(p.read_bytes()))
            for p in sorted(OUT.rglob('*')) if p.is_file() and p.name != 'manifest.json']
manifest = dict(version=1, captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    scope='Opt-in default-off Vision decision packets, exact required contexts, canonical block references, complete bound question assessments and explicit unprepared-slot refusal. No semantic generalization, typed-answer activation, feature planning or new coding qualification.',
    validation=dict(full_ci_seconds=float(elapsed[1]), core_unit=375, vitest=61,
                    browser_performance=232, linux_selected=543, linux_inputs=350, linux_network='none'),
    native=dict(executable=smoke['application'], bytes=app.stat().st_size,
                sha256=smoke['application_sha256'], worker_sha256=smoke['executable_sha256'],
                signing='local ad-hoc; strict deep verification; embedded worker PDF/DOCX'),
    accepted_qwen_helpers=6, sources=rows, evidence=evidence)
with (OUT / 'manifest.json').open('x') as file:
    json.dump(manifest, file, indent=2)
    file.write('\n')
print(json.dumps(dict(sources=len(rows), evidence=len(evidence), ci_seconds=float(elapsed[1]),
                     archive_sha256=sha((OUT / 'sources.tar.gz').read_bytes()))))
