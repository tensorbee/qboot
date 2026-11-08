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
previous = json.loads((root / "handover/work-in-progress/feature-task-qualification/source-manifest-final.json").read_text())
names.update(item["path"] for item in previous["files"] if item["path"].startswith("handover/"))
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
    result = {"baseline_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(), "scope": "Canonical assurance observation, exact process/protocol admission, standalone Python guard confinement, production-shaped finite proof trials and immutable audit-only trial archives. No guard promotion, approved feature plan, generic toolchain backend or feature execution; M11 open; production generation and typed activation off", "files": files}
    target.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"inputs": len(files), "manifestSha256": hashlib.sha256(target.read_bytes()).hexdigest()}))
