#!/bin/bash
# Builds dist/Metal Unfatigued Setup.exe. Needs Rust with the
# i686-pc-windows-gnu target, MinGW-w64, and curl the first time.
set -euo pipefail
cd "$(dirname "$0")/.."

# GLIDEVK=file builds with a GlideVK that is not released yet, for testing.
glidevk=vendor/glidevk.dll
url=https://github.com/adrianlungu/GlideVK/releases/download/v0.1.3/glide2x.dll
sum=0ce2192d7662316cae5c814fdc0caa04f527c2ff482f23331cba202dda29b3a9
if [ -n "${GLIDEVK:-}" ]; then
    export UNFATIGUED_GLIDEVK_FILE="$GLIDEVK"
else
    [ -f "$glidevk" ] || curl -fL --output "$glidevk" "$url"
    echo "$sum  $glidevk" | shasum -a 256 -c -
fi

target=i686-pc-windows-gnu
cargo build --release --target $target -p unfatigued-mod
export UNFATIGUED_MOD="$PWD/target/$target/release/unfatigued.dll"
cargo build --release --target $target -p unfatigued-setup
mkdir -p dist
cp "target/$target/release/metal-unfatigued-setup.exe" "dist/Metal Unfatigued Setup.exe"
ls -l dist
