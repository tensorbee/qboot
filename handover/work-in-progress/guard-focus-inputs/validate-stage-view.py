"""Validate classification-only projection without weakening legacy assurance."""
import os,subprocess,time,json
from pathlib import Path
p=Path(__file__).resolve().parent;root=p.parents[2];env=dict(os.environ,RUSTUP_TOOLCHAIN='stable')
checks=[('assurance-regressions-3.log',['cargo','test','-p','qboot-core','--test','feature_assurance_proposals']),('explicit-classification-view.log',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface','--','--exact']),('guard-call-budget-stage-view.log',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','guard_budget::one_guard_keeps_complete_classification_inputs_within_each_request_limit','--','--exact']),('metadata-controls-2.log',['cargo','test','-p','qboot-core','--lib','compact_metadata_controls']),('typecheck.log',['pnpm','-C','app','typecheck']),('ui-units.log',['pnpm','-C','app','test'])]
results=[]
for name,args in checks:
 start=time.monotonic()
 with (p/name).open('xb') as f:r=subprocess.run(args,cwd=root,env=env,stdout=f,stderr=subprocess.STDOUT)
 item=dict(log=name,exit=r.returncode,elapsed_s=time.monotonic()-start);results.append(item);print(json.dumps(item),flush=True)
 (p/'stage-view-validation-progress.json').write_text(json.dumps(results,indent=2)+'\n')
 if r.returncode:raise SystemExit(r.returncode)
