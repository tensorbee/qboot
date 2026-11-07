"""Capture once after final prompt/context checks complete."""
from pathlib import Path
import datetime, hashlib, json, re, shutil, tarfile

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
TMP = Path('/tmp')
PREFIX = 'qboot-m11-template-parameter-'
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
if count != 518 or 'FAILED' in linux or 'error:' in linux or match != dict(checked=342, mismatches=[]):
    raise SystemExit('Linux incomplete')
if not network.startswith('"none" ') or '"IPAddress":""' not in network or '"exited"' not in network:
    raise SystemExit('Linux must be offline and stopped')
smoke = json.loads((TMP / (PREFIX + 'native-smoke.json')).read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256'] or len(smoke['jobs']) != 2:
    raise SystemExit('native smoke differs')
if 'valid on disk' not in (TMP / (PREFIX + 'native-signature.log')).read_text():
    raise SystemExit('native signature incomplete')
logs = {'sources.json': 'qboot-m11-template-parameter-sources.json', 'sources.tar.gz': 'qboot-m11-template-parameter-sources.tar.gz', 'ci.log': 'qboot-m11-template-parameter-ci.log', 'bindings.log': 'qboot-m11-template-parameter-bindings.log', 'linux.log': 'qboot-m11-template-parameter-linux.log', 'linux-inputs.json': 'qboot-m11-template-parameter-linux-inputs.json', 'linux-match.json': 'qboot-m11-template-parameter-linux-match.json', 'linux-network.txt': 'qboot-m11-template-parameter-linux-network-final.txt', 'native-build.log': 'qboot-m11-template-parameter-native.log', 'native-adhoc.log': 'qboot-m11-template-parameter-native-adhoc.log', 'native-signature.log': 'qboot-m11-template-parameter-native-signature.log', 'native-smoke.json': 'qboot-m11-template-parameter-native-smoke.json', 'integration-receipt.json': 'qboot-m11-template-parameter-integration.json', 'final-workflows.log': 'qboot-m11-template-parameter-final-reviewed-workflows.log', 'final-clippy.log': 'qboot-m11-template-parameter-final-reviewed-clippy.log', 'literal-path-all-roles.log': 'qboot-m11-literal-path-all-roles-green.log', 'earlier-broader.log': 'qboot-m11-template-parameter-broader-green.log', 'runtime-red/parameters.log': 'qboot-m11-template-parameter-runtime-red.log', 'runtime-red/custom-repair-project-type.log': 'qboot-m11-resumed-project-type-runtime-red.log', 'runtime-red/resume-author.log': 'qboot-m11-resume-author-parameter-runtime-red.log', 'runtime-red/literal-path.log': 'qboot-m11-code-path-template-corrected-runtime-red.log', 'runtime-red/custom-role-project-type.log': 'qboot-m11-role-project-type-runtime-red.log', 'runtime-red/unfinished-template.log': 'qboot-m11-unfinished-template-runtime-red.log', 'runtime-red/non-rust-inputs.log': 'qboot-m11-non-rust-mandatory-input-runtime-red.log', 'fixture-failures/extra-source.log': 'qboot-m11-code-path-template-runtime-red.log', 'fixture-failures/reviewer-sequence.log': 'qboot-m11-template-parameter-integrate-workflows.log', 'initial-browser.log': 'qboot-m11-template-parameter-browser-initial.log', 'browser-reviewed-baselines.log': 'qboot-m11-template-parameter-browser-reviewed-baselines.log'}
for destination, source in logs.items():
    dest = OUT / destination
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(TMP / source, dest)
for source, destination in [('visual-initial', 'visual-initial'), ('visual-before', 'visual-before'), ('visual-final', 'visual-final')]:
    shutil.copytree(TMP / (PREFIX + source), OUT / destination, dirs_exist_ok=True)
shutil.copyfile(TMP / 'qboot-m11-question-linux-run.sh', OUT / 'linux-run.sh')
evidence = [dict(path=p.relative_to(ROOT).as_posix(), bytes=p.stat().st_size, sha256=sha(p.read_bytes()))
            for p in sorted(OUT.rglob('*')) if p.is_file() and p.name != 'manifest.json']
manifest = dict(version=1, captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),
    scope='Template-owned parameter admission, common project facts across initial/resumed author/reviewer/repair roles, literal code paths/auditor notes and mandatory code-review/repair inputs across languages. No decision-packet integration or new Qwen qualification.',
    validation=dict(full_ci_seconds=float(elapsed[1]), core_unit=367, vitest=61,
                    browser_performance=232, linux_selected=518, linux_inputs=342, linux_network='none'),
    native=dict(executable=smoke['application'], bytes=app.stat().st_size,
                sha256=smoke['application_sha256'], worker_sha256=smoke['executable_sha256'],
                signing='local ad-hoc; strict deep verification; embedded worker PDF/DOCX'),
    accepted_qwen_helpers=6, sources=rows, evidence=evidence)
with (OUT / 'manifest.json').open('x') as file:
    json.dump(manifest, file, indent=2)
    file.write('\n')
print(json.dumps(dict(sources=len(rows), evidence=len(evidence), ci_seconds=float(elapsed[1]),
                     archive_sha256=sha((OUT / 'sources.tar.gz').read_bytes()))))
