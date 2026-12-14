#!/bin/zsh
# Rebuild the editable documents, in-app artwork and comparison sheets.
# Always supply a new destination to preserve any hand edits.
set -euo pipefail
if (( $# != 1 )) || [[ -e "$1" ]]; then
    print -u2 'Usage: zsh build.zsh <new output directory>'
    exit 2
fi
out="${1:A}"
src="${0:A:h}"
ic="$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool"
[[ -x "$ic" ]] || { print -u2 "Icon Composer is missing from the selected Xcode installation."; exit 1; }
mkdir -p "$out"
scratch="$(mktemp -d "$out/.render.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
mkdir -p "$scratch/ios" "$scratch/mac" "$scratch/Previews"

node "$src/compose.mjs" "$out"
node "$src/compose.mjs" "$scratch/bleed" --bleed

compile_icon() {
    local product="$1" destination="$2"
    shift 2
    xcrun actool --app-icon "$product" --standalone-icon-behavior all --compile "$destination" \
      --output-partial-info-plist "$destination/Info.plist" --output-format human-readable-text \
      --errors --warnings --notices "$@" "$out/$product.icon"
    xcrun assetutil --info "$destination/Assets.car" > "$destination/assets.json"
    node -e 'const stacks = require(process.argv[1]).filter(a => a.AssetType === "IconImageStack")
             if (stacks.length < 3) throw Error("Missing icon stack renditions")' "$destination/assets.json"
}
compile_icon OmegaStore "$scratch/ios" --platform iphoneos --minimum-deployment-target 15.0 --target-device iphone --target-device ipad
compile_icon OmegaLoader "$scratch/mac" --platform macosx --minimum-deployment-target 13.0 --target-device mac
cp "$scratch/mac/OmegaLoader.icns" "$out"
iconutil -c iconset "$out/OmegaLoader.icns" -o "$scratch/mac.iconset"

export_icon() {
    local doc="$1" png="$2" platform="$3" style="$4" size="$5"
    local -a tint
    tint=()
    if [[ "$style" == Tinted* ]]; then tint=(--tint-color 0.59 --tint-strength 0.8); fi
    "$ic" "$doc" --export-image --output-file "$png" --platform "$platform" --rendition "$style" \
       --width "$size" --height "$size" --scale 1 --design-generation 27 "${tint[@]}" >/dev/null
}
for app in OmegaStore OmegaLoader; do
    platform=iOS
    if [[ "$app" == OmegaLoader ]]; then platform=macOS; fi
    export_icon "$out/Full Faces/${app}Face.icon" "$out/Full Faces/${app}Face.png" "$platform" Default 1024
    cp "$out/Full Faces/${app}Face.png" "$scratch/Previews/$app-Face.png"
    for style in Default Dark ClearLight ClearDark TintedLight TintedDark; do
        export_icon "$out/$app.icon" "$scratch/Previews/$app-$style.png" "$platform" "$style" 1024
        export_icon "$out/$app.icon" "$scratch/Previews/$app-$style-60.png" "$platform" "$style" 60
    done
    for style in Default Dark; do
        export_icon "$scratch/bleed/$app.icon" "$scratch/bleed/$app-$style.png" iOS "$style" 1280
    done
done
xcrun swift "$src/Square.swift" "$scratch/bleed" "$out"
xcrun swift "$src/Preview.swift" "$scratch/Previews" "$out"
print "Generated both icon sets in $out"
