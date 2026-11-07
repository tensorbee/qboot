"""Freeze the verified checkpoint once; do not overwrite historical evidence."""
from pathlib import Path
import datetime, gzip, hashlib, io, json, platform, re, shutil, tarfile
ROOT=Path(__file__).resolve().parents[3]
OUT=Path(__file__).parent
if (OUT/'manifest.json').exists():
    raise SystemExit('checkpoint already captured; preserve it')

def digest(data):return hashlib.sha256(data).hexdigest()
def record(path):
    data=path.read_bytes()
    return dict(path=path.relative_to(ROOT).as_posix(),bytes=len(data),sha256=digest(data),mode=path.stat().st_mode&0o777)

ci=Path('/tmp/qboot-m11-binary-ci-acceptance.log').read_text()
passed=re.search(r'== ci passed in ([0-9.]+)s ==',ci)
if not passed:raise SystemExit('full CI has not passed')
linux=Path('/tmp/qboot-m11-binary-linux-acceptance.log').read_text()
if 'error:' in linux or 'FAILED' in linux:raise SystemExit('Linux verification failed')
selected=sum(map(int,re.findall(r'test result: ok\. (\d+) passed;',linux)))
smoke=json.loads(Path('/tmp/qboot-m11-binary-release-verified.json').read_text())
app=ROOT/smoke['application']
if digest(app.read_bytes())!=smoke['application_sha256']:raise SystemExit('native artifact differs from its smoke report')
for name,path in {
    'ci-verified.log':'qboot-m11-binary-ci-acceptance.log',
    'linux-verified.log':'qboot-m11-binary-linux-acceptance.log',
    'native-build.log':'qboot-m11-binary-native-verified.log',
    'native-adhoc.log':'qboot-m11-binary-adhoc-verified.log',
    'native-signature.log':'qboot-m11-binary-signature-verified.log',
    'embedded-release-smoke.json':'qboot-m11-binary-release-verified.json',
}.items():shutil.copy2(Path('/tmp')/path,OUT/name)
ignored={'node_modules','target','dist','dist-e2e','test-results','playwright-report','.extract-worker','__pycache__'}
paths=[]
for folder in ['.cargo','app','assets','crates','spec','tools','xtask']:
    paths.extend(p for p in (ROOT/folder).rglob('*') if p.is_file() and not any(part in ignored for part in p.relative_to(ROOT).parts) and p.name!='.DS_Store')
paths.extend(ROOT/name for name in ['.dockerignore','.gitignore','CLAUDE.md','README.md','Cargo.toml','Cargo.lock','clippy.toml','rustfmt.toml','package.json','pnpm-lock.yaml','pnpm-workspace.yaml'])
paths=sorted(set(paths))
if any(path.is_symlink() for path in paths):raise RuntimeError('linked source input is not archived')
sources=[record(path) for path in paths]
archive=OUT/'sources.tar.gz'
with archive.open('xb') as file, gzip.GzipFile(fileobj=file,mode='wb',mtime=0) as compressed, tarfile.open(fileobj=compressed,mode='w|') as tar:
    for path,source in zip(paths,sources):
        data=path.read_bytes()
        if digest(data)!=source['sha256']:raise RuntimeError('source changed during capture')
        info=tarfile.TarInfo(source['path']);info.size=len(data);info.mode=source['mode'];info.mtime=0
        tar.addfile(info,io.BytesIO(data))
evidence=[record(path) for path in sorted(OUT.rglob('*')) if path.is_file() and path.name!='manifest.json']
manifest=dict(version=1,captured_at=datetime.datetime.now(datetime.timezone.utc).isoformat(),host=platform.platform(),
    scope='Binary source evidence, bounded PDF/DOCX worker, embedded app payload, Engine publication and deterministic editor-repair race fix; M11 remains incomplete',
    validation=dict(full_ci=dict(exit=0,seconds=float(passed[1]),core_unit=295,interview=39,worker=19,vitest=42,browser_and_performance=212),linux=dict(exit=0,selected=selected,network='none',source_mount='read-only snapshot plus recorded current-source copies into the disposable container')),
    native=dict(executable=smoke['application'],bytes=app.stat().st_size,sha256=smoke['application_sha256'],worker_sha256=smoke['executable_sha256'],payload_manifest=smoke['prepared_manifest'],signing='local ad-hoc; strict deep verification',smoke='exact embedded payload executed on real PDF/DOCX fixtures; not a GUI interaction claim'),
    sources=sources,evidence=evidence)
with (OUT/'manifest.json').open('x') as file:json.dump(manifest,file,indent=2);file.write('\n')
with tarfile.open(archive,'r:gz') as tar:
    archived={member.name:digest(tar.extractfile(member).read()) for member in tar.getmembers()}
if archived!={source['path']:source['sha256'] for source in sources}:raise RuntimeError('frozen source archive mismatch')
for entry in sources+evidence:
    if digest((ROOT/entry['path']).read_bytes())!=entry['sha256']:raise RuntimeError('captured file changed')
print(json.dumps(dict(sources=len(sources),evidence=len(evidence),linux_checks=selected,ci_seconds=float(passed[1]))))
