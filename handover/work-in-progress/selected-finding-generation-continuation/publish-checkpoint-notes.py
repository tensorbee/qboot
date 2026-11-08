"""Publish the completed checkpoint without rewriting historical evidence."""
from pathlib import Path
import json
out = Path(__file__).resolve().parent
root = out.parents[2]
q = json.loads((out / "qualification.json").read_text())
n = json.loads((out / "native-validation.json").read_text())
assert q["mismatches"] == [] and q["M11_complete"] is False
paragraph = f"""Latest verified checkpoint: complete selected-finding question publication passes
full CI in {q['ci_seconds']:.1f}s against {q['source_inputs']} matching source/configuration inputs
({q['core_unit_tests']} core unit, {q['ui_unit_tests']} UI, {q['browser_and_performance_tests']} browser/performance checks; keypress p95
{q['keypress_p95_ms']:g} ms, scroll {q['scroll_fps']:.2f} fps). The {n['bundle_mib']:.2f} MiB macOS app passes strict local
signature verification and real embedded PDF/DOCX jobs. Complete reviewer prompts
are copied without a new model call and retain explicit framework-selection
provenance, their actual source status, immutable originals and stable retries.
No accepted model review, candidate approval or layer transition is invented.
Independent dependency-binding mutation proves the retained-origin guard. See the
[selected-finding qualification](LINK).
Production generation/typed activation stays off; M11 remains open. Next are the
legacy volunteered-category route, lifecycle/transport, typed intake, cited
synthesis and guarded feature execution. No new real-Qwen whole-feature
qualification is claimed.
"""
for path in [root / "HANDOVER.md", root / "handover/CLAUDE-TRANSFER.md", root / "handover/M11-EXECUTION-PLAN.md", root / "handover/M11-REPORT.md"]:
    text = path.read_text()
    if "Latest verified checkpoint: complete selected-finding question publication" in text:
        continue
    text = text.replace("Latest verified checkpoint: complete test-list/task-card", "Earlier verified checkpoint: complete test-list/task-card", 1)
    heading, rest = text.split("\n", 1)
    link = "work-in-progress/selected-finding-generation-continuation/qualification.json"
    if path.name == "HANDOVER.md": link = "handover/" + link
    path.write_text(heading + "\n\n" + paragraph.replace("LINK", link) + "\n" + rest.lstrip("\n"))
with (out / "README.md").open("a") as f:
    f.write(f"\nFinal qualification supersedes earlier pending statements for these exact inputs:\nfull CI passes in {q['ci_seconds']:.1f}s, including both {q['core_unit_tests']}-unit core passes\n({q['core_pass_seconds'][0]:.2f}s / {q['core_pass_seconds'][1]:.2f}s), {q['ui_unit_tests']} UI and {q['browser_and_performance_tests']} browser/performance\nchecks. All {q['source_inputs']} frozen source/configuration hashes match after native validation.\nThe {n['bundle_mib']:.2f} MiB macOS app passes strict local ad-hoc signature and actual embedded\nPDF/DOCX jobs. Keypress p95 is {q['keypress_p95_ms']:g} ms; scroll is {q['scroll_fps']:.2f} fps with at most\n{q['maximum_dom_rows']} DOM rows. Read qualification.json/native-validation.json for exact hashes\nand limits. Production activation, whole-feature Qwen proof and M11 remain open.\n")
print("Updated four curated handovers and the selected-finding continuation record.")
