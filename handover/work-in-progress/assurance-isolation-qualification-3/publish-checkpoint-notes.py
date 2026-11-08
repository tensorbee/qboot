"""Publish checkpoint notes only after complete source-bound qualification exists."""
from pathlib import Path
import json
out=Path(__file__).resolve().parent;root=out.parents[2]
q=json.loads((out/'qualification.json').read_text());native=json.loads((out/'native-validation.json').read_text());assert q['source_inputs']==796 and not q['M11_complete']
summary=f'''Latest verified checkpoint: canonical assurance observation, confined standalone
guard trials and immutable audit history pass full CI in {q['ci_seconds']:.1f}s
against {q['source_inputs']} unchanged source/configuration inputs. Both
{q['core_unit_tests']}-test core passes succeed ({q['core_pass_seconds'][0]:.2f}s /
{q['core_pass_seconds'][1]:.2f}s), with 20 native guard/audit controls per pass,
{q['ui_unit_tests']} UI and {q['browser_and_performance_tests']} browser/performance
checks. Keypress p95 is {q['keypress_p95_ms']:g} ms; scroll is
{q['scroll_fps']:.2f} fps with at most {q['maximum_dom_rows']} DOM rows. The
{native['bundle_mib']:.2f} MiB macOS app passes strict local ad-hoc signature
verification and real app-embedded PDF/DOCX extraction jobs.

Canonical skill/guard registries bind actual text, scripts, requirement traces,
permission/content versions and nonempty disjoint subject/proof populations.
Missing or unclassified assurance stays unresolved. Exact argv capture preserves
binary bytes and real process endings. Scan admission requires the original nonce,
manifest, complete population, nonzero checks and matching classifications/status.
A crash or unknown classification is not negative proof.

The native macOS standalone Python boundary uses a disposable explicit-file copy,
required read-only runtime/system files and separately granted exact localhost TCP
ports. It closes inherited handles, clears inherited environment, installs checked
limits and tests effective confinement before every script. Guard inputs are OS
read-only; private runtime scratch remains writable. Subprocesses are denied.
Unknown runtimes or failed enforcement stop with no unrestricted fallback. This
adapter does not provide a general compiler/process-tree backend, and the desktop
does not yet embed/activate its check launcher or approve runtime/service setup.

Finite self-test/positive/negative trials preserve production paths and identical
scan commands without revealing expected case roles. Every positive fixture needs
an actually passing case. Guard writes to inputs, always-passing checkers,
unclassified/crashed scans, missing cases and stale source/runtime evidence cannot
satisfy those controls. Eight actual-source mutations fail independent oracles;
source bytes are restored exactly. All 45 fixture exports differ only in hashes or
hash-key ordering; eleven changed Sources screenshots were inspected as exact RGB
hash-only deltas before CI. Assertions, masks and tolerances are unchanged.

Private immutable trial archives retain exact binary stdout/stderr, manifests,
version hashes, boundary observations, rejected/unavailable work and unrun cases.
The historical reader returns unverified data, not a live proof, guard promotion
or plan approval. Independent applicability and semantic/fixture review, trusted
proof reuse and exact feature-plan authority remain separate work.
Current finite trials match the overall case classification; an aggregate Fail
does not establish detection or correct attribution of every negative input.
Independent subject/rule expectations are required before guard promotion.

Qualification-2 retained both passing core runs but failed two unchanged document
worker-start barrier tests. Both exact focused reruns passed, including CI flags
and core TS features. The cause remains unestablished; the complete passing run
above excluded concurrent development builds/tests. Original failure output is
retained. No extraction deadline or assertion was changed.

M11 remains open. Feature plan approval/publication, complete bounded execution
packets and dependency outputs, evolving reviewed skills/guards, qualified general
execution, as-built evidence and sprint review/close remain required. Complete
typed intake/lifecycle and cited synthesis are still pending. Production generation
and typed activation stay off; the original SMTP pilot stays stopped. Accepted
Qwen helper count stays six; there is no new real-Qwen or whole-feature success.
This does not qualify native GUI interaction, Linux/Windows desktop or distribution
signing. Push/merge/tag and a refreshed transfer bundle remain separate actions.
'''
paths=['HANDOVER.md','handover/CLAUDE-TRANSFER.md','handover/M11-EXECUTION-PLAN.md','handover/M11-REPORT.md']
for name in paths:
 p=root/name;s=p.read_text()
 if name.endswith('M11-EXECUTION-PLAN.md'):
  a=s.index('Unqualified continuation after `6173b4e`:');b=s.index('Latest verified checkpoint:',a);s=s[:a]+s[b:]
 s=s.replace('Latest verified checkpoint:','Previous verified checkpoint:',1)
 title,rest=s.split('\n',1)
 link='handover/work-in-progress/assurance-isolation-qualification-3/qualification.json' if name=='HANDOVER.md' else 'work-in-progress/assurance-isolation-qualification-3/qualification.json'
 p.write_text(title+'\n\n'+summary+'\nSee the [qualification]('+link+') and the source-bound handover/research notes for the next units.\n'+rest)
print(json.dumps({'updated':paths,'M11_complete':False}))
