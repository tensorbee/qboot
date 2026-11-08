"""Weaken the actual comparison and require both independent oracles to fail."""
from pathlib import Path
import hashlib
import json
import os
import signal
import subprocess

out = Path(__file__).resolve().parent
root = out.parents[2]
source = root / 'crates/qboot-core/src/assurance/proof.rs'
original = source.read_bytes()
needle = b'actual.subject_outcomes().get(subject) == Some(&expected)'
assert original.count(needle) == 1
backup = out / 'subject-comparison-original.rs'
log_path = out / 'subject-comparison-mutant-red.log'
assert not backup.exists() and not log_path.exists()
backup.write_bytes(original)
process = None
try:
    source.write_bytes(original.replace(needle, b'{ let _ = (subject, expected); true }'))
    with log_path.open('wb') as log:
        process = subprocess.Popen(
            ['cargo', 'test', '-p', 'qboot-check-launcher', '--test', 'guard_proofs'],
            cwd=root,
            env=dict(os.environ, RUSTUP_TOOLCHAIN='stable', RUST_TEST_THREADS='4'),
            stdout=log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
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
oracles = [
    'a_detected_negative_cannot_hide_a_second_undetected_negative',
    'a_guard_must_reject_the_expected_subject_instead_of_another_one',
]
control = 'complete_subject_expectations_accept_two_actually_detected_negative_fixtures'
assert exit_code == 101, raw[-4000:]
assert all('test ' + name + ' ... FAILED' in raw for name in oracles), raw[-4000:]
assert 'test ' + control + ' ... ok' in raw, raw[-4000:]
assert 'test result: FAILED. 12 passed; 2 failed;' in raw, raw[-4000:]
report = dict(
    source=str(source.relative_to(root)),
    source_sha256=hashlib.sha256(original).hexdigest(),
    mutation='Bypass only each subject classification comparison; retain population and aggregate verdict checks',
    oracles=oracles,
    passing_control=control,
    mutant_exit=exit_code,
    source_restored_exactly=True,
)
(out / 'subject-comparison-proof.json').write_text(json.dumps(report, indent=2) + '\n')
print(json.dumps(report))
