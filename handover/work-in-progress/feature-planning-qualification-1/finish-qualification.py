"""Admit only complete current CI/native evidence; do not combine failed runs."""
from pathlib import Path
import hashlib,json,re,subprocess,sys
out=Path(__file__).resolve().parent;root=out.parents[2]
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
verified=json.loads(subprocess.check_output([sys.executable,str(out/'capture-final-inputs.py'),'--check'],cwd=root,text=True));assert verified['allMatch'] and verified['inputs'] > 812
log=(out/'full-ci.log').read_text();passed=re.search(r'== ci passed in ([0-9.]+)s ==',log);assert passed
core=re.findall(r'test result: ok\. 529 passed;.*?finished in ([0-9.]+)s',log);assert len(core)==2
ui=re.search(r'Tests\s+(\d+) passed',log);browser=re.search(r'\n\s+(\d+) passed \([^)]+\)\n== schemas ==',log)
p95=re.search(r'key-to-frame work p50 [0-9.]+ ms, p95 ([0-9.]+) ms',log);scroll=re.search(r'1000-row scroll ([0-9.]+) fps; at most (\d+) DOM rows',log)
assert ui and browser and p95 and scroll;assert int(ui[1])==61 and int(browser[1])==242
native_counts={}
for name,count in [('bootstrap',2),('guard_proofs',14),('isolation',7)]:
 blocks=re.findall(r'Running tests/'+name+r'\.rs[^\n]*\n(.*?)(?=\n\s+Running |\n\s+Doc-tests |\Z)',log,re.S)
 actual=[int(re.search(r'test result: ok\. (\d+) passed;',b)[1]) for b in blocks];assert actual==[count,count],(name,actual)
 native_counts[name]=actual
impl=root/'handover/work-in-progress';proofs={}
for folder,name,source in [('guard-records-continuation','registry-current-proof.json','crates/qboot-core/src/assurance.rs'),('guard-subject-expectations','protocol-current-proof.json','crates/qboot-core/src/assurance/protocol.rs'),('check-isolation-continuation','raw-current-proof.json','crates/qboot-core/src/runner/process.rs')]:
 p=json.loads((impl/folder/name).read_text());assert p['mutantExit']==101 and p['sourceRestoredExactly'] and sha(root/source)==p['sourceSha256'];proofs[folder+'/'+name]=p
for folder,name in [('check-isolation-continuation','native-guard-readonly-proofs.json'),('guard-subject-expectations','admission-refinement-proofs.json')]:
 items=json.loads((impl/folder/name).read_text())
 for p in items:assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256']
 proofs[folder+'/'+name]=items
