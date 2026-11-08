"""Verify the actual app-embedded worker, then run two bounded real jobs.

No GUI interaction, notarization or distribution claim is made by this check.
"""
from pathlib import Path
import hashlib
import json
import os
import select
import struct
import subprocess
import tempfile
import time

out = Path(__file__).resolve().parent
root = out.parents[2]
app = root / 'target/release/bundle/macos/qboot.app/Contents/MacOS/qboot-app'
payload = root / 'crates/qboot-app/.extract-worker/aarch64-apple-darwin/release'
manifest = json.loads((payload / 'manifest.json').read_text())
worker = (payload / 'worker').read_bytes()
sha = lambda b: hashlib.sha256(b).hexdigest()
assert manifest['profile'] == 'release'
assert manifest['target'] == 'aarch64-apple-darwin'
assert sha(worker) == manifest['executable_sha256']
assert len(worker) == manifest['bytes']
application = app.read_bytes()
offset = application.find(worker)
assert offset >= 0, 'prepared worker bytes are absent from the packaged executable'
policy = dict(raw_bytes=33554432, text_bytes=1048576, text_units=32768,
              pdf_pages=1024, zip_entries=2048, xml_part_bytes=4194304,
              xml_total_bytes=16777216, xml_depth=128, xml_events=1000000,
              vm_headroom=268435456, cpu_soft=5, cpu_hard=6, wall_ms=10000)
nonce = 'packaged-extractor-smoke'
jobs = []

def encoded(value):
    return json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()

def receive(process, limit, deadline):
    def exact(count):
        parts = bytearray()
        while len(parts) < count:
            left = deadline - time.monotonic()
            assert left > 0 and select.select([process.stdout], [], [], left)[0], 'worker deadline'
            data = os.read(process.stdout.fileno(), count-len(parts))
            assert data, 'worker closed its frame early'
            parts.extend(data)
        return bytes(parts)
    length = struct.unpack('>I', exact(4))[0]
    assert 0 < length <= limit
    return json.loads(exact(length))

def send(process, frame):
    data = encoded(frame)
    assert len(data) <= 4096
    process.stdin.write(struct.pack('>I', len(data)) + data)
    process.stdin.flush()

with tempfile.TemporaryDirectory(prefix='qboot-packaged-generation-', dir='/private/tmp') as directory:
    executable = Path(directory) / 'worker'
    executable.write_bytes(application[offset:offset+len(worker)])
    executable.chmod(0o700)
    assert sha(executable.read_bytes()) == manifest['executable_sha256']
    fixtures = root / 'crates/qboot-extract-worker/tests/fixtures'
    for format_, filename, units in [('pdf', 'two-page-unicode.pdf', 2), ('docx', 'simple.docx', 3)]:
        raw = (fixtures / filename).read_bytes()
        process = subprocess.Popen([str(executable)], stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            deadline = time.monotonic()+10
            hello = receive(process, 4096, deadline)
            assert hello['type'] == 'hello' and hello['protocol'] == 1
            assert hello['pid'] == process.pid
            assert hello['build'] == 'qboot-extractor-v1/lopdf-0.47.0/zip-9.3.0/quick-xml-0.42.0'
            vm = int(subprocess.check_output(['ps', '-o', 'vsz=', '-p', str(process.pid)], text=True).strip()) * 1024
            address_space = vm + policy['vm_headroom']
            send(process, dict(type='configure', protocol=1, nonce=nonce,
                               address_space=address_space, policy=policy))
            ready = receive(process, 4096, deadline)
            assert ready['type'] == 'ready' and ready['nonce'] == nonce
            assert ready['pid'] == process.pid
            assert ready['as_soft'] == ready['as_hard'] == address_space
            assert (ready['cpu_soft'],ready['cpu_hard'],ready['core_soft'],ready['core_hard']) == (5,6,0,0)
            assert ready['policy_sha256'] == sha(encoded([1,hello['build'],policy]))
            send(process, dict(type='document',protocol=1,nonce=nonce,
                               format=format_,raw_sha256=sha(raw),bytes=len(raw)))
            process.stdin.write(raw)
            process.stdin.close()
            result = receive(process, 8*1024*1024, deadline)
            assert result['type'] == 'result' and result['nonce'] == nonce
            result = result['result']
            assert result['raw_sha256'] == sha(raw) and result['format'] == format_
            assert result['outcome'] == 'ready' and len(result['units']) == units
            assert any('Café' in u['text'] for u in result['units'])
            assert process.wait(timeout=max(0.1, deadline-time.monotonic())) == 0
            assert not process.stdout.read(1), 'unexpected trailing worker output'
            assert process.stderr.read() == b''
            jobs.append(dict(format=format_,raw_sha256=sha(raw),outcome=result['outcome'],
                             units=units,coverage=result['coverage'],installed_limits=ready))
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
report = dict(application=str(app.relative_to(root)),application_sha256=sha(application),
              embedded_offset=offset,executable_sha256=sha(worker),prepared_manifest=manifest,
              jobs=jobs,temporary_worker_removed=not executable.exists(),
              limitation='Proves embedded bytes and real bounded worker protocol; not GUI interaction, notarization or an OS sandbox.')
(out / 'native-smoke.json').write_text(json.dumps(report, indent=2)+'\n')
print(json.dumps(dict(application_sha256=sha(application),worker_sha256=sha(worker),jobs=len(jobs))))
