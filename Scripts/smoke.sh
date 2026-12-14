#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app="${1:-../Omega Loader.app}"
codesign --verify --deep --verbose=2 "$app"
stage="$(mktemp -d "${TMPDIR:-/tmp}/omega-smoke.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
contents="$stage/Omega Loader.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$app/Contents/Info.plist" "$contents/"
cp "$app/Contents/MacOS/omega-loader-engine" "$contents/MacOS/"
cp "$app/Contents/Resources/Omega-Store.ipa" "$contents/Resources/"
xcrun swiftc -parse-as-library -swift-version 6 -target "$(uname -m)-apple-macos14.0" \
    App/Installer.swift Tests/Smoke.swift -o "$contents/MacOS/Omega Loader"
"$contents/MacOS/Omega Loader"
helper="$contents/MacOS/omega-loader-engine"
if "$helper" sideload unrelated.ipa > "$stage/invalid"; then exit 1; fi
grep -q '"reason":"stopped"' "$stage/invalid"
for op in local-check local-install local-pair local-update; do
    if "$helper" "$op" > "$stage/invalid"; then exit 1; fi
    grep -q '"reason":"stopped"' "$stage/invalid"
done
printf 'tampered' >> "$contents/Resources/Omega-Store.ipa"
if "$helper" check > "$stage/error"; then exit 1; fi
grep -q '"reason":"payload"' "$stage/error"
echo "Unknown operations and a modified IPA both rejected."
