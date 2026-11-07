"""Capture once after all final publication-batch checks complete."""
from pathlib import Path
import datetime, hashlib, json, re, shutil, tarfile

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
TMP = Path('/tmp')
PREFIX = 'qboot-m11-publication-batch-'
if (OUT / 'manifest.json').exists():
    raise SystemExit('already captured; preserve this checkpoint')
def sha(data):
    return hashlib.sha256(data).hexdigest()
rows = json.loads((TMP / (PREFIX + 'sources.json')).read_text())
for row in rows:
    p = ROOT / row['path']
    if sha(p.read_bytes()) != row['sha256'] or p.stat().st_mode & 0o777 != row['mode']:
        raise SystemExit('source differs: ' + row['path'])
with tarfile.open(TMP / (PREFIX + 'sources.tar.gz')) as archive:
    actual = {m.name: sha(archive.extractfile(m).read()) for m in archive.getmembers()}
if actual != {r['path']: r['sha256'] for r in rows}:
    raise SystemExit('source archive differs')
ci = (TMP / (PREFIX + 'ci.log')).read_text()
elapsed = re.search(r'== ci passed in ([\d.]+)s ==', ci)
if not elapsed or '232 passed' not in ci or 'Tests  61 passed' not in ci:
    raise SystemExit('full CI incomplete')
linux = (TMP / (PREFIX + 'linux.log')).read_text()
count = sum(map(int, re.findall(r'test result: ok\. (\d+) passed;', linux)))
match = json.loads((TMP / (PREFIX + 'linux-match.json')).read_text())
network = (TMP / (PREFIX + 'linux-network-final.txt')).read_text()
if count != 510 or 'FAILED' in linux or 'error:' in linux or match != dict(checked=342, mismatches=[]):
    raise SystemExit('Linux incomplete')
if not network.startswith('"none" ') or '"IPAddress":""' not in network or '"exited"' not in network:
    raise SystemExit('Linux must be offline and stopped')
smoke = json.loads((TMP / (PREFIX + 'native-smoke.json')).read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256'] or len(smoke['jobs']) != 2:
    raise SystemExit('native smoke differs')
if 'valid on disk' not in (TMP / (PREFIX + 'native-signature.log')).read_text():
    raise SystemExit('native signature incomplete')
logs = {
    'sources.json': 'sources.json', 'sources.tar.gz': 'sources.tar.gz',
    'ci.log': 'ci.log', 'bindings.log': 'bindings.log',
    'linux.log': 'linux.log', 'linux-inputs.json': 'linux-inputs.json',
    'linux-match.json': 'linux-match.json', 'linux-network.txt': 'linux-network-final.txt',
    'native-build.log': 'native.log', 'native-adhoc.log': 'native-adhoc.log',
    'native-signature.log': 'native-signature.log', 'native-smoke.json': 'native-smoke.json',
    'integration-receipt.json': 'integration.json',
    'focused.log': 'final-focused-v2.log', 'clippy.log': 'final-clippy-v2.log',
    'earlier-core.log': 'final-core.log', 'earlier-workflows.log': 'final-workflows.log',
    'earlier-recovery.log': 'recovery-green.log',
    'wire-before.log': 'wire-before.log', 'wire-after.log': 'wire-after.log',
    'runtime-red/target.log': 'target-runtime-red.log',
    'runtime-red/late-target.log': 'late-target-corrected-runtime-red.log',
    'runtime-red/legacy-path.log': 'legacy-path-runtime-red.log',
    'setup-failures/admission.log': 'admission-first.log',
    'setup-failures/late-target.log': 'late-target-runtime-red.log',
    'incomplete-redundant-recovery.log': 'final-recovery.log',
    'initial-browser.log': 'browser-initial.log',
    'browser-reviewed-baselines.log': 'browser-reviewed-baselines.log',
}
for destination, source in logs.items():
    dest = OUT / destination
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(TMP / (PREFIX + source), dest)
for source, destination in [('visual-initial', 'visual-initial'), ('visual-before', 'visual-before'), ('visual-final', 'visual-final')]:
    shutil.copytree(TMP / (PREFIX + source), OUT / destination, dirs_exist_ok=True)
shutil.copyfile(TMP / 'qboot-m11-question-linux-run.sh', OUT / 'linux-run.sh')
evidence = [dict(path=p.relative_to(ROOT).as_posix(), bytes=p.stat().st_size, sha256=sha(p.read_bytes()))
            for p in sorted(OUT.rglob('*')) if p.is_file() and p.name != 'manifest.json']
manifest = dict(version=1, captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    scope='Shared admitted staged publication batches, caller-owned read quotas, guarded late target observations and preserved legacy wire/path/reconstruction behavior. No question-generation authority or typed-answer activation.',
    validation=dict(full_ci_seconds=float(elapsed[1]), core_unit=367, vitest=61,
                    browser_performance=232, linux_selected=510, linux_inputs=342, linux_network='none'),
    native=dict(executable=smoke['application'], bytes=app.stat().st_size,
                sha256=smoke['application_sha256'], worker_sha256=smoke['executable_sha256'],
                signing='local ad-hoc; strict deep verification; embedded worker PDF/DOCX'),
    accepted_qwen_helpers=6, sources=rows, evidence=evidence)
with (OUT / 'manifest.json').open('x') as file:
    json.dump(manifest, file, indent=2)
    file.write('\n')
print(json.dumps(dict(sources=len(rows), evidence=len(evidence), ci_seconds=float(elapsed[1]),
                     archive_sha256=sha((OUT / 'sources.tar.gz').read_bytes()))))
