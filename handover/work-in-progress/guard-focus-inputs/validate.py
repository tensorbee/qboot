"""Serial focused validation; fail on first error and keep all raw logs."""
from pathlib import Path
import json,os,subprocess,time
out=Path(__file__).resolve().parent;root=out.parents[2]
env=dict(os.environ,RUSTUP_TOOLCHAIN='stable')
checks=[
 ('mutations.log',['python3',str(out/'guard-proofs/prove.py')]),
 ('bindings.log',['cargo','xtask','bindings']),
 ('fixture-audit.log',['python3',str(out/'audit-fixtures.py')]),
 ('strict-lint-2.log',['cargo','clippy','--workspace','--all-targets','--','-D','warnings']),
 ('classification-regressions.log',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications']),
 ('metadata-controls-2.log',['cargo','test','-p','qboot-core','--lib','compact_metadata_controls']),
 ('typecheck.log',['pnpm','-C','app','typecheck']),
 ('ui-units.log',['pnpm','-C','app','test']),
]
results=[]
for name,args in checks:
 started=time.monotonic()
 with (out/name).open('xb') as log: result=subprocess.run(args,cwd=root,env=env,stdout=log,stderr=subprocess.STDOUT)
 record={'log':name,'argv':args,'exit':result.returncode,'elapsed_s':time.monotonic()-started}
 results.append(record);print(json.dumps(record),flush=True)
 (out/'validation-progress.json').write_text(json.dumps(results,indent=2)+'\n')
 if result.returncode: raise SystemExit(result.returncode)
with (out/'validation-results.json').open('x') as f:json.dump(results,f,indent=2);f.write('\n')
