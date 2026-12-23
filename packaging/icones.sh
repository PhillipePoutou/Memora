#!/usr/bin/env bash
# Régénère les icônes des paquets depuis le logo Écho Indigo, sur macOS (`iconutil`).
# Demande resvg : cargo install resvg --version 0.51.0 --locked
set -euo pipefail
cd "$(dirname "$0")/.."

logo=assets/logos/echo/indigo.svg
out=packaging/icons
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Windows et Linux : le logo occupe tout le carré.
for size in 16 32 48 64 128 256 512; do
  resvg --width "$size" --height "$size" "$logo" "$tmp/$size.png"
done
cp "$tmp/256.png" "$out/memora-256.png"
cp "$tmp/512.png" "$out/memora-512.png"

# macOS : la même image avec la marge habituelle du Dock.
sed 's/viewBox="0 0 256 256"/viewBox="-28 -28 312 312"/' "$logo" > "$tmp/mac.svg"
mkdir "$tmp/memora.iconset"
for size in 16 32 128 256 512; do
  resvg --width "$size" --height "$size" "$tmp/mac.svg" "$tmp/memora.iconset/icon_${size}x${size}.png"
  double=$((size * 2))
  resvg --width "$double" --height "$double" "$tmp/mac.svg" "$tmp/memora.iconset/icon_${size}x${size}@2x.png"
done
iconutil --convert icns --output "$out/memora.icns" "$tmp/memora.iconset"

# Un .ico est un index suivi des images PNG.
python3 - "$tmp" "$out/memora.ico" <<'PY'
import struct, sys
folder, target = sys.argv[1], sys.argv[2]
sizes = [16, 32, 48, 64, 128, 256]
images = [open(f"{folder}/{size}.png", "rb").read() for size in sizes]
offset = 6 + 16 * len(sizes)
index = struct.pack("<HHH", 0, 1, len(sizes))
for size, image in zip(sizes, images):
    index += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset)
    offset += len(image)
open(target, "wb").write(index + b"".join(images))
PY
