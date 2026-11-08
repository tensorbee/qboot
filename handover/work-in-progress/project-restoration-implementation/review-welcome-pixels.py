"""Retain exact source images; thumbnails are diagnostics, never test masks."""
from pathlib import Path
import hashlib
import io
import json
import subprocess
from PIL import Image, ImageChops, ImageDraw

out = Path(__file__).resolve().parent
root = out.parents[2]
names = ["welcome-large", "welcome-small", "welcome-tensorbee-light", "welcome-high-contrast"]
retained = out / "reviewed-welcome-images"
retained.mkdir(exist_ok=True)
sheet = Image.new("RGB", (1440, 1040), "#cccccc")
draw = ImageDraw.Draw(sheet)
result = []
for index, name in enumerate(names):
    path = f"app/e2e/__screenshots__/visual.spec.ts/{name}.png"
    original = subprocess.check_output(["git", "show", "HEAD:" + path], cwd=root)
    actual = (root / path).read_bytes()
    before = Image.open(io.BytesIO(original)).convert("RGB")
    after = Image.open(io.BytesIO(actual)).convert("RGB")
    assert before.size == after.size
    delta = ImageChops.difference(before, after)
    (retained / (name + "-expected.png")).write_bytes(original)
    (retained / (name + "-actual.png")).write_bytes(actual)
    delta.save(retained / (name + "-rgb-difference.png"))
    thumb = after.copy()
    thumb.thumbnail((710, 480))
    x, y = (index % 2) * 720, (index // 2) * 520
    draw.text((x + 5, y + 4), name + " | actual", fill="black")
    sheet.paste(thumb, (x, y + 24))
    result.append({"path": path, "size": list(after.size), "changedBox": list(delta.getbbox()), "actualSha256": hashlib.sha256(actual).hexdigest()})
sheet.save(out / "welcome-contact.png")
(out / "welcome-pixel-audit.json").write_text(json.dumps({"comparison": "Exact RGB against HEAD, all raw bytes retained; new explicit action and resulting vertical layout", "images": result}, indent=2) + "\n")
print(json.dumps({"reviewedWelcomeImages": len(result)}))
