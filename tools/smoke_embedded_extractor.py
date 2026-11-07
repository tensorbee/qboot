#!/usr/bin/env python3
"""Extract the exact prepared payload from an app binary and run its real protocol.

Development/release verification only. This does not claim UI interaction or an
OS sandbox, and never executes an executable selected by an uploaded document.
"""
import argparse, hashlib, json, mmap, os, pathlib, select, signal, struct, subprocess, sys, tempfile, time


def sha(data):
    return hashlib.sha256(data).hexdigest()


def bounded(path, limit):
    with open(path, 'rb') as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise RuntimeError('verification input exceeds its bound')
    return data


def ready(fd, writing, deadline):
    left = deadline - time.monotonic()
    if left <= 0 or not select.select([] if writing else [fd], [fd] if writing else [], [], left)[bool(writing)]:
        raise RuntimeError('worker verification deadline exceeded')


def read_exact(fd, count, deadline):
    result = bytearray()
    while len(result) < count:
        ready(fd, False, deadline)
        part = os.read(fd, count - len(result))
        if not part:
            raise RuntimeError('worker closed a protocol frame')
        result.extend(part)
    return bytes(result)


def write_all(fd, data, deadline):
    view = memoryview(data)
    while view:
        ready(fd, True, deadline)
        written = os.write(fd, view)
        view = view[written:]


def send(fd, frame, deadline):
    data = json.dumps(frame, separators=(',', ':')).encode()
    if not 0 < len(data) <= 4096:
        raise RuntimeError('invalid outgoing control size')
    write_all(fd, struct.pack('>I', len(data)) + data, deadline)


def receive(fd, limit, deadline):
    length = struct.unpack('>I', read_exact(fd, 4, deadline))[0]
    if not 0 < length <= limit:
        raise RuntimeError('worker frame exceeds its bound')
    return json.loads(read_exact(fd, length, deadline))


def baseline(pid):
    if sys.platform == 'darwin':
        output = subprocess.run(['/bin/ps', '-o', 'vsz=', '-p', str(pid)], env={'LC_ALL': 'C'}, capture_output=True, check=True, timeout=1)
        text = output.stdout
        if len(text) > 256 or not text.strip().isdigit():
            raise RuntimeError('invalid child VM measurement')
        return (int(text) + 1) * 1024
    text = bounded(f'/proc/{pid}/stat', 4096).decode()
    return int(text[text.rfind(')') + 1:].split()[20])


def job(worker, raw, format_name):
    # Field order matches the Rust protocol's explicit policy structure.
    policy = dict(raw_bytes=33554432, text_bytes=1048576, text_units=32768,
                  pdf_pages=1024, zip_entries=2048, xml_part_bytes=4194304,
                  xml_total_bytes=16777216, xml_depth=128, xml_events=1000000,
                  vm_headroom=268435456, cpu_soft=5, cpu_hard=6, wall_ms=10000)
    build = 'qboot-extractor-v1/lopdf-0.47.0/zip-9.3.0/quick-xml-0.42.0'
    nonce = 'packaged-extractor-smoke'
    child = subprocess.Popen([str(worker)], cwd=worker.parent, env={}, stdin=subprocess.PIPE,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    deadline = time.monotonic() + 10
    try:
        os.set_blocking(child.stdin.fileno(), False)
        os.set_blocking(child.stdout.fileno(), False)
        hello = receive(child.stdout.fileno(), 4096, deadline)
        if hello != dict(type='hello', protocol=1, pid=child.pid, build=build):
            raise RuntimeError('packaged worker identity differs')
        address_space = baseline(child.pid) + policy['vm_headroom']
        send(child.stdin.fileno(), dict(type='configure', protocol=1, nonce=nonce,
                                       address_space=address_space, policy=policy), deadline)
        ack = receive(child.stdout.fileno(), 4096, deadline)
        expected = dict(type='ready', protocol=1, nonce=nonce, pid=child.pid,
                        as_soft=address_space, as_hard=address_space, cpu_soft=5, cpu_hard=6,
                        core_soft=0, core_hard=0,
                        policy_sha256=sha(json.dumps([1, build, policy], separators=(',', ':')).encode()))
        if ack != expected:
            raise RuntimeError('packaged worker limit acknowledgement differs')
        send(child.stdin.fileno(), dict(type='document', protocol=1, nonce=nonce,
                                       format=format_name, raw_sha256=sha(raw), bytes=len(raw)), deadline)
        write_all(child.stdin.fileno(), raw, deadline)
        child.stdin.close()
        response = receive(child.stdout.fileno(), 8388608, deadline)
        if response.get('type') != 'result' or response.get('protocol') != 1 or response.get('nonce') != nonce:
            raise RuntimeError('packaged worker result identity differs')
        result = response['result']
        if result['raw_sha256'] != sha(raw) or result['format'] != format_name or result['outcome'] != 'ready':
            raise RuntimeError('packaged fixture extraction differs')
        if not any('Café' in unit['text'] for unit in result['units']):
            raise RuntimeError('packaged fixture Unicode was lost')
        ready(child.stdout.fileno(), False, deadline)
        if os.read(child.stdout.fileno(), 1):
            raise RuntimeError('worker emitted trailing data')
        child.wait(timeout=max(.01, deadline-time.monotonic()))
        diagnostics=child.stderr.read(65537)
        if child.returncode or len(diagnostics)>65536:
            raise RuntimeError('packaged worker exit/diagnostics failed')
        return dict(format=format_name, raw_sha256=sha(raw), outcome=result['outcome'],
                    units=len(result['units']), coverage=result['coverage'], installed_limits=ack)
    finally:
        # Only this verifier's newly created process group is owned here.
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
        child.wait()
        for stream in (child.stdin,child.stdout,child.stderr):
            if stream is not None:
                stream.close()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app',type=pathlib.Path,required=True)
    parser.add_argument('--payload-dir',type=pathlib.Path,required=True)
    parser.add_argument('--fixtures',type=pathlib.Path,default=pathlib.Path('crates/qboot-extract-worker/tests/fixtures'))
    parser.add_argument('--output',type=pathlib.Path,required=True)
    args=parser.parse_args()
    manifest=json.loads(bounded(args.payload_dir/'manifest.json',4096))
    payload=bounded(args.payload_dir/'worker',67108864)
    if sha(payload)!=manifest['executable_sha256'] or len(payload)!=manifest['bytes']:
        raise RuntimeError('prepared payload digest/size differs')
    with open(args.app,'rb') as stream, mmap.mmap(stream.fileno(),0,access=mmap.ACCESS_READ) as application:
        offset=application.find(payload)
        if offset<0 or application.find(payload,offset+1)>=0:
            raise RuntimeError('app does not contain exactly one complete prepared payload')
        embedded=application[offset:offset+len(payload)]
        app_sha=sha(application)
    with tempfile.TemporaryDirectory(prefix='qboot-packaged-extractor-') as directory:
        worker=pathlib.Path(directory)/'worker'
        worker.write_bytes(embedded);worker.chmod(0o500)
        results=[job(worker,bounded(args.fixtures/name,33554432),format_name) for name,format_name in [('two-page-unicode.pdf','pdf'),('simple.docx','docx')]]
    report=dict(application=str(args.app),application_sha256=app_sha,
                embedded_offset=offset,executable_sha256=sha(embedded),prepared_manifest=manifest,jobs=results,
                limitation='Proves embedded payload and real worker protocol, not GUI interaction or an OS sandbox.')
    args.output.write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps(dict(application_sha256=app_sha,worker_sha256=sha(embedded),jobs=len(results))))


if __name__=='__main__':
    main()
