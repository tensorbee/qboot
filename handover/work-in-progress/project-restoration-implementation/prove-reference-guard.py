"""Mutate the real repair population, require the independent oracle to fail,
then restore the exact original source bytes even when the command fails."""
import hashlib
import json
import os
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[3]
out = Path(__file__).resolve().parent
source = root / "crates/qboot-core/src/restoration/verification.rs"
original = source.read_bytes()
needle = b"for path in generations {"
replacement = b"for path in generations.into_iter().chain(snapshot.contents.keys().filter(|path| path.starts_with(OBJECTS)).cloned()) {"
assert original.count(needle) == 1
environment = dict(os.environ, RUSTUP_TOOLCHAIN="stable")
try:
    source.write_bytes(original.replace(needle, replacement))
    with (out / "reference-guard-mutant-red.log").open("wb") as log:
        result = subprocess.run(
            ["cargo", "test", "-p", "qboot-core", "--lib", "explicit_transport_preview_verifies", "--", "--nocapture"],
            cwd=root, env=environment, stdout=log, stderr=subprocess.STDOUT,
            check=False,
        )
    evidence = (out / "reference-guard-mutant-red.log").read_text()
    assert result.returncode != 0
    assert "a valid object filename is not authority for a real repair" in evidence
finally:
    source.write_bytes(original)
assert source.read_bytes() == original
summary = {
    "mutation": "Include unreferenced hash-named objects in actual repair population",
    "oracle": "Real Git-copy preview must leave an unreferenced valid object untouched",
    "mutantExit": result.returncode,
    "sourceRestoredExactly": True,
    "sourceSha256": hashlib.sha256(original).hexdigest(),
}
(out / "reference-guard-proof.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps(summary))
