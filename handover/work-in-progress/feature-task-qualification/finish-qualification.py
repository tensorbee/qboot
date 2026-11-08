"""Admit only complete current CI/native evidence; earlier checkpoints stay separate."""
from pathlib import Path
import hashlib,json,re,subprocess,sys
out=Path(__file__).resolve().parent
root=out.parents[2]
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
verification=json.loads(subprocess.check_output([sys.executable,str(out/'capture-final-inputs.py'),'--check'],cwd=root,text=True))
assert verification['allMatch'] and verification['inputs']==781
log=(out/'full-ci.log').read_text()
ci=re.search(r'== ci passed in ([0-9.]+)s ==',log)
assert ci and '== bindings ==' in log and '== schemas ==' in log
core=re.findall(r'test result: ok\. 521 passed;.*?finished in ([0-9.]+)s',log)
assert len(core)==2,core
ui=re.search(r'Tests\s+(\d+) passed',log)
browser=re.search(r'\n\s+(\d+) passed \([^)]+\)\n== schemas ==',log)
p95=re.search(r'key-to-frame work p50 [0-9.]+ ms, p95 ([0-9.]+) ms',log)
scroll=re.search(r'1000-row scroll ([0-9.]+) fps; at most (\d+) DOM rows',log)
assert ui and browser and p95 and scroll
assert int(ui[1])==61 and int(browser[1])==242
smoke=json.loads((out/'native-smoke.json').read_text())
assert [(j['format'],j['units']) for j in smoke['jobs']]==[('pdf',2),('docx',3)] and smoke['temporary_worker_removed']
app=root/'target/release/bundle/macos/qboot.app'
executable=app/'Contents/MacOS/qboot-app'
assert sha(executable)==smoke['application_sha256']
signature=(out/'native-sign-verify.log').read_text()
assert 'valid on disk' in signature and 'satisfies its Designated Requirement' in signature
bundle=re.search(r'qboot.app \(([0-9.]+) MiB\)',(out/'native-build.log').read_text());assert bundle
implementation=root/'handover/work-in-progress/feature-plan-authority-continuation'
proofs={}
for name,source in [('critic-quote-current-proof.json','crates/qboot-core/src/review/feature_critic.rs'),('task-line-proof.json','crates/qboot-core/src/feature_design/proposal/tasks.rs')]:
    proof=json.loads((implementation/name).read_text())
    assert proof['mutantExit']==101 and proof['sourceRestoredExactly'] and sha(root/source)==proof['sourceSha256']
    proofs[name]=proof
fixtures=json.loads((out/'fixture-audit.json').read_text());assert fixtures['exports']==45 and sha(root/'app/src/ipc/fixtures.gen.ts')==fixtures['fixtureSha256']
pixels=json.loads((out/'source-baseline-pixel-audit.json').read_text());assert len(pixels['images'])==10
common=dict(source_inputs=verification['inputs'],source_manifest='source-manifest-final.json',source_manifest_sha256=verification['manifestSha256'])
native=dict(**common,bundle_mib=float(bundle[1]),bundle_size_basis='Tauri report before local ad-hoc signing',application_sha256=sha(executable),application_bytes=executable.stat().st_size,signature='Local ad-hoc; strict verification passed',worker_sha256=smoke['executable_sha256'],real_jobs=['PDF: 2 pages','DOCX: 3 paragraphs'],excluded_claims=['Native GUI interaction','Notarization or distribution signing','Windows/Linux desktop qualification'])
(out/'native-validation.json').write_text(json.dumps(native,indent=2)+'\n')
(out/'source-manifest-verification.json').write_text(json.dumps(verification,indent=2)+'\n')
result=dict(**common,ci_seconds=float(ci[1]),core_unit_tests=521,core_pass_seconds=list(map(float,core)),rust_test_threads=4,ui_unit_tests=int(ui[1]),browser_and_performance_tests=int(browser[1]),keypress_p95_ms=float(p95[1]),scroll_fps=float(scroll[1]),maximum_dom_rows=int(scroll[2]),native='native-validation.json',feature_design_engine_tests=12,feature_task_engine_tests=6,independent_guard_proofs=proofs,fixture_exports=45,reviewed_changed_screenshots=10,baseline_preparation='Reviewed source-hash baseline refresh completed before the CI browser phase; all production source/configuration bytes remained fixed across both manifests.',implementation='Complete admitted feature critic responses, retained source-bound design/task handles and typed private design-to-microtask proposals; code tasks preflight at most 150 changed lines, preserve tests/traces, dependency order and observed context. Bounded calls respect lower model budgets.',limits='Task preflight counts the complete card and selected context. Final complete per-role execution calls still need the plan-owned bound; no generic feature plan approval or feature execution is implemented.',Qwen_helper_accepted_count=6,Qwen_whole_feature_qualified=False,feature_task_proposal_implemented=True,feature_plan_approval_and_execution_implemented=False,production_generation_and_typed_activation=False,M11_complete=False)
(out/'qualification.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result))
