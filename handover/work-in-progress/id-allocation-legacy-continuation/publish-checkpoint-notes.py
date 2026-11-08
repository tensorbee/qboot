"""Publish only a completed qualification, keeping historical evidence intact."""
from pathlib import Path
import json

out = Path(__file__).resolve().parent
root = out.parents[2]
q = json.loads((out / "qualification.json").read_text())
n = json.loads((out / "native-validation.json").read_text())
assert q["mismatches"] == [] and q["M11_complete"] is False
title = "Latest verified checkpoint: complete ID-allocation guards and local transport controls"
paragraph = f"""{title}
pass full CI in {q['ci_seconds']:.1f}s against {q['source_inputs']} matching source/configuration inputs
({q['core_unit_tests']} core unit, {q['ui_unit_tests']} UI, {q['browser_and_performance_tests']} browser/performance checks; keypress p95
{q['keypress_p95_ms']:g} ms, scroll {q['scroll_fps']:.2f} fps). The {n['bundle_mib']:.2f} MiB macOS app passes strict local
signature verification and real embedded PDF/DOCX jobs. Imported counters refuse
before model calls while unanchored legacy projects retain inferred IDs; exhausted namespaces stop without publication or pointless
repair. Complete author/critic populations are checked together and unchanged
retries retain their actual review. Empty rounds, existing story identities and
ADR redrafts still work at full counters. An independent actual-file guard
mutation reaches the mock model and fails its oracle; exact source bytes are
restored. Real local Git/archive controls preserve strict provenance and expose
Git's directory/mode loss. Retained Sprint 0 proposals obey the same fixed-width
checks as new publication, with genuine historical-review refusal controls.
No product restore/export action is implemented.
See the [allocation and transport qualification](LINK).
Production generation/typed activation stays off; M11 remains open. The copied
project restoration flow choice remains pending. Next are lifecycle successors,
typed intake/event-aware analysis, cited synthesis and guarded feature execution.
No new real-Qwen helper or whole-feature qualification is claimed.
"""
for path in [root / "HANDOVER.md", root / "handover/CLAUDE-TRANSFER.md",
             root / "handover/M11-EXECUTION-PLAN.md", root / "handover/M11-REPORT.md"]:
    text = path.read_text()
    if title in text:
        continue
    text = text.replace("Latest verified checkpoint: complete selected-finding", "Earlier verified checkpoint: complete selected-finding", 1)
    heading, rest = text.split("\n", 1)
    link = "work-in-progress/id-allocation-legacy-continuation/qualification.json"
    if path.name == "HANDOVER.md":
        link = "handover/" + link
    path.write_text(heading + "\n\n" + paragraph.replace("LINK", link) + "\n" + rest.lstrip("\n"))
with (out / "README.md").open("a") as f:
    f.write(f"\nFinal qualification supersedes earlier pending statements for these exact inputs:\nfull CI passes in {q['ci_seconds']:.1f}s, including both {q['core_unit_tests']}-unit core passes\n({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), {q['ui_unit_tests']} UI and {q['browser_and_performance_tests']} browser/performance\nchecks. All {q['source_inputs']} source/configuration hashes match after native validation.\nThe {n['bundle_mib']:.2f} MiB macOS app passes strict local ad-hoc signature and real\nembedded PDF/DOCX jobs. Keypress p95 is {q['keypress_p95_ms']:g} ms; scroll is\n{q['scroll_fps']:.2f} fps with at most {q['maximum_dom_rows']} DOM rows. Read the JSON\nqualification files for exact hashes and limits. Production activation, product\nrestoration/export, whole-feature Qwen proof and M11 remain open.\n")
print("Updated four curated handovers and the allocation continuation record.")
