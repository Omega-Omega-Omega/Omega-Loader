#!/bin/bash
# Build only on macOS. No network activity outside dependency resolution.
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo "Requires macOS." >&2; exit 1; }
cd "$(dirname "$0")/.."
ipa="${1:-../Omega-Store.ipa}"
destination="${2:-../Omega Loader.app}"
[[ -s "$ipa" && -f "$ipa" ]] || { echo "Build Omega-Store.ipa first." >&2; exit 1; }
[[ "$destination" == */"Omega Loader.app" && ! -L "$destination" ]] ||
    { echo "Output must be a path ending in /Omega Loader.app" >&2; exit 1; }
if [[ -e "$destination" ]]; then
    [[ -f "$destination/Contents/Info.plist" && "$(plutil -extract CFBundleIdentifier raw "$destination/Contents/Info.plist")" == "com.omega.loader" ]] ||
        { echo "Refusing to replace an unrelated destination." >&2; exit 1; }
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/Engine/target}"
export OMEGA_STORE_SHA256="$(shasum -a 256 "$ipa" | cut -d' ' -f1)"
[[ "${#OMEGA_STORE_SHA256}" -eq 64 ]]
stage="$(mktemp -d "${TMPDIR:-/tmp}/omega-build.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
app="$stage/Omega Loader.app"
bin="$app/Contents/MacOS"
resources="$app/Contents/Resources"
mkdir -p "$bin" "$resources" "$stage/icons"
cargo test --release --locked --manifest-path Engine/Cargo.toml
cargo build --release --locked --manifest-path Engine/Cargo.toml
engine="$CARGO_TARGET_DIR/release/omega-loader-engine"
if [[ "${UNIVERSAL:-0}" == 1 ]]; then
    case "$(uname -m)" in
        arm64) other=x86_64-apple-darwin ;;
        x86_64) other=aarch64-apple-darwin ;;
        *) exit 1 ;;
    esac
    cargo build --release --locked --target "$other" --manifest-path Engine/Cargo.toml
    xcrun lipo -create "$engine" "$CARGO_TARGET_DIR/$other/release/omega-loader-engine" -output "$bin/omega-loader-engine"
else
    cp "$engine" "$bin/"
fi
cp App/Info.plist "$app/Contents/"
cp Assets/OmegaStore*.png "$resources/"
cp "$ipa" "$resources/Omega-Store.ipa"
cp LICENSE "$resources/iLoader-LICENSE.txt"
cp Assets/LocSim-LICENSE.txt "$resources/Omega-Icons-LICENSE.txt"
cp Assets/README.md "$resources/Omega-Icons-Notice.txt"
cp LICENSE-BRANDING "$resources/iLoader-Branding.txt"
cp Engine/vendor/isideload/LICENSE "$resources/iSideload-LICENSE.txt"
if [[ -f ../Omega-Store/LICENSE ]]; then cp ../Omega-Store/LICENSE "$resources/Omega-Store-LICENSE.txt"; fi
xcrun actool --app-icon OmegaLoader --standalone-icon-behavior all --target-device mac --platform macosx \
    --minimum-deployment-target 14.0 --output-partial-info-plist "$stage/icons/Info.plist" \
    --compile "$stage/icons" --output-format human-readable-text "$PWD/Assets/OmegaLoader.icon"
cp "$stage/icons/Assets.car" Assets/OmegaLoader.icns "$resources/"
compile_ui() {
    xcrun swiftc -O -parse-as-library -swift-version 6 -target "$1-apple-macos14.0" App/*.swift -o "$2"
}
if [[ "${UNIVERSAL:-0}" == 1 ]]; then
    compile_ui arm64 "$stage/ui-arm64"
    compile_ui x86_64 "$stage/ui-x86"
    xcrun lipo -create "$stage/ui-arm64" "$stage/ui-x86" -output "$bin/Omega Loader"
else
    compile_ui "$(uname -m)" "$bin/Omega Loader"
fi
codesign --force --sign - --identifier com.omega.loader.engine "$bin/omega-loader-engine"
codesign --force --sign - "$app"
codesign --verify --strict --deep --verbose=2 "$app"
"$bin/omega-loader-engine" check
mkdir -p "$(dirname "$destination")"
archive="$(dirname "$destination")/Omega-Loader-macOS.zip"
ditto -c -k --norsrc --noextattr --keepParent "$app" "$stage/loader.zip"
ditto -x -k "$stage/loader.zip" "$stage/verify"
codesign --verify --strict --deep "$stage/verify/Omega Loader.app"
cmp "$ipa" "$stage/verify/Omega Loader.app/Contents/Resources/Omega-Store.ipa"
if [[ -d "$destination" ]]; then mv "$destination" "$stage/previous.app"; fi
if ! mv "$app" "$destination"; then
    if [[ -d "$stage/previous.app" ]]; then mv "$stage/previous.app" "$destination"; fi
    exit 1
fi
mv -f "$stage/loader.zip" "$archive"
printf 'Built %s\nPinned Omega Store SHA-256 %s\n' "$destination" "$OMEGA_STORE_SHA256"
