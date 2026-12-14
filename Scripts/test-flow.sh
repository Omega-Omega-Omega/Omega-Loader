#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
folder="$(mktemp -d "${TMPDIR:-/tmp}/omega-flow.XXXXXXXX")"
trap 'rm -rf "$folder"' EXIT
xcrun swiftc -parse-as-library -swift-version 6 -target "$(uname -m)-apple-macos14.0" \
    App/Installer.swift App/Recovery.swift Tests/Flow.swift -o "$folder/check"
"$folder/check"
