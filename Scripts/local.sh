#!/bin/bash
# Optional private development tool. Only use an already Apple-signed Omega Store app.
# No Apple login, private-key export or profile generation is performed here.
set -euo pipefail
umask 077
[[ "$(uname -s)" == Darwin ]] || exit 1
mode="${1:-}"
app="${2:-}"
usage() {
    echo "Usage: Scripts/local.sh check|install|pair|update OmegaStore.app [USB-token]" >&2
    echo "       Scripts/local.sh stage OmegaStore.app new-private-directory" >&2
    exit 2
}
case "$mode" in
    check) [[ $# == 2 ]] || usage ;;
    install|pair|update) [[ $# == 2 || $# == 3 ]] || usage ;;
    stage) [[ $# == 3 && ! -e "$3" ]] || usage ;;
    *) usage ;;
esac
[[ -d "$app" && ! -L "$app" && -f "$app/Info.plist" && -f "$app/embedded.mobileprovision" ]] || usage
if [[ -n "$(find "$app" -type l -print -quit)" ]]; then
    echo "Symbolic links are not supported in Omega Store." >&2
    exit 1
fi
root="$(cd "$(dirname "$0")/.." && pwd)"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/Engine/target}"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/OmegaLoader.XXXXXXXX")"
trap 'rm -rf "$tmp"' EXIT
helper="$tmp/omega-loader-xcode"
ipa="$tmp/Omega-Store-signed.ipa"
mkdir "$tmp/Payload"
ditto --norsrc --noextattr "$app" "$tmp/Payload/OmegaStore.app"
ditto -c -k --norsrc --noextattr --keepParent "$tmp/Payload" "$ipa"
export OMEGA_LOCAL_SHA256="$(shasum -a 256 "$ipa" | cut -d' ' -f1)"
[[ "${#OMEGA_LOCAL_SHA256}" == 64 ]]
cargo build --locked --release --features local-xcode --manifest-path "$root/Engine/Cargo.toml"
cp "$CARGO_TARGET_DIR/release/omega-loader-engine" "$helper"
/usr/bin/codesign --force --sign - --identifier com.omega.loader.xcode "$helper"
/usr/bin/codesign --verify --strict "$helper"
case "$mode" in
    stage)
        "$helper" local-check 3<"$ipa"
        mkdir -m 700 "$3"
        mv "$helper" "$ipa" "$3/"
        ;;
    check) "$helper" local-check 3<"$ipa" ;;
    install|pair|update)
        echo 'If retryTransfer appears, reconnect the same unlocked device and enter "retry" including the quotes.' >&2
        "$helper" "local-$mode" "${@:3}" 3<"$ipa"
        ;;
esac
