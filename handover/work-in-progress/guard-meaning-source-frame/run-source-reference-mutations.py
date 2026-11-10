"""Actual-source fault probes. Run only when builds/model trials are idle."""
from pathlib import Path
import hashlib,json,os,subprocess,time
root=Path(__file__).resolve().parents[3]
out=Path(__file__).resolve().parent/'source-reference-mutations'
out.mkdir(exist_ok=False)
leaf=root/'crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/source_view/catalogue.rs'
meaning=root/'crates/qboot-core/src/review/applicability_meaning.rs'
scope=root/'crates/qboot-core/src/review/applicability_meaning/scope_compare.rs'
original={p:p.read_bytes() for p in [leaf,meaning,scope]}
unit=['cargo','test','-p','qboot-core','--lib']
engine=['cargo','test','-p','qboot-core','--test','feature_assurance_classifications']
checks=[
 ('scope-comparison',scope,'if proposed == assessed','if proposed != assessed',unit+['scope_compare::tests::all_nine_scope_pairs_have_explicit_rulings'],'all_nine_scope_pairs_have_explicit_rulings'),
 ('cross-file',leaf,'if selected.iter().any(|p| p.document != first.document)', 'if false && selected.iter().any(|p| p.document != first.document)',unit+['source_spans_refuse_unknown_reversed_cross_file_and_forged_identity'],'source_spans_refuse_unknown_reversed_cross_file_and_forged_identity'),
 ('literal-source',leaf,'let quote: String = selected.iter().map(|p| p.text.as_str()).collect();','let quote = String::from("forged evidence");',unit+['references_derive_exact_original_identity_and_literal_span'],'references_derive_exact_original_identity_and_literal_span'),
 ('derived-record',meaning,'source_evidence: config\n                .source_evidence\n                .as_ref()\n                .map(|resolve| resolve(response))\n                .transpose()\n                .map_err(refused)?,','source_evidence: None,',engine+['guard_meanings_use_exact_original_source_frames'],'guard_meanings_use_exact_original_source_frames_with_separate_versions'),
]
results=[]
def run(name,cmd):
    started=time.monotonic()
    with (out/(name+'.log')).open('xb') as log:
        code=subprocess.call(cmd,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable'),stdout=log,stderr=subprocess.STDOUT)
    return code,time.monotonic()-started,(out/(name+'.log')).read_text()
try:
 for name,path,old,new,cmd,test in checks:
    assert all(p.read_bytes()==b for p,b in original.items())
    text=original[path].decode();assert text.count(old)==1,(name,'wrong mutation target')
    mutated=text.replace(old,new).encode();path.write_bytes(mutated)
    try:
        code,elapsed,log=run(name,cmd)
        killed=code!=0 and test+' ... FAILED' in log and 'could not compile' not in log
        results.append({'name':name,'path':str(path.relative_to(root)),'original_sha256':hashlib.sha256(original[path]).hexdigest(),'mutation_sha256':hashlib.sha256(mutated).hexdigest(),'old':old,'new':new,'command':cmd,'exit':code,'elapsed_s':elapsed,'runtime_fault_killed':killed})
        assert killed,name
    finally:
        path.write_bytes(original[path]);assert path.read_bytes()==original[path]
    (out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
    print(name,'runtime fault killed',flush=True)
 for name,cmd in [('restored-source-corpus',unit+['source_view::']),('restored-engine-wire',engine+['guard_meanings_use_exact_original_source_frames'])]:
    code,elapsed,log=run(name,cmd)
    results.append({'name':name,'exit':code,'elapsed_s':elapsed});assert code==0,name
finally:
 for path,data in original.items():
    if path.read_bytes()!=data: path.write_bytes(data)
 (out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
 (out/'restoration.json').write_text(json.dumps({'allMatch':all(p.read_bytes()==b for p,b in original.items()),'files':{str(p.relative_to(root)):hashlib.sha256(b).hexdigest() for p,b in original.items()}},indent=2)+'\n')
