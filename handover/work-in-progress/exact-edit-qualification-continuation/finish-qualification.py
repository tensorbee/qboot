"""Summarize completed validation; never replace the raw logs."""
from pathlib import Path
import hashlib
import json
import re

out = Path(__file__).resolve().parent
root = out.parents[2]
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
manifest = json.loads((out / "source-manifest.json").read_text())
mismatches = [f["path"] for f in manifest["files"]
              if sha(root / f["path"]) != f["sha256"]
              or (root / f["path"]).stat().st_size != f["bytes"]]
assert not mismatches, mismatches
log = (out / "full-ci.log").read_text()
ci = re.search(r"== ci passed in ([0-9.]+)s ==", log)
assert ci and "== schemas ==" in log
core = re.findall(r"test result: ok\. 510 passed;.*?finished in ([0-9.]+)s", log)
assert len(core) == 2, core
ui = re.search(r"Tests\s+(\d+) passed", log)
browser = re.search(r"\n\s+(\d+) passed \([0-9.]+s\)\n== schemas ==", log)
p95 = re.search(r"key-to-frame work p50 [0-9.]+ ms, p95 ([0-9.]+) ms", log)
scroll = re.search(r"1000-row scroll ([0-9.]+) fps; at most (\d+) DOM rows", log)
assert ui and browser and p95 and scroll
smoke = json.loads((out / "native-smoke.json").read_text())
assert len(smoke["jobs"]) == 2 and smoke["temporary_worker_removed"]
assert [(j["format"], j["units"]) for j in smoke["jobs"]] == [("pdf", 2), ("docx", 3)]
app = root / "target/release/bundle/macos/qboot.app"
binary = app / "Contents/MacOS/qboot-app"
assert sha(binary) == smoke["application_sha256"]
verify = (out / "native-sign-verify.log").read_text()
assert "valid on disk" in verify and "satisfies its Designated Requirement" in verify
bundle_bytes = sum(p.stat().st_size for p in app.rglob("*") if p.is_file() and not p.is_symlink())
common = dict(source_inputs=len(manifest["files"]), source_manifest_sha256=sha(out / "source-manifest.json"))
verification = dict(**common, mismatches=mismatches)
(out / "source-manifest-verification.json").write_text(json.dumps(verification, indent=2)+"\n")
native = dict(scope="Explicit exact edits, original-byte recovery, truthful code inventory and protected target admission; M11 remains open", **common,
              bundle_mib=float(re.search(r"qboot.app \(([0-9.]+) MiB\)", (out / "native-build.log").read_text())[1]),
              bundle_size_basis="Tauri bundle report before local signing", bundle_logical_file_bytes=bundle_bytes,
              application_bytes=binary.stat().st_size,
              application_sha256=sha(binary), signature="Local ad-hoc; strict verification passed",
              worker_sha256=smoke["executable_sha256"], real_jobs=["PDF: two units", "DOCX: three units"],
              excluded_claims=["GUI interaction", "notarization", "distribution signing", "Windows/Linux desktop qualification", "production generation activation", "whole-feature Qwen qualification"])
(out / "native-validation.json").write_text(json.dumps(native, indent=2)+"\n")
result = dict(**common, mismatches=mismatches, ci_seconds=float(ci[1]), rust_test_threads=4,
              core_unit_tests=510, core_pass_seconds=list(map(float, core)), ui_unit_tests=int(ui[1]),
              browser_and_performance_tests=int(browser[1]), keypress_p95_ms=float(p95[1]),
              scroll_fps=float(scroll[1]), maximum_dom_rows=int(scroll[2]), native="native-validation.json",
              independent_actual_guard_mutations="../exact-edit-targets-continuation/guard-mutations.json",
              exact_edit_end_to_end="../exact-edit-targets-continuation/large-file-recovery-traced-scope.log",
              original_tamper_refusal="../exact-edit-targets-continuation/recovery-original-tamper.log",
              Qwen_helper_accepted_count=6, Qwen_whole_feature_qualified=False,
              feature_microtask_6000_token_policy_implemented=False, production_generation_activation=False,
              M11_complete=False)
(out / "qualification.json").write_text(json.dumps(result, indent=2)+"\n")
print(json.dumps(result))
