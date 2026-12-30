#!/bin/sh
# Installs for the current user only. PREFIX changes the destination.
set -eu
cd "$(dirname "$0")"
prefix="${PREFIX:-$HOME/.local}"
name=mouse-control-center

cargo build --release --locked
install -Dm755 "target/release/$name" "$prefix/bin/$name"
install -Dm644 "data/$name.desktop" "$prefix/share/applications/$name.desktop"
install -Dm644 "data/$name.svg" "$prefix/share/icons/hicolor/scalable/apps/$name.svg"

echo "Installed in $prefix"
command -v "$name" >/dev/null || echo "Add $prefix/bin to your PATH, or the menu entry will not start."
