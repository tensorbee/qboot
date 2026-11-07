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

ci = Path('/tmp/qboot-m11-qwen6-final-ci.log').read_text()
passed = re.search(r'== ci passed in ([0-9.]+)s ==', ci)
if not passed or 'test result: ok. 327 passed;' not in ci:
    raise SystemExit('final full CI has not passed')
linux = Path('/tmp/qboot-m11-qwen6-linux.log').read_text()
if 'error:' in linux or 'FAILED' in linux:
    raise SystemExit('Linux validation failed')
selected = sum(map(int, re.findall(r'test result: ok\. (\d+) passed;', linux)))
if selected != 389:
    raise SystemExit(f'expected 389 Linux checks, found {selected}')
match = json.loads(Path('/tmp/qboot-m11-qwen6-linux-match.json').read_text())
if match != dict(checked=323, mismatches=[]):
    raise SystemExit('Linux source match is incomplete')
smoke = json.loads(Path('/tmp/qboot-m11-qwen6-release-smoke.json').read_text())
app = ROOT / smoke['application']
if sha(app.read_bytes()) != smoke['application_sha256']:
    raise SystemExit('native executable differs from its verified smoke report')

logs = {'ci-verified.log': 'qboot-m11-qwen6-final-ci.log', 'linux-verified.log': 'qboot-m11-qwen6-linux.log', 'linux-source-match.json': 'qboot-m11-qwen6-linux-match.json', 'linux-source-inputs.json': 'qboot-m11-qwen6-linux-inputs.json', 'bindings-verified.log': 'qboot-m11-qwen6-final-bindings.log', 'native-build.log': 'qboot-m11-qwen6-native.log', 'native-adhoc.log': 'qboot-m11-qwen6-adhoc.log', 'native-signature.log': 'qboot-m11-qwen6-signature.log', 'embedded-release-smoke.json': 'qboot-m11-qwen6-release-smoke.json', 'parent-oracles.log': 'qboot-m11-qwen6-parent-oracles-green.log', 'question-fingerprint.log': 'qboot-m11-question-fingerprint-green.log', 'answer-marker-parser.log': 'qboot-m11-answer-marker-green.log', 'answer-marker-engine.log': 'qboot-m11-answer-marker-engine-green.log', 'literal-facts.log': 'qboot-m11-literal-facts-green.log', 'failures/answer-marker-red.log': 'qboot-m11-answer-marker-red.log', 'failures/question-fingerprint-red.log': 'qboot-m11-question-fingerprint-red.log', 'failures/package-name-facts-red.log': 'qboot-m11-package-name-facts-red.log', 'failures/literal-facts-red.log': 'qboot-m11-literal-facts-red.log'}

for target, source in logs.items():
    destination = OUT / target
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.exists():
        if destination.read_bytes() != (Path('/tmp') / source).read_bytes():
            raise SystemExit(f'partial evidence differs: {target}')
        continue
    shutil.copy2(Path('/tmp') / source, destination)

# Link the independently reviewed exact Qwen function to its frozen run.
model_archive = ROOT / 'handover/research/local-qwen-dogfood/question-context-row-20261106.tar.gz'
if sha(model_archive.read_bytes()) != '3288e6ab324733d314e0e7617c6090c18ba7110a6f76e335e8275666c1f4c6e7':
    raise SystemExit('sixth Qwen archive differs')
with tarfile.open(model_archive, 'r:gz') as archive:
    members = [m for m in archive.getmembers() if m.isfile() and m.name.endswith('/project/src/lib.rs')]
    if len(members) != 1:
        raise SystemExit('accepted Qwen source is ambiguous')
    original = archive.extractfile(members[0]).read()
if sha(original) != '53e72ae34d4e136353d82544f8b4077b9da09dafd3d5ede295fc87f99ec56f86':
    raise SystemExit('accepted Qwen function differs')
live = (ROOT / 'crates/qboot-core/src/knowledge/input/row.rs').read_text()
function = live[live.index('pub fn question_context_from_row'):live.index('#[cfg(test)]')].strip() + '\n'
if function.encode() != original:
    raise SystemExit('integrated Qwen function was changed')
(OUT / 'qwen-integration.json').write_text(json.dumps(dict(archive=str(model_archive.relative_to(ROOT)), archive_sha256=sha(model_archive.read_bytes()), original_source_sha256=sha(original), function_text_unchanged=True, adaptation='module-local use crate as qboot_core; oracle imports and formatting only', measured_run_calls=9, max_measured_input_tokens=3022, original_pilot='untouched; remains stopped', scope='pure semantic adapter used in actual snapshots; no typed activation or canonical authority'), indent=2) + '\n')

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
after = json.loads(Path('/tmp/qboot-m11-qwen6-linux-inputs.json').read_text())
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
    scope='Sixth reviewed Qwen helper in real question snapshots, safe answer marker publication, declared package/lib names and literal mandatory code facts. Typed submission/generation receipts/proposals/microtask workflow remain incomplete.',
    validation=dict(full_ci=dict(exit=0, seconds=float(passed[1]), core_unit=327, interview=41, worker=19, vitest=42, browser_and_performance=212), linux=dict(exit=0, selected=389, network='none', source_match=match)),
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
print(json.dumps(dict(sources=len(sources), evidence=len(evidence), linux_checks=389, ci_seconds=float(passed[1]))))
