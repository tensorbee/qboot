"""Task-owned native boundary experiment; not application integration or release qualification."""
from pathlib import Path
import hashlib,json,os,subprocess,sys,tempfile
out=Path(__file__).resolve().parent
python=Path(sys.executable).resolve()
parts=python.parts;cellar=parts.index('Cellar');runtime=Path(*parts[:cellar+3])
with tempfile.TemporaryDirectory(prefix='qboot-isolation-probe-',dir='/private/tmp') as folder:
 root=Path(folder);work=root/'copy';work.mkdir();(work/'inside').write_text('inside');outside=root/'sentinel';outside.write_text('private-sentinel')
 quote=lambda p:json.dumps(str(p))
 profile='\n'.join(['(version 1)','(deny default)','(allow process-fork)',f'(allow process-exec (subpath {quote(runtime)}))','(allow sysctl-read)','(allow file-read-metadata)','(allow file-read-data (literal "/"))',f'(allow file-read* file-map-executable (subpath "/System") (subpath "/usr/lib") (subpath {quote(runtime)}))',f'(allow file-read* file-write* (subpath {quote(work)}))','(allow file-read* (literal "/dev/null") (literal "/dev/urandom") (literal "/private/etc/localtime") (subpath "/usr/share/locale") (subpath "/private/var/db/timezone"))'])
 code='''import json,pathlib,socket,sys
r={}
r['inside']=pathlib.Path('inside').read_text()
pathlib.Path('written').write_text('scratch')
try: pathlib.Path(sys.argv[1]).read_text();r['outside_read']='ALLOWED'
except PermissionError:r['outside_read']='denied'
try: pathlib.Path(sys.argv[1]).write_text('changed');r['outside_write']='ALLOWED'
except PermissionError:r['outside_write']='denied'
s=socket.socket();s.settimeout(.1)
try:s.connect(('127.0.0.1',9));r['unlisted_connect']='ALLOWED'
except PermissionError:r['unlisted_connect']='denied'
except OSError as e:r['unlisted_connect']='other:'+str(e)
print(json.dumps(r))
'''
 env={'PATH':str(python.parent),'HOME':str(work),'TMPDIR':str(work),'LANG':'C.UTF-8','PYTHONDONTWRITEBYTECODE':'1'}
 command=['/usr/bin/sandbox-exec','-p',profile,str(python),'-I','-S','-c',code,str(outside)]
 r=subprocess.run(command,cwd=work,env=env,capture_output=True,timeout=10)
 report=dict(scope='Owned-file/loopback macOS experiment only',backend='/usr/bin/sandbox-exec',runtime=str(runtime),profile=profile,profile_sha256=hashlib.sha256(profile.encode()).hexdigest(),exit=r.returncode,stdout=r.stdout.decode(errors='replace'),stderr=r.stderr.decode(errors='replace'),outside_unchanged=outside.read_text()=='private-sentinel',scratch_write=(work/'written').exists())
 (out/'macos-probe-root-lookup.json').write_text(json.dumps(report,indent=2)+'\n')
 print(json.dumps(report))
