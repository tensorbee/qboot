from pathlib import Path
import hashlib,json,tarfile,stat,shutil
out=Path(__file__).resolve().parent
root=Path('/private/tmp/qboot-qwen-dev-20261108-exact/project-inventory')
evidence=root.with_extension if False else root.with_suffix('.evidence')
archive=out/'inventory-fixture.tar.gz'
assert not archive.exists()
items=[]
with tarfile.open(archive,'w:gz') as tar:
 for base,label in [(root,'project-inventory'),(evidence,'project-inventory.evidence')]:
  for p in sorted(base.rglob('*')):
   if any(part in ['target','node_modules'] for part in p.relative_to(base).parts): continue
   assert not p.is_symlink(),str(p)
   if p.is_file():
    data=p.read_bytes();name=f'{label}/{p.relative_to(base).as_posix()}'
    items.append({'path':name,'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data),'mode':stat.S_IMODE(p.stat().st_mode)})
    tar.add(p,arcname=name,recursive=False)
with tarfile.open(archive) as tar:
 assert len(tar.getmembers())==len(items)
 for item in items:
  member=tar.getmember(item['path']);data=tar.extractfile(member).read()
  assert hashlib.sha256(data).hexdigest()==item['sha256'] and member.mode==item['mode']
record={'fixture':'inventory-corrected development fixture; actual qboot Engine and Qwen calls','archiveSha256':hashlib.sha256(archive.read_bytes()).hexdigest(),'files':items,'status':'Actual reviewed plan proposed, deliberately not approved. Sprint 0 scaffold is not the requested reconstruction helper; no implementation reached.','independentOracleSha256':hashlib.sha256((root/'tests/acceptance.rs').read_bytes()).hexdigest(),'independentOracleMode':oct(stat.S_IMODE((root/'tests/acceptance.rs').stat().st_mode)),'directPrimitiveTrial':{'route':'Separate direct Ollama development probe; not qboot plan execution','attempts':2,'first':'compiler refusal','second':'7 independent tests pass, 2 fail with UTF-8 boundary panics; additional source-review size defect; stopped unaccepted','frontierReviewFeedbackIncluded':True,'productionContributionClaim':False},'acceptedHelperCount':6,'M11Complete':False}
cache=root/'target';removed=sum(p.stat().st_size for p in cache.rglob('*') if p.is_file() and not p.is_symlink())
if cache.exists():shutil.rmtree(cache)
record['cleanup']={'path':str(cache),'logicalFileBytesRemoved':removed,'physicalDiskReclaimMeasured':False}
(out/'helper-evidence.json').write_text(json.dumps(record,indent=2)+'\n')
print(json.dumps({k:v for k,v in record.items() if k!='files'}))
