#!/bin/bash
# Builds dist/Metal-Unfatigued-Setup.exe and dist/latest.txt, the files of a
# release. Needs Rust with the
# i686-pc-windows-gnu target, MinGW-w64, and curl the first time.
set -euo pipefail
cd "$(dirname "$0")/.."

# GLIDEVK=file builds with a GlideVK that is not released yet, for testing.
glidevk=vendor/glidevk.dll
url=https://github.com/adrianlungu/GlideVK/releases/download/v0.1.4/glide2x.dll
sum=57a9e3f7b0cda6bdcca8af442faec30835e1e5213f772fff7e82de3a4c8bc9d3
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
setup=Metal-Unfatigued-Setup.exe
cp "target/$target/release/metal-unfatigued-setup.exe" "dist/$setup"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
# What installed copies read to find out whether there is a newer version.
echo "$version $(shasum -a 256 "dist/$setup" | cut -d ' ' -f 1)" > dist/latest.txt
ls -l dist
