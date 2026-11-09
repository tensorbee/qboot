"""Freeze or recheck the complete application/source/configuration population."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys

out = Path(__file__).resolve().parent
root = out.parents[2]
roots = [".cargo", "app", "assets", "crates", "spec", "tools", "xtask", "Cargo.lock", "Cargo.toml", "clippy.toml", "package.json", "pnpm-lock.yaml", "pnpm-workspace.yaml", "rustfmt.toml"]
names = set(subprocess.check_output(["git", "ls-files", "--cached", "--others", "--exclude-standard", "--", *roots], cwd=root, text=True).splitlines())
previous = json.loads((root / "handover/work-in-progress/assurance-proposals-qualification-3/source-manifest-final.json").read_text())
names.update(item["path"] for item in previous["files"] if item["path"].startswith("handover/"))
for name in ["capture-final-inputs.py", "audit-fixtures.py", "preflight-ci-tools.py", "run-qualification.py", "finish-qualification.py", "native-worker-smoke.py", "review-source-pixels.py", "fixture-audit.json", "source-baseline-pixel-audit.json"]:
    names.add(str((out / name).relative_to(root)))
for folder, name in [
    ("guard-records-continuation", "registry-current-proof.json"),
    ("guard-subject-expectations", "protocol-current-proof.json"),
    ("check-isolation-continuation", "raw-current-proof.json"),
    ("check-isolation-continuation", "native-guard-readonly-proofs.json"),
    ("guard-subject-expectations", "admission-refinement-proofs.json"),
    ("guard-records-continuation", "audit-private-mode-proof.json"),
    ("guard-subject-expectations", "subject-comparison-proof.json"),
    ("assurance-proposals/packet-renewal", "packet-guard-proofs.json"),
    ("assurance-proposals", "dispatch-bound-proof.json"),
    ("logical-quote-evidence", "proposal-guard-proofs.json"),
    ("feature-task-repairer", "current-guard-proofs.json"),
]:
    report = root / "handover/work-in-progress" / folder / name
    names.add(str(report.relative_to(root)))
    body = json.loads(report.read_text())
    for item in body if isinstance(body, list) else [body]:
        if item.get("log"):
            names.add(str((report.parent / item["log"]).relative_to(root)))
files = []
for name in sorted(names):
    path = root / name
    assert path.is_file() and not path.is_symlink(), name
    data = path.read_bytes()
    files.append({"path": name, "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)})
target = out / "source-manifest-final.json"
if "--check" in sys.argv:
    original = json.loads(target.read_text())
    assert files == original["files"], "Input bytes or complete source population changed"
    print(json.dumps({"inputs": len(files), "allMatch": True, "manifestSha256": hashlib.sha256(target.read_bytes()).hexdigest()}))
else:
    assert not target.exists(), "Do not replace an existing frozen manifest"
    result = {"baseline_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(), "scope": "Scoped feature-task planning and literal-only critique, strict v2 retained task originals/model representations, complete6000-token task/assurance calls and exact logical JSON field evidence. No plan authority, skill/guard promotion, compiler backend or feature execution. M11 open; production/typed activation off", "files": files}
    target.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"inputs": len(files), "manifestSha256": hashlib.sha256(target.read_bytes()).hexdigest()}))
