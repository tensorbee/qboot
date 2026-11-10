"""Distinct current-source controls; no retries beyond each original call budget."""
from pathlib import Path
import subprocess,time,json
base=Path(__file__).resolve().parent;results=[]
for name in ['heading','proof','composed']:
 start=time.monotonic();print('start',name,flush=True)
 code=subprocess.call(['python3',str(base/('run-live-'+name+'-control.py'))])
 results.append({'case':name,'exit':code,'elapsed_s':time.monotonic()-start});(base/'native-supervision.json').write_text(json.dumps(results,indent=2)+'\n')
 assert code==0,results[-1]
 print('finished',name,flush=True)
