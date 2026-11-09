"""Admit one complete unchanged CI/native run plus exact current-source guard proof."""
from pathlib import Path
import hashlib,json,re,subprocess,sys
out=Path(__file__).resolve().parent;root=out.parents[2]
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
config=json.loads((out/'qualification-config.json').read_text())
verified=json.loads(subprocess.check_output([sys.executable,str(out/'capture-final-inputs.py'),'--check'],cwd=root,text=True));assert verified['allMatch'] and verified['inputs']>851
log=(out/'full-ci.log').read_text();passed=re.search(r'== ci passed in ([0-9.]+)s ==',log);assert passed
core=re.findall(r'test result: ok\. '+str(config['core_units'])+r' passed;.*?finished in ([0-9.]+)s',log);assert len(core)==2
ui=re.search(r'Tests\s+(\d+) passed',log);browser=re.search(r'\n\s+(\d+) passed \([^)]+\)\n== schemas ==',log)
p95=re.search(r'key-to-frame work p50 [0-9.]+ ms, p95 ([0-9.]+) ms',log);scroll=re.search(r'1000-row scroll ([0-9.]+) fps; at most (\d+) DOM rows',log)
assert ui and browser and p95 and scroll;assert int(ui[1])==config['ui_units'] and int(browser[1])==config['browser_checks']
native_counts={}
for name,count in [('bootstrap',2),('guard_proofs',14),('isolation',7)]:
 blocks=re.findall(r'Running tests/'+name+r'\.rs[^\n]*\n(.*?)(?=\n\s+Running |\n\s+Doc-tests |\Z)',log,re.S)
 actual=[int(re.search(r'test result: ok\. (\d+) passed;',b)[1]) for b in blocks];assert actual==[count,count],(name,actual)
 native_counts[name]=actual
proofs={};count=0
for descriptor in config['guard_reports']:
 body=json.loads((root/descriptor['path']).read_text());items=body if isinstance(body,list) else [body]
 for item in items:
  source=item.get('source') or descriptor['source_fallback'];assert source
  expected=item.get('source_sha256') or item.get('sourceSha256')
  code=item.get('mutant_exit',item.get('mutantExit'));restored=item.get('source_restored_exactly',item.get('sourceRestoredExactly'))
  assert code==101 and restored and sha(root/source)==expected,(descriptor['path'],source)
  count+=1
 proofs[descriptor['path']]=body
assert count==config['guard_count'],count
fixtures=json.loads((out/'fixture-audit.json').read_text());assert fixtures['exports']==config['fixture_exports'] and sha(root/'app/src/ipc/fixtures.gen.ts')==fixtures['fixtureSha256']
pixels=json.loads((out/'source-baseline-pixel-audit.json').read_text());assert pixels['images'] and pixels.get('visual_review')
smoke=json.loads((out/'native-smoke.json').read_text());assert [(j['format'],j['units']) for j in smoke['jobs']]==[('pdf',2),('docx',3)] and smoke['temporary_worker_removed']
app=root/'target/release/bundle/macos/qboot.app/Contents/MacOS/qboot-app';assert sha(app)==smoke['application_sha256']
signature=(out/'native-sign-verify.log').read_text();assert 'valid on disk' in signature and 'satisfies its Designated Requirement' in signature
bundle=re.search(r'qboot.app \(([0-9.]+) MiB\)',(out/'native-build.log').read_text());assert bundle
common=dict(source_inputs=verified['inputs'],source_manifest='source-manifest-final.json',source_manifest_sha256=verified['manifestSha256'])
native=dict(**common,bundle_mib=float(bundle[1]),bundle_size_basis='Tauri report before local ad-hoc signature',application_sha256=sha(app),application_bytes=app.stat().st_size,signature='Local ad-hoc; strict verification passed',worker_sha256=smoke['executable_sha256'],real_jobs=['PDF:2 pages','DOCX:3 paragraphs'],excluded_claims=['Native GUI','Other desktop platforms','Notarization/distribution','General compiler/process tree or feature execution'])
(out/'native-validation.json').write_text(json.dumps(native,indent=2)+'\n');(out/'source-manifest-verification.json').write_text(json.dumps(verified,indent=2)+'\n')
result=dict(**common,ci_seconds=float(passed[1]),core_unit_tests=config['core_units'],core_pass_seconds=list(map(float,core)),rust_test_threads=4,public_engine_future_inline_budget_bytes=8192,native_standalone_guard_controls_per_pass=23,native_control_populations=native_counts,ui_unit_tests=int(ui[1]),browser_and_performance_tests=int(browser[1]),keypress_p95_ms=float(p95[1]),scroll_fps=float(scroll[1]),maximum_dom_rows=int(scroll[2]),native='native-validation.json',independent_current_guard_proofs=proofs,independent_current_guard_proof_count=count,executed_guard_mutations_this_continuation=29,reused_own_source_unchanged_guard_proofs=29,fixture_exports=config['fixture_exports'],reviewed_changed_screenshots=len(pixels['images']),scope=config['scope'],prior_failed_run=config['prior_failed_run'],limitations=config['limitations'],Qwen_helper_accepted_count=6,Qwen_whole_feature_qualified=False,production_generation_and_typed_activation=False,original_SMTP_pilot='Stopped, unchanged',M11_complete=False)
(out/'qualification.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
