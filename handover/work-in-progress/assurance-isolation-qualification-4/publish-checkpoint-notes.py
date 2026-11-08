"""Update handover entry points only after complete source-bound qualification."""
from pathlib import Path
import json

out = Path(__file__).resolve().parent
root = out.parents[2]
q = json.loads((out / 'qualification.json').read_text())
n = json.loads((out / 'native-validation.json').read_text())
assert q['source_inputs'] == 797 and q['independent_current_guard_proof_count'] == 12
assert not q['M11_complete']
summary = f'''Latest verified checkpoint: exact subject-specific guard fixture results and
bounded assurance-planning inputs pass full CI in {q['ci_seconds']:.1f}s against
{q['source_inputs']} unchanged source/configuration inputs. Both 523-test core runs
pass ({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), with 23
native guard/audit controls per pass, {q['ui_unit_tests']} UI tests and
{q['browser_and_performance_tests']} browser/performance checks. Keypress p95 is
{q['keypress_p95_ms']:g}ms; scrolling is {q['scroll_fps']:.2f}fps with at most
{q['maximum_dom_rows']} DOM rows. The {n['bundle_mib']:.2f}MiB macOS app passes strict
local ad-hoc signature verification and actual app-embedded PDF/DOCX extraction.

Guard trials retain the exact admitted classification for each production path.
Every mapped fixture must receive its proposed result, both when running the trial
and when checking later satisfaction. One detected negative cannot hide a second
missed negative, and matching totals cannot hide rejection of the wrong file.
Both genuine regressions failed before implementation; an actual comparison
mutation makes those two oracles fail while the valid two-negative control passes.
Rejected expectations retain their real process output and stop remaining cases.
Fixture roles still need independent semantic/applicability review before promotion.

Read-only assurance-planning inputs bind one exact retained feature design/task
version to observed canonical skills and guards. They carry complete skill text,
the original mixed approved/observed feature sources and engine-enumerated planned
write surfaces. Planned paths are not actual production scan subjects. Selection
and coverage stay unclassified, and missing registries remain explicit. Registry
or skill edits invalidate held inputs; fresh observation cannot silently rebase the
retained task proposal. The packet refuses more than 6,000 estimated tokens or
256KiB, counting repeated populations before constructing the full JSON, without
truncation. This packet estimate does not establish complete serialized author,
reviewer, repair or dispute request budgets. Those assurance model calls are not
implemented here, and no guard selection, approval or execution is inferred.

All seven feature-task tests pass, including missing registries, complete skill
text, lower token budgets, the hard cap, repeated byte populations and stale source
refusal without state/ID writes. Three actual-source packet mutations fail their
independent controls. Twelve current-source guard mutations are checked against
their exact restored bytes. All 45 UI fixture exports differ only in SHA text or
hash-key ordering; {q['reviewed_changed_screenshots']} Sources screenshots were
inspected as exact RGB hash-text deltas before CI. Assertions, masks and tolerances
are unchanged.

The confined standalone Python backend, strict canonical registry/protocol
observation and immutable binary-output audit history remain covered. Guard inputs
are OS read-only, private scratch is writable and subprocesses are denied. Unknown
runtimes or ineffective confinement stop without an unrestricted fallback. The
desktop does not embed/activate the check launcher or approve runtime/service setup;
there is no qualified general compiler/process-tree backend. Historical archives
remain unverified data, not reusable live proof or guard/plan approval.

M11 remains open. Next are assurance proposal author/reviewer/repair calls,
independent skill/guard/fixture review and applicability, planned-subject ownership,
exact feature-plan approval/publication, complete bounded execution packets and
dependency outputs, serial execution and as-built/sprint review/close. Complete
typed intake/lifecycle/cited synthesis and real intent-to-whole-feature local-Qwen
qualification remain. Production generation and typed activation stay off; the
original SMTP pilot stays stopped. Accepted Qwen helper count remains six; no new
real-Qwen helper or whole-feature success is claimed. This package does not qualify
native GUI interaction, Linux/Windows desktop or distribution signing.

The earlier qualification-2 worker-start failures remain preserved and their cause
is unestablished. No extraction assertion/deadline was weakened. The passing whole
run above excluded concurrent development builds/tests. Push, merge, tag and a
refreshed transfer bundle remain separate actions.
'''
paths = ['HANDOVER.md', 'handover/CLAUDE-TRANSFER.md',
         'handover/M11-EXECUTION-PLAN.md', 'handover/M11-REPORT.md']
for name in paths:
    p = root / name
    s = p.read_text()
    if name.endswith('M11-EXECUTION-PLAN.md'):
        a = s.index('Unqualified continuation after `353dcda`:')
        b = s.index('Latest verified checkpoint:', a)
        s = s[:a] + s[b:]
    s = s.replace('Latest verified checkpoint:', 'Previous verified checkpoint:', 1)
    title, rest = s.split('\n', 1)
    link = ('handover/' if name == 'HANDOVER.md' else '') + 'work-in-progress/assurance-isolation-qualification-4/qualification.json'
    p.write_text(title + '\n\n' + summary + '\nSee the [qualification](' + link + ').\n' + rest)
print(json.dumps({'updated': paths, 'M11_complete': False}))
