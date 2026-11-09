"""Check tool availability, then the original resource inventory guards before full CI."""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import sys
import unittest
from types import SimpleNamespace

REQUIRED = ("cargo", "cargo-insta", "rustc", "pnpm", "codesign")
PROBES = (("cargo", "--version"), ("rustc", "--version", "--verbose"),
          ("cargo", "insta", "--version"), ("cargo", "fmt", "--version"),
          ("cargo", "clippy", "--version"), ("pnpm", "--version"))


def inspect_tools(which, probe):
    paths = {name: which(name) for name in REQUIRED}
    missing = [name for name, path in paths.items() if not path]
    if missing:
        raise RuntimeError("Missing CI prerequisites: " + ", ".join(missing))
    versions = []
    for argv in PROBES:
        result = probe(argv)
        if result.returncode:
            raise RuntimeError("CI prerequisite probe failed: " + " ".join(argv))
        if argv == ("cargo", "insta", "--version") and "1.49.0" not in result.stdout:
            raise RuntimeError("This qualification pins cargo-insta 1.49.0")
        versions.append({"argv": argv, "stdout": result.stdout.strip(),
                         "stderr": result.stderr.strip()})
    return {"paths": paths, "versions": versions}


class Controls(unittest.TestCase):
    def test_missing_tool_prevents_every_probe(self):
        calls = []
        with self.assertRaisesRegex(RuntimeError, "Missing CI prerequisites: cargo-insta"):
            inspect_tools(lambda name: None if name == "cargo-insta" else "/tool/" + name,
                          lambda argv: calls.append(argv))
        self.assertEqual(calls, [])

    def test_failed_probe_stops_later_probes(self):
        calls = []

        def probe(argv):
            calls.append(argv)
            return SimpleNamespace(returncode=1, stdout="", stderr="unavailable")

        with self.assertRaisesRegex(RuntimeError, "probe failed: cargo --version"):
            inspect_tools(lambda name: "/tool/" + name, probe)
        self.assertEqual(calls, [("cargo", "--version")])

    def test_valid_tools_and_pinned_version_are_admitted(self):
        def probe(argv):
            return SimpleNamespace(returncode=0, stdout="cargo-insta 1.49.0", stderr="")

        result = inspect_tools(lambda name: "/tool/" + name, probe)
        self.assertEqual(len(result["versions"]), len(PROBES))
        with self.assertRaisesRegex(RuntimeError, "pins cargo-insta 1.49.0"):
            inspect_tools(lambda name: "/tool/" + name,
                          lambda argv: SimpleNamespace(returncode=0, stdout="other", stderr=""))


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        unittest.main(argv=[sys.argv[0]])
    else:
        assert len(sys.argv) == 1
        out = Path(__file__).resolve().parent
        root = out.parents[2]
        env = dict(os.environ, RUSTUP_TOOLCHAIN="stable")

        def probe(argv):
            return subprocess.run(argv, cwd=root, env=env, capture_output=True,
                                  text=True, timeout=30)

        result = inspect_tools(shutil.which, probe)
        binary = Path(result["paths"]["cargo-insta"])
        result["cargo_insta_sha256"] = hashlib.sha256(binary.read_bytes()).hexdigest()
        inventories = [
            ["cargo", "test", "-q", "-p", "qboot-core", "--lib", "assets::tests::prompt_list_matches_assets", "--", "--exact"],
            ["cargo", "test", "-q", "-p", "qboot-model", "--lib", "schema::tests::builtin_list_matches_assets", "--", "--exact"],
            ["cargo", "xtask", "schemas", "--check"],
        ]
        for argv in inventories:
            subprocess.run(argv, cwd=root, env=env, check=True)
        result["resource_inventory_checks"] = inventories
        result["scope"] = "Tool availability/version plus original prompt/schema inventory and mirror checks. Complete CI/native work follows separately."
        with (out / "tool-preflight.json").open("x") as file:
            json.dump(result, file, indent=2)
            file.write("\n")
        print(json.dumps(result))
