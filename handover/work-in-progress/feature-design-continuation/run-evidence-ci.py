"""Run real, unmodified xtask CI; defer only browser launch until probes finish."""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

root = Path.cwd()
out = root / 'handover/work-in-progress/feature-design-continuation'
results = root / 'handover/research/qwen-feature-evidence-admission-v5-20261107/process-results.json'
real_pnpm = shutil.which('pnpm')
assert real_pnpm, 'real pnpm is required'
wrapper_code = '''#!/usr/bin/env python3
import json, os, pathlib, sys, time
args = sys.argv[1:]
if args == ['-C', 'app', 'e2e']:
    print('[validation scheduling] Waiting for both serial Qwen probes before real pnpm e2e.', flush=True)
    until = time.monotonic() + 1800
    while True:
        try:
            rows = json.loads(pathlib.Path(RESULTS).read_text())
            done = {row['case'] for row in rows} == {'sparse', 'settled'}
        except (OSError, ValueError, KeyError, TypeError):
            done = False
        if done:
            break
        if time.monotonic() >= until:
            raise SystemExit('Model-probe wait expired; browser checks were NOT run.')
        time.sleep(5)
    print('[validation scheduling] Both probes finished; executing real pnpm with unchanged arguments.', flush=True)
os.execv(REAL_PNPM, [REAL_PNPM, *args])
'''
wrapper_code = wrapper_code.replace('RESULTS', repr(str(results))).replace('REAL_PNPM', repr(real_pnpm))
staging = Path(tempfile.mkdtemp(prefix='qboot-quiet-ci-', dir='/private/tmp'))
try:
    wrapper = staging / 'pnpm'
    wrapper.write_text(wrapper_code)
    wrapper.chmod(0o755)
    env = os.environ.copy()
    env['RUSTUP_TOOLCHAIN'] = 'stable'
    env['PATH'] = str(staging) + ':/private/tmp/qboot-continuation-tools/bin:' + env['PATH']
    with (out / 'evidence-admission-full-ci.log').open('x') as log:
        result = subprocess.run(['cargo', 'xtask', 'ci'], env=env, stdout=log, stderr=subprocess.STDOUT)
    status = result.returncode
finally:
    shutil.rmtree(staging)
(out / 'evidence-admission-ci-orchestration.json').write_text(json.dumps({
    'real_pnpm': real_pnpm,
    'real_pnpm_version': subprocess.check_output([real_pnpm, '--version'], text=True).strip(),
    'wrapper_source': wrapper_code,
    'wrapper_sha256': hashlib.sha256(wrapper_code.encode()).hexdigest(),
    'purpose': 'Scheduling only: every invocation delegates to the real executable with unchanged arguments. Only e2e waits for both serial probes. No tests, assertions, masks or tolerances are removed or changed.',
    'xtask_ci_exit': status,
    'temporary_wrapper_removed': not staging.exists(),
}, indent=2) + '\n')
print('Real xtask CI exit:', status)
sys.exit(status)
