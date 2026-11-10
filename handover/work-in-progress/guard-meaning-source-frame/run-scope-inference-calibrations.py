"""Three distinct fixed-source calibrations; no failed-case resampling or source edits."""
from pathlib import Path
import subprocess,json,time
base=Path(__file__).resolve().parent
results=[]
for case in ['proof-control','status-contrast','positive-control']:
    print('start',case,flush=True)
    start=time.monotonic()
    code=subprocess.call(['python3',str(base/('run-live-scope-inference-'+case+'.py'))])
    results.append({'case':case,'exit':code,'elapsed_s':time.monotonic()-start})
    (base/'scope-inference-calibration-supervision.json').write_text(json.dumps(results,indent=2)+'\n')
    assert code==0,case
    print('finished',case,flush=True)
