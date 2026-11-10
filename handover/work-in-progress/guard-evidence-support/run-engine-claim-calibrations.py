"""Two distinct fixed-source actual-Qwen support controls; preserve inconvenient judgments."""
from pathlib import Path
import subprocess,json,time
base=Path(__file__).resolve().parent;results=[]
for case in ['heading-control','direct-control']:
 print('start',case,flush=True);start=time.monotonic()
 code=subprocess.call(['python3',str(base/('run-live-engine-claim-'+case+'.py'))])
 results.append({'case':case,'exit':code,'elapsed_s':time.monotonic()-start})
 (base/'engine-claim-calibration-supervision.json').write_text(json.dumps(results,indent=2)+'\n')
 assert code==0,case
 print('finished',case,flush=True)
