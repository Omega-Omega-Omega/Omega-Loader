#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
out="$1"
mkdir -p "$out"
cp Assets/OmegaStore*.png "$out/"
xcrun swiftc -parse-as-library -swift-version 6 -target "$(uname -m)-apple-macos14.0" \
  App/Installer.swift App/StoreView.swift App/Recovery.swift Tests/Preview.swift -o "$out/preview"
"$out/preview" "$out"
