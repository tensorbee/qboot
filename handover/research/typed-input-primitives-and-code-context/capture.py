"""Capture this checkpoint once; historical sources/evidence are immutable."""
from pathlib import Path
import datetime, gzip, hashlib, io, json, platform, re, shutil, tarfile

ROOT = Path(__file__).resolve().parents[3]
OUT = Path(__file__).parent
if (OUT / 'manifest.json').exists():
    raise SystemExit('checkpoint already captured; preserve it')

def sha(data):
    return hashlib.sha256(data).hexdigest()

def record(path):
    data = path.read_bytes()
    return dict(path=path.relative_to(ROOT).as_posix(), bytes=len(data), sha256=sha(data), mode=path.stat().st_mode & 0o777)

ci = Path('/tmp/qboot-m11-typed-final-ci.log').read_text()
passed = re.search(r'== ci passed in ([0-9.]+)s ==', ci)
if not passed or 'test result: ok. 321 passed;' not in ci:
    raise SystemExit('final full CI has not passed')
linux = Path('/tmp/qboot-m11-code-context-linux.log').read_text()
if 'error:' in linux or 'FAILED' in linux:
    raise SystemExit('Linux validation failed')
selected = sum(map(int, re.findall(r'test result: ok\. (\d+) passed;', linux)))
if selected != 342:
    raise SystemExit(f'expected 342 Linux checks, found {selected}')
match = json.loads(Path('/tmp/qboot-m11-typed-linux-match.json').read_text())
if match != dict(checked=322, mismatches=[]):
    raise SystemExit('Linux source match is incomplete')
