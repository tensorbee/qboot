"""Require executable oracle failures for the actual planning-input guards."""
from pathlib import Path
import hashlib
import json
import os
import signal
import subprocess

out = Path(__file__).resolve().parent
root = out.parents[2]
source = root / 'crates/qboot-core/src/feature_design/proposal/tasks/retained/assurance.rs'
original = source.read_bytes()
backup = out / 'assurance-inputs-original.rs'
assert not backup.exists()
backup.write_bytes(original)
existing = 'framework_generates_reviewed_private_tasks_from_the_exact_retained_design'
population = 'assurance_inputs_preserve_missing_registries_and_refuse_oversized_complete_skill_text'
cases = [
    ('token-bound', [(b'if tokens > budget {', b'if false {')], existing),
    ('source-witness', [(b'self.observation.require_current()?;', b'// Mutant omits the original assurance source recheck.')], existing),
    ('byte-population', [
        (b'if *total > MAX_BYTES {', b'if false {'),
        (b'if text.len() > MAX_BYTES {', b'if false {'),
    ], population),
]
reports = []
for label, replacements, oracle in cases:
    candidate = original
    for needle, replacement in replacements:
        assert candidate.count(needle) == 1, (label, needle)
        candidate = candidate.replace(needle, replacement)
    log_path = out / (label + '-mutant-red.log')
    assert not log_path.exists()
    process = None
    try:
        source.write_bytes(candidate)
        with log_path.open('wb') as log:
            process = subprocess.Popen(
                ['cargo', 'test', '-p', 'qboot-core', '--test', 'feature_task_proposals', oracle, '--', '--exact'],
                cwd=root,
                env=dict(os.environ, RUSTUP_TOOLCHAIN='stable', RUST_TEST_THREADS='4'),
                stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
            )
            try:
                exit_code = process.wait(timeout=300)
            except BaseException:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
                raise
    finally:
        if process is not None and process.poll() is None:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait()
        source.write_bytes(original)
    assert source.read_bytes() == backup.read_bytes()
    raw = log_path.read_text()
    assert exit_code == 101 and 'test ' + oracle + ' ... FAILED' in raw, raw[-4000:]
    reports.append(dict(label=label, source=str(source.relative_to(root)),
                        source_sha256=hashlib.sha256(original).hexdigest(),
                        oracle=oracle, mutant_exit=exit_code, source_restored_exactly=True))
    (out / 'packet-guard-proofs.json').write_text(json.dumps(reports, indent=2) + '\n')
    print(json.dumps(reports[-1]), flush=True)