p=json.loads((impl/'guard-records-continuation/audit-private-mode-proof.json').read_text());assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256'];proofs['audit-private-mode-proof.json']=p
p=json.loads((impl/'guard-subject-expectations/subject-comparison-proof.json').read_text());assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256'];proofs['subject-comparison-proof.json']=p
items=json.loads((impl/'assurance-proposals/packet-renewal/packet-guard-proofs.json').read_text());assert len(items)==3
for p in items:assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256']
proofs['renewed-packet-guard-proofs.json']=items
items=json.loads((impl/'logical-quote-evidence/proposal-guard-proofs.json').read_text());assert len(items)==7
for p in items:assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256']
proofs['proposal-guard-proofs.json']=items
p=json.loads((impl/'assurance-proposals/dispatch-bound-proof.json').read_text());assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256'];proofs['dispatch-bound-proof.json']=p
items=json.loads((impl/'feature-task-repairer/current-guard-proofs.json').read_text());assert len(items)==7
for p in items:assert p['mutant_exit']==101 and p['source_restored_exactly'] and sha(root/p['source'])==p['source_sha256']
proofs['task-and-logical-evidence-guard-proofs.json']=items
assert sum(len(v) if isinstance(v,list) else 1 for v in proofs.values())==27
fixtures=json.loads((out/'fixture-audit.json').read_text());assert fixtures['exports']==45 and sha(root/'app/src/ipc/fixtures.gen.ts')==fixtures['fixtureSha256']
pixels=json.loads((out/'source-baseline-pixel-audit.json').read_text());assert len(pixels['images'])>=10 and pixels.get('visual_review')
smoke=json.loads((out/'native-smoke.json').read_text());assert [(j['format'],j['units']) for j in smoke['jobs']]==[('pdf',2),('docx',3)] and smoke['temporary_worker_removed']
app=root/'target/release/bundle/macos/qboot.app/Contents/MacOS/qboot-app';assert sha(app)==smoke['application_sha256']
signature=(out/'native-sign-verify.log').read_text();assert 'valid on disk' in signature and 'satisfies its Designated Requirement' in signature
bundle=re.search(r'qboot.app \(([0-9.]+) MiB\)',(out/'native-build.log').read_text());assert bundle
common=dict(source_inputs=verified['inputs'],source_manifest='source-manifest-final.json',source_manifest_sha256=verified['manifestSha256'])
native=dict(**common,bundle_mib=float(bundle[1]),bundle_size_basis='Tauri report before local ad-hoc signing',application_sha256=sha(app),application_bytes=app.stat().st_size,signature='Local ad-hoc; strict verification passed',worker_sha256=smoke['executable_sha256'],real_jobs=['PDF: 2 pages','DOCX: 3 paragraphs'],excluded_claims=['Native GUI interaction','Notarization/distribution signing','Linux/Windows desktop or check backend qualification','Embedded/activated check launcher or feature execution'])
(out/'native-validation.json').write_text(json.dumps(native,indent=2)+'\n');(out/'source-manifest-verification.json').write_text(json.dumps(verified,indent=2)+'\n')
result=dict(**common,ci_seconds=float(passed[1]),core_unit_tests=529,core_pass_seconds=list(map(float,core)),rust_test_threads=4,public_engine_future_inline_budget_bytes=8192,native_standalone_guard_controls_per_pass=23,native_control_populations=native_counts,ui_unit_tests=int(ui[1]),browser_and_performance_tests=int(browser[1]),keypress_p95_ms=float(p95[1]),scroll_fps=float(scroll[1]),maximum_dom_rows=int(scroll[2]),native='native-validation.json',independent_current_guard_proofs=proofs,independent_current_guard_proof_count=27,fixture_exports=45,reviewed_changed_screenshots=len(pixels['images']),scope='Private task planning, repair and all five review lenses use dedicated roles and a literal-only task findings schema. Complete serialized task and assurance calls keep the 6000-token cap. Task records bind full originals, lossless model representation, producer roles and stage-owned critic schemas. Exact logical JSON string evidence is checked within individual candidate/source fields and selected question scope, including retained replay. This is draft review, not plan or execution authority.',limitations=['No independent applicability/guard proposal review or guard promotion','Fixture roles remain proposed data; their semantic correctness and applicability are not established by finite examples','No trusted persistent live-proof replay','No embedded check launcher or typed approved runtime/service setup in the desktop','Standalone Python only; subprocesses denied; general compiler/process-tree backend absent','No skill/guard promotion, feature-plan approval/publication or serial execution; passing draft review is not plan authority','Typed intake/lifecycle/cited synthesis and sprint review/close remain incomplete'],prior_failed_ci='Assurance-proposals-qualification-2 passed workspace Rust tests but stopped before snapshots because cargo-insta was missing. Pinned 1.49.0 is installed normally and tool preflight now precedes all work. This is a fresh whole run, not a combination of partial runs. Assurance-proposals-qualification-1 failed an existing core test with stack overflow. The exact focused reproduction also aborted; bounding the public dispatcher future on the heap makes the original unchanged test pass. A new resource regression and actual-source mutation protect that boundary. Earlier assurance-isolation qualification-2 passed both 523-unit core runs but two unchanged extraction worker-start tests timed out. Exact focused runs, including CI flags and core TS features, passed. Original failure is retained; no assertions/deadlines changed; root cause unestablished. No concurrent development builds/tests during this full run.',Qwen_helper_accepted_count=6,Qwen_whole_feature_qualified=False,production_generation_and_typed_activation=False,original_SMTP_pilot='Stopped, unchanged',M11_complete=False)
(out/'qualification.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