smoke = json.loads(Path('/tmp/qboot-m11-typed-release-smoke.json').read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256']:
    raise SystemExit('native executable differs from its verified smoke report')

logs = {
    'ci-verified.log': 'qboot-m11-typed-final-ci.log',
    'linux-verified.log': 'qboot-m11-code-context-linux.log',
    'linux-source-match.json': 'qboot-m11-typed-linux-match.json',
    'linux-source-inputs.json': 'qboot-m11-typed-linux-files.json',
    'bindings-verified.log': 'qboot-m11-code-context-final-bindings.log',
    'native-build.log': 'qboot-m11-typed-native.log',
    'native-adhoc.log': 'qboot-m11-typed-adhoc.log',
    'native-signature.log': 'qboot-m11-typed-signature.log',
    'embedded-release-smoke.json': 'qboot-m11-typed-release-smoke.json',
    'configuration-focused.log': 'qboot-m11-config-final-green.log',
    'syntax-focused.log': 'qboot-m11-syntax-final-green.log',
    'code-context-focused.log': 'qboot-m11-code-context-focused.log',
    'typed-bindings-evidence.log': 'qboot-m11-typed-binding-evidence-green.log',
    'typed-journal-focused.log': 'qboot-m11-typed-final-focused.log',
    'failures/bindings-red.log': 'qboot-m11-typed-binding-red.log',
    'failures/journal-red.log': 'qboot-m11-typed-journal-red.log',
    'failures/budget-red.log': 'qboot-m11-typed-budget-red.log',
    'failures/repeated-receipt-length-mutation-red.log': 'qboot-m11-typed-repeat-length-mutation-red.log',
    'failures/prototype-plan-red.log': 'qboot-m11-prototype-plan-red.log',
    'failures/parser-stack-red.log': 'qboot-m11-assignment-syntax-red.log',
    'failures/configuration-context-red.log': 'qboot-m11-config-context-red.log',
    'failures/configuration-witness-mutation-red.log': 'qboot-m11-config-witness-mutation-red.log',
    'failures/linux-clock-precondition.log': 'qboot-m11-code-context-linux-before-clock-fix.log',
    'failures/ci-interrupted-source-edit.log': 'qboot-m11-code-context-ci-interrupted-source-edit.log',
}
for target, source in logs.items():
    destination = OUT / target
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists():
        raise SystemExit(f'evidence already exists: {target}')
    shutil.copy2(Path('/tmp') / source, destination)

# Preserve the exact earlier census test whose clock assumption failed. All
# other Linux source inputs must match the final snapshot, making the delta clear.
before = json.loads(Path('/tmp/qboot-m11-typed-linux-before-clock-files.json').read_text())
after = json.loads(Path('/tmp/qboot-m11-typed-linux-files.json').read_text())
old = {r['path']: r['sha256'] for r in before}
new = {r['path']: r['sha256'] for r in after}
census = 'crates/qboot-core/src/engine/watch/census.rs'
if {p for p in old.keys() | new.keys() if old.get(p) != new.get(p)} != {census}:
    raise SystemExit('unexpected before/after Linux source delta')
with tarfile.open('/tmp/qboot-m11-typed-linux-before-clock-current.tar') as archive:
    data = archive.extractfile(census).read()
if sha(data) != old[census]:
    raise SystemExit('earlier census bytes differ')
(OUT / 'failures/census-before-clock-fix.rs').write_bytes(data)
shutil.copy2('/tmp/qboot-m11-typed-linux-before-clock-files.json', OUT / 'failures/linux-before-clock-inputs.json')

ignored = {'node_modules', 'target', 'dist', 'dist-e2e', 'test-results', 'playwright-report', '.extract-worker', '__pycache__'}
paths = []
for folder in ['.cargo', 'app', 'assets', 'crates', 'spec', 'tools', 'xtask']:
    paths.extend(p for p in (ROOT / folder).rglob('*') if p.is_file() and not any(part in ignored for part in p.relative_to(ROOT).parts) and p.name != '.DS_Store')
paths.extend(ROOT / name for name in ['.dockerignore', '.gitignore', 'CLAUDE.md', 'README.md', 'Cargo.toml', 'Cargo.lock', 'clippy.toml', 'rustfmt.toml', 'package.json', 'pnpm-lock.yaml', 'pnpm-workspace.yaml'])
paths = sorted(set(paths))
if any(p.is_symlink() for p in paths):
    raise SystemExit('linked source input cannot be archived')
sources = [record(p) for p in paths]
source_map = {r['path']: r['sha256'] for r in sources}
if any(source_map.get(r['path']) != r['sha256'] for r in after):
    raise SystemExit('Linux inputs differ from final host sources')
with (OUT / 'sources.tar.gz').open('xb') as file, gzip.GzipFile(fileobj=file, mode='wb', mtime=0) as compressed, tarfile.open(fileobj=compressed, mode='w|') as archive:
    for path, row in zip(paths, sources):
        data = path.read_bytes()
        if sha(data) != row['sha256']:
            raise SystemExit('source changed during capture')
        entry = tarfile.TarInfo(row['path'])
        entry.size, entry.mode, entry.mtime = len(data), row['mode'], 0
        archive.addfile(entry, io.BytesIO(data))
evidence = [record(p) for p in sorted(OUT.rglob('*')) if p.is_file() and p.name != 'manifest.json']
manifest = dict(
    version=1, captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(), host=platform.platform(),
    scope='Typed input binding/information-journal primitives, fifth reviewed Qwen helper, bounded Rust plan syntax admission and pinned code configuration context. No typed activation/answer projection/proposal/UI completion.',
    validation=dict(full_ci=dict(exit=0, seconds=float(passed[1]), core_unit=321, interview=39, worker=19, vitest=42, browser_and_performance=212), linux=dict(exit=0, selected=342, network='none', source_match=match)),
    native=dict(executable=smoke['application'], bytes=app.stat().st_size, sha256=smoke['application_sha256'], worker_sha256=smoke['executable_sha256'], payload_manifest=smoke['prepared_manifest'], signing='local ad-hoc; strict deep verification', smoke='exact embedded worker executed real PDF/DOCX fixtures; no GUI interaction claim'),
    sources=sources, evidence=evidence,
)
with (OUT / 'manifest.json').open('x') as file:
    json.dump(manifest, file, indent=2)
    file.write('\n')
with tarfile.open(OUT / 'sources.tar.gz', 'r:gz') as archive:
    archived = {m.name: sha(archive.extractfile(m).read()) for m in archive.getmembers()}
if archived != source_map:
    raise SystemExit('source archive mismatch')
for row in sources + evidence:
    if sha((ROOT / row['path']).read_bytes()) != row['sha256']:
        raise SystemExit('captured file changed')
print(json.dumps(dict(sources=len(sources), evidence=len(evidence), linux_checks=342, ci_seconds=float(passed[1]))))
