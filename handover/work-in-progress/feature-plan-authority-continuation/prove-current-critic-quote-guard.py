"""Disable the actual retained-quote guard, require its independent oracle to
fail, and restore exact source bytes. Keep a backup before any mutation."""
from pathlib import Path
import hashlib
import json
import os
import subprocess

out = Path(__file__).resolve().parent
root = out.parents[2]
source = root / "crates/qboot-core/src/review/feature_critic.rs"
original = source.read_bytes()
needle = b'for finding in response["findings"].as_array().into_iter().flatten() {'
replacement = b'for finding in response["findings"].as_array().into_iter().flatten().take(0) {'
assert original.count(needle) == 1
backup = out / "critic-guard-current.rs"
if backup.exists():
    assert backup.read_bytes() == original
else:
    backup.write_bytes(original)
oracle = "review::feature_critic::tests::rehashing_a_response_cannot_admit_an_invented_source_quote"
try:
    source.write_bytes(original.replace(needle, replacement))
    with (out / "critic-quote-mutant-current-red.log").open("wb") as log:
        result = subprocess.run(["cargo", "test", "-p", "qboot-core", "--lib", oracle, "--", "--nocapture"], cwd=root,
                                env=dict(os.environ, RUSTUP_TOOLCHAIN="stable"), stdout=log, stderr=subprocess.STDOUT, check=False)
    evidence = (out / "critic-quote-mutant-current-red.log").read_text()
    assert result.returncode != 0
    assert "test " + oracle + " ... FAILED" in evidence
    assert "unwrap_err()" in evidence and "`Ok` value: ()" in evidence
finally:
    source.write_bytes(original)
assert source.read_bytes() == backup.read_bytes()
summary = {"mutation": "Skip every retained finding's literal evidence admission", "oracle": oracle,
           "mutantExit": result.returncode, "sourceRestoredExactly": True,
           "sourceSha256": hashlib.sha256(original).hexdigest()}
(out / "critic-quote-current-proof.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps(summary))
