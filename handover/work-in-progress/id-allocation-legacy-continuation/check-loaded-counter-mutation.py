"""Prove the real on-disk guard, restoring exact source bytes even on failure."""
from pathlib import Path
import difflib
import hashlib
import json
import os
import subprocess

out = Path(__file__).resolve().parent
root = out.parents[2]
run = out / "loaded-counter-control"
run.mkdir(exist_ok=False)
source = root / "crates/qboot-core/src/conduct/id_capacity.rs"
original = source.read_bytes()
start = original.index(b"    if let Some(allocator)", original.index(b"fn require_allocator("))
end = original.index(b"    project.ids.check_ranges()?;", start)
mutated = original[:start] + original[end:]
assert original != mutated
env = dict(os.environ, RUSTUP_TOOLCHAIN="stable", RUST_TEST_THREADS="2")
command = ["cargo", "test", "-p", "qboot-core", "--lib",
           "model_start_rechecks_the_actual_allocator", "--", "--nocapture"]

def check(name):
    with (run / name).open("wb") as log:
        return subprocess.run(command, cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT).returncode

assert check("loaded-counter-positive-before.log") == 0
(run / "loaded-counter-guard-disabled.patch").write_text("".join(difflib.unified_diff(
    original.decode().splitlines(True), mutated.decode().splitlines(True),
    fromfile="guarded/id_capacity.rs", tofile="mutated/id_capacity.rs")))
try:
    assert source.read_bytes() == original
    source.write_bytes(mutated)
    code = check("loaded-counter-guard-disabled.log")
finally:
    assert source.read_bytes() == mutated, "Concurrent source change; do not overwrite it."
    source.write_bytes(original)

assert source.read_bytes() == original
log = (run / "loaded-counter-guard-disabled.log").read_text()
assert code == 101 and "\nmalformed\n" in log and "1 failed" in log, log
assert check("loaded-counter-positive-restored.log") == 0
result = {
    "source_file": str(source.relative_to(root)),
    "guard": "Read and validate the actual allocator before starting any model task, even if loaded counters remain valid.",
    "mutation": "Remove only the actual-file admission from the shared allocator admission; retain loaded-counter validation and all test assertions.",
    "negative_exit_code": code,
    "negative_observation": "The malformed on-disk allocator reaches the mock model despite valid loaded counters; the no-request oracle fails. Missing files are independently refused by context assembly.",
    "original_sha256": hashlib.sha256(original).hexdigest(),
    "restored_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
    "exact_restoration": source.read_bytes() == original,
    "positive_checks": [str((run / name).relative_to(out)) for name in ["loaded-counter-positive-before.log", "loaded-counter-positive-restored.log"]],
    "M11_complete": False,
}
(out / "loaded-counter-mutation.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result))
