"""Require the complete raw CI/native evidence and unchanged frozen population."""
from pathlib import Path
import hashlib
import json
import re
import subprocess
import sys

out = Path(__file__).resolve().parent
root = out.parents[2]
sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
verification = json.loads(subprocess.check_output([sys.executable, str(out / "capture-inputs.py"), "--check"], cwd=root, text=True))
assert verification["allMatch"] and verification["inputs"] == 775
log = (out / "full-ci.log").read_text()
ci = re.search(r"== ci passed in ([0-9.]+)s ==", log)
assert ci and "== schemas ==" in log and "== bindings ==" in log
core = re.findall(r"test result: ok\. 516 passed;.*?finished in ([0-9.]+)s", log)
assert len(core) == 2, core
ui = re.search(r"Tests\s+(\d+) passed", log)
browser = re.search(r"\n\s+(\d+) passed \([^)]+\)\n== schemas ==", log)
p95 = re.search(r"key-to-frame work p50 [0-9.]+ ms, p95 ([0-9.]+) ms", log)
scroll = re.search(r"1000-row scroll ([0-9.]+) fps; at most (\d+) DOM rows", log)
assert ui and browser and p95 and scroll
assert int(ui[1]) == 61 and int(browser[1]) == 242
smoke = json.loads((out / "native-smoke.json").read_text())
assert [(job["format"], job["units"]) for job in smoke["jobs"]] == [("pdf", 2), ("docx", 3)]
assert smoke["temporary_worker_removed"]
app = root / "target/release/bundle/macos/qboot.app"
executable = app / "Contents/MacOS/qboot-app"
assert sha(executable) == smoke["application_sha256"]
signature = (out / "native-sign-verify.log").read_text()
assert "valid on disk" in signature and "satisfies its Designated Requirement" in signature
bundle = re.search(r"qboot.app \(([0-9.]+) MiB\)", (out / "native-build.log").read_text())
assert bundle
proof = json.loads((root / "handover/work-in-progress/project-restoration-implementation/reference-guard-proof.json").read_text())
assert proof["mutantExit"] != 0 and proof["sourceRestoredExactly"]
assert sha(root / "crates/qboot-core/src/restoration/verification.rs") == proof["sourceSha256"]
common = {"source_inputs": verification["inputs"], "source_manifest_sha256": verification["manifestSha256"]}
native = dict(**common, bundle_mib=float(bundle[1]), bundle_size_basis="Tauri report before local signing",
              application_sha256=sha(executable), application_bytes=executable.stat().st_size,
              signature="Local ad-hoc; strict verification passed", worker_sha256=smoke["executable_sha256"],
              real_jobs=["PDF: 2 pages", "DOCX: 3 paragraphs"],
              excluded_claims=["Native GUI interaction", "notarization", "distribution signing", "Windows/Linux desktop qualification"])
(out / "native-validation.json").write_text(json.dumps(native, indent=2) + "\n")
(out / "source-manifest-verification.json").write_text(json.dumps(verification, indent=2) + "\n")
result = dict(**common, ci_seconds=float(ci[1]), rust_test_threads=4, core_unit_tests=516,
              core_pass_seconds=list(map(float, core)), ui_unit_tests=int(ui[1]), browser_and_performance_tests=int(browser[1]),
              keypress_p95_ms=float(p95[1]), scroll_fps=float(scroll[1]), maximum_dom_rows=int(scroll[2]),
              native="native-validation.json", scoped_input_limit_tokens=6000,
              scoped_input_limit_scope="Explicit edit-scope code/test author, repair, blind review and dispute calls; serialized request/schema/retries estimated and reported input usage required",
              restoration="Explicit verified preview and metadata-only apply with separate recoverable intent/audit; ordinary writable opening refuses unfinished restoration; read-only opening never repairs",
              independent_guard_proof="../project-restoration-implementation/reference-guard-proof.json",
              Qwen_helper_accepted_count=6, Qwen_whole_feature_qualified=False,
              automatic_feature_planning_implemented=False, production_generation_and_typed_activation=False, M11_complete=False)
(out / "qualification.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result))
