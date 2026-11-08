"""Every exported fixture must match HEAD except SHA strings and keyed order."""
from pathlib import Path
import hashlib
import json
import re
import subprocess

out = Path(__file__).resolve().parent
root = out.parents[2]
path = "app/src/ipc/fixtures.gen.ts"
before = subprocess.check_output(["git", "show", "HEAD:" + path], cwd=root, text=True)
after = (root / path).read_text()
def parse(text):
    decoder = json.JSONDecoder()
    result = {}
    for match in re.finditer(r"^export const (\w+):[^\n]* = ", text, re.M):
        value, end = decoder.raw_decode(text, match.end())
        assert text[end:end+1] == ";"
        assert match[1] not in result
        result[match[1]] = value
    return result
def normalize(value):
    if isinstance(value, str):
        return re.sub(r"[a-f0-9]{64}", "<sha256>", value)
    if isinstance(value, list):
        return [normalize(item) for item in value]
    if isinstance(value, dict):
        return sorted([(normalize(k), normalize(v)) for k, v in value.items()], key=lambda p: json.dumps(p, sort_keys=True))
    return value
old, new = parse(before), parse(after)
assert len(old) == len(new) == 45
assert normalize(old) == normalize(new), "A fixture changed beyond SHA text or hash-keyed order"
result = {
    "baseline": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
    "exports": len(new),
    "differences": "SHA256 text and hash-keyed ordering only; every other recursive value matches",
    "fixtureSha256": hashlib.sha256((root / path).read_bytes()).hexdigest(),
}
(out / "fixture-audit.json").write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result))
