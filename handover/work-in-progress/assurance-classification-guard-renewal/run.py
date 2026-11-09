"""Never run while a model trial, other build, test or source mutation is active."""
from pathlib import Path
import os,subprocess,sys
out=Path(__file__).resolve().parent;root=out.parents[2]
for child in ['logical','proposal','packet','classification']:
 with (out/(child+'-supervisor.log')).open('xb') as log:
  code=subprocess.run([sys.executable,str(out/child/'prove.py')],cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT).returncode
 print(child,code,flush=True)
 if code:raise SystemExit(code)
