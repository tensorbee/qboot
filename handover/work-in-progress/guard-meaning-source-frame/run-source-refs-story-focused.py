"""Serial focused validation of a frozen source tree; no model trials or edits."""
from pathlib import Path
import hashlib,json,os,subprocess,time
root=Path(__file__).resolve().parents[3]
base=Path(__file__).resolve().parent
out=base/'source-refs-story-focused'
out.mkdir(exist_ok=False)
def files():
    names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard','--','Cargo.toml','Cargo.lock','crates','assets','spec'],cwd=root,text=True).splitlines()
    return {n:hashlib.sha256((root/n).read_bytes()).hexdigest() for n in sorted(names)}
def save(name,value):
    (out/name).write_text(json.dumps(value,indent=2)+'\n')
original=files();save('source-manifest.json',original)
checks=[
 ('source-corpus',['cargo','test','-p','qboot-core','--lib','source_view::']),
 ('reference-schema',['cargo','test','-p','qboot-model','--test','guard_meaning_refs']),
 ('legacy-assurance',['cargo','test','-p','qboot-core','--test','feature_assurance_proposals']),
 ('guard-integration',['cargo','test','-p','qboot-core','--test','feature_assurance_classifications','guard_']),
 ('strict-lint',['cargo','clippy','-p','qboot-core','-p','qboot-model','--all-targets','--','-D','warnings']),
]
results=[]
try:
 for name,cmd in checks:
    assert files()==original,'Source changed before '+name
    started=time.monotonic()
    with (out/(name+'.log')).open('xb') as log:
        code=subprocess.call(cmd,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT)
    results.append({'check':name,'command':cmd,'exit':code,'elapsed_s':time.monotonic()-started})
    save('results.json',results)
    print(name,code,flush=True)
    assert code==0,name
finally:
 save('source-verification.json',{'allMatch':files()==original,'inputs':len(original)})
