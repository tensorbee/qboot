#!/bin/bash
# Unsigned development package without Finder/AppleScript automation.
set -euo pipefail
project_root=$(cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_root"
pnpm tauri build --bundles app --no-sign --ci
release_version=$(python3 -c 'import json; print(json.load(open("crates/qboot-app/tauri.conf.json"))["version"])')
package_stage=$(mktemp -d "${TMPDIR:-/tmp}/qboot-package.XXXXXX")
trap 'rm -rf -- "$package_stage"' EXIT
ditto target/release/bundle/macos/qboot.app "$package_stage/qboot.app"
ln -s /Applications "$package_stage/Applications"
package_output="target/release/bundle/dmg/qboot_${release_version}_aarch64-unsigned.dmg"
mkdir -p -- "$(dirname -- "$package_output")"
# hdiutil refuses an existing output: never silently replace a reviewed package.
hdiutil create -volname qboot -srcfolder "$package_stage" -format UDZO "$package_output"
hdiutil verify "$package_output"
shasum -a 256 "$package_output" > "$package_output.sha256"
printf 'Verified unsigned development package: %s\n' "$package_output"
