#!/bin/bash
# Builds dist/Metal-Unfatigued-Setup.exe and dist/latest.txt, the files of a
# release. Needs Rust with the
# i686-pc-windows-gnu target, MinGW-w64, and curl the first time.
set -euo pipefail
cd "$(dirname "$0")/.."

# GLIDEVK=file builds with a GlideVK that is not released yet, for testing.
glidevk=vendor/glidevk.dll
url=https://github.com/adrianlungu/GlideVK/releases/download/v0.1.5/glide2x.dll
sum=9307b9ff0e3e85f4155fb3209caea32054411a9dd8b0b947ecceb0a1b33c48e2
if [ -n "${GLIDEVK:-}" ]; then
    export UNFATIGUED_GLIDEVK_FILE="$GLIDEVK"
else
    check() { echo "$sum  $glidevk" | shasum -a 256 -c -; }
    # Missing, or from an older GlideVK.
    check 2>/dev/null || { curl -fL --output "$glidevk" "$url" && check; }
fi

target=i686-pc-windows-gnu
cargo build --release --target $target -p unfatigued-mod
export UNFATIGUED_MOD="$PWD/target/$target/release/unfatigued.dll"
# fs:0x2c is Windows' own thread-local storage; see rust-toolchain.toml.
if [ "$(i686-w64-mingw32-objdump -d -M intel "$UNFATIGUED_MOD" | grep -c 'fs:0x2c')" != 0 ]; then
    echo "the mod uses the DLL's own TLS section, and would crash with some linkers" >&2
    exit 1
fi
cargo build --release --target $target -p unfatigued-setup
mkdir -p dist
setup=Metal-Unfatigued-Setup.exe
cp "target/$target/release/metal-unfatigued-setup.exe" "dist/$setup"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
# What installed copies read to find out whether there is a newer version.
echo "$version $(shasum -a 256 "dist/$setup" | cut -d ' ' -f 1)" > dist/latest.txt
ls -l dist
