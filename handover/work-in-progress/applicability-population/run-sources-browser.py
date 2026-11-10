from pathlib import Path
import subprocess,time,os,signal,json,hashlib,sys
b=Path(__file__).resolve().parent
assert len(sys.argv)==2
phase=sys.argv[1];assert phase in {'renewed','final','confirmation'}
start=time.monotonic();argv=['pnpm','-C','app','e2e','sources.spec.ts','--project=webkit'];active=None
names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],text=True).splitlines();before=[{'path':n,'sha256':hashlib.sha256(Path(n).read_bytes()).hexdigest()} for n in sorted(names) if not n.startswith('handover/') and Path(n).is_file()]
with (b/f'sources-browser-{phase}-source-manifest.json').open('x') as f:json.dump(before,f,indent=2);f.write('\n')
try:
 with (b/f'sources-browser-{phase}.log').open('xb') as f:
  active=subprocess.Popen(argv,env=dict(os.environ,CI='1'),stdout=f,stderr=subprocess.STDOUT,start_new_session=True);code=active.wait(timeout=600)
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 after=[{'path':r['path'],'sha256':hashlib.sha256(Path(r['path']).read_bytes()).hexdigest()} for r in before];match=before==after
r={'command':argv,'exit':code,'elapsed_s':time.monotonic()-start,'source_inputs':len(before),'allMatch':match,'baseline_changed_during_run':False}
with (b/f'sources-browser-{phase}-result.json').open('x') as f:json.dump(r,f,indent=2);f.write('\n')
print(json.dumps(r));assert match
