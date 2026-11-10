"""Source faults first; only restored sources proceed to wider checks."""
from pathlib import Path
import subprocess,json,time
base=Path(__file__).resolve().parent;rows=[]
for name in ['run-source-mutations.py','run-focused.py']:
 start=time.monotonic();code=subprocess.call(['python3',str(base/name)])
 rows.append({'script':name,'exit':code,'elapsed_s':time.monotonic()-start});(base/'validation-supervision.json').write_text(json.dumps(rows,indent=2)+'\n')
 assert code==0,rows[-1]
