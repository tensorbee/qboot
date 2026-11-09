"""Serial runtime mutation evidence, with exact restoration on every exit."""
from pathlib import Path
import hashlib, json, os, signal, subprocess

out = Path(__file__).resolve().parent
root = out.parents[2]
sha = lambda data: hashlib.sha256(data).hexdigest()

def stop(signum, frame):
    raise KeyboardInterrupt('guard proof interrupted')

for sig in (signal.SIGINT, signal.SIGTERM):
    signal.signal(sig, stop)

cases = json.loads((out / 'cases.json').read_text()) + json.loads((out / 'new-cases.json').read_text())
for case in cases:
    assert (root / case['source']).read_bytes().count(case['old'].encode()) == 1, case['label']
reports = []
for case in cases:
    source = root / case['source']
    original = source.read_bytes()
    mutant = original.replace(case['old'].encode(), case['new'].encode())
    backup = out / (case['label'] + '-original' + source.suffix)
    with backup.open('xb') as stream:
        stream.write(original)
    logpath = out / (case['label'] + '-mutant.log')
    argv = ['cargo', 'test', '-p', case['crate']]
    argv += ['--lib'] if case['suite'] == 'lib' else ['--test', case['suite']]
    argv += [case['oracle'], '--', '--exact']
    active = None
    code = None
    try:
        source.write_bytes(mutant)
        with logpath.open('xb') as log:
            active = subprocess.Popen(argv, cwd=root, env=dict(os.environ, RUSTUP_TOOLCHAIN='stable', RUST_TEST_THREADS='4'), stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            code = active.wait(timeout=300)
    finally:
        if active is not None and active.poll() is None:
            os.killpg(active.pid, signal.SIGKILL)
            active.wait()
        source.write_bytes(original)
    restored = source.read_bytes() == backup.read_bytes()
    assert restored
    item = dict(label=case['label'], source=case['source'], source_sha256=sha(original), mutant_sha256=sha(mutant), oracle=case['oracle'], mutant_exit=code, source_restored_exactly=restored, log=logpath.name)
    reports.append(item)
    (out / 'guard-exits.json').write_text(json.dumps(reports, indent=2) + '\n')
    raw = logpath.read_text()
    assert code == 101 and f"test result: FAILED. 0 passed; {case['failed']} failed;" in raw and 'could not compile' not in raw, (case['label'], raw[-5000:])
    print(json.dumps(item), flush=True)
with (out / 'guard-proofs.json').open('x') as stream:
    json.dump(reports, stream, indent=2)
    stream.write('\n')
