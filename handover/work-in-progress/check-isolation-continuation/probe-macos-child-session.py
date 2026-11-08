"""Owned sentinels and loopback listeners only; no outside personal data/services."""
from pathlib import Path
import hashlib,json,os,socket,subprocess,sys,tempfile,threading
out=Path(__file__).resolve().parent;python=Path(sys.executable).resolve();parts=python.parts;runtime=Path(*parts[:parts.index('Cellar')+3]);q=lambda p:json.dumps(str(p))
with tempfile.TemporaryDirectory(prefix='qboot-isolation-escapes-',dir='/private/tmp') as name:
 root=Path(name);work=root/'copy';work.mkdir();outside=root/'sentinel';outside.write_text('owned-private-sentinel')
 listeners=[];accepted=[]
 for label in ['approved','unlisted']:
  s=socket.socket();s.bind(('127.0.0.1',0));s.listen();s.settimeout(3);listeners.append(s)
 def serve(s,label):
  try:
   conn,_=s.accept();accepted.append(label);conn.sendall(label.encode());conn.close()
  except TimeoutError:pass
 threads=[threading.Thread(target=serve,args=(s,label)) for s,label in zip(listeners,['approved','unlisted'])]
 for t in threads:t.start()
 approved,unlisted=[s.getsockname()[1] for s in listeners]
 profile='\n'.join(['(version 1)','(deny default)','(allow process-fork)',f'(allow process-exec (subpath {q(runtime)}))','(allow sysctl-read (sysctl-name "hw.optional.arm64") (sysctl-name "hw.pagesize") (sysctl-name "hw.ncpu") (sysctl-name "kern.osrelease") (sysctl-name "kern.osversion"))','(allow file-read-metadata '+ ' '.join('(literal '+q(p)+')' for p in sorted(set(work.parents)|set(python.parents))) + ')','(allow file-read-data (literal "/"))',f'(allow file-read* file-map-executable (subpath "/System/Library") (subpath "/usr/lib") (subpath {q(runtime)}))',f'(allow file-read* file-write* (subpath {q(work)}))','(allow file-read* (literal "/dev/null") (literal "/dev/urandom") (literal "/private/etc/localtime") (subpath "/usr/share/locale") (subpath "/private/var/db/timezone"))',f'(allow network-outbound (remote tcp "localhost:{approved}"))'])
 code='''import json,os,pathlib,socket,subprocess,sys
outside=pathlib.Path(sys.argv[1]);r={}
try:r['inherited_fd']=os.read(int(sys.argv[2]),64).decode()
except OSError as e:r['inherited_fd']='denied:'+str(e.errno)
try:os.link(outside,'alias');r['hardlink']='created';r['hardlink_read']=pathlib.Path('alias').read_text()
except OSError as e:r['hardlink']='denied:'+str(e.errno)
try:pathlib.Path('symlink').symlink_to(outside);r['symlink_read']=pathlib.Path('symlink').read_text()
except OSError as e:r['symlink_read']='denied:'+str(e.errno)
for label,port in [('approved',int(sys.argv[3])),('unlisted',int(sys.argv[4]))]:
 s=socket.socket();s.settimeout(.3)
 try:s.connect(('127.0.0.1',port));r[label]=s.recv(64).decode()
 except OSError as e:r[label]='denied:'+str(e.errno)
 s.close()
child=subprocess.run([sys.executable,'-I','-S','-c','import os;print(os.setsid())',str(outside)],capture_output=True)
r['child_exit']=child.returncode;r['child_stdout']=child.stdout.decode();r['child_stderr']=child.stderr.decode()
print(json.dumps(r))
'''
 fd=os.open(outside,os.O_RDONLY)
 try:r=subprocess.run(['/usr/bin/sandbox-exec','-p',profile,str(python),'-I','-S','-c',code,str(outside),str(fd),str(approved),str(unlisted)],cwd=work,env={'PATH':str(python.parent),'HOME':str(work),'TMPDIR':str(work),'LANG':'C.UTF-8','PYTHONDONTWRITEBYTECODE':'1'},capture_output=True,pass_fds=[fd],timeout=8)
 finally:os.close(fd)
 for t in threads:t.join()
 for s in listeners:s.close()
 report=dict(scope='Owned-file/loopback native adversarial experiment only',profile=profile,exit=r.returncode,stdout=r.stdout.decode(errors='replace'),stderr=r.stderr.decode(errors='replace'),accepted_connections=accepted,outside_unchanged=outside.read_text()=='owned-private-sentinel')
 (out/'macos-child-session-probe.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report))
