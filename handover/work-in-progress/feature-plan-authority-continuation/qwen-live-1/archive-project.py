"""Preserve the synthetic live-run project, including private modes and raw calls."""
from pathlib import Path
import hashlib,json,tarfile
out=Path(__file__).resolve().parent
project=out/'project'
archive=out/'project-evidence.tar.gz'
assert not archive.exists()
files=sorted(p for p in project.rglob('*') if p.is_file())
assert files and not any(p.is_symlink() for p in project.rglob('*'))
rows=[dict(path=str(p.relative_to(project)),sha256=hashlib.sha256(p.read_bytes()).hexdigest(),bytes=p.stat().st_size,mode=p.stat().st_mode&0o777) for p in files]
with tarfile.open(archive,'w:gz') as tar:
    tar.add(project,arcname='project',recursive=True)
with tarfile.open(archive,'r:gz') as tar:
    members={m.name:m for m in tar.getmembers() if m.isfile()}
    assert set(members)=={'project/'+r['path'] for r in rows}
    for row in rows:
        member=members['project/'+row['path']]
        reader=tar.extractfile(member);assert reader is not None
        assert hashlib.sha256(reader.read()).hexdigest()==row['sha256'] and member.mode&0o777==row['mode']
report=dict(archive=archive.name,archive_sha256=hashlib.sha256(archive.read_bytes()).hexdigest(),archive_bytes=archive.stat().st_size,scope='Exact synthetic diagnostic project and raw model calls, retaining original private permissions. Inspection evidence only; no plan/code approval or whole-feature qualification.',files=rows,verified_all_file_bytes_and_modes=True,original_project_retained=True)
(out/'project-archive.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(dict(files=len(rows),archive_bytes=report['archive_bytes'],all_bytes_and_modes_match=True)))
