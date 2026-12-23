#!/usr/bin/env bash
# Compile l'application universelle et écrit ses licences. Aucun secret ici.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=11.0
targets="aarch64-apple-darwin x86_64-apple-darwin"

for target in $targets; do
  cargo build --release --locked -p memora-desktop --target "$target"
done
out=target/paquets
mkdir -p "$out"
lipo -create -output "$out/memora-desktop" \
  target/aarch64-apple-darwin/release/memora-desktop \
  target/x86_64-apple-darwin/release/memora-desktop
python3 packaging/licences.py "$out/LICENCES.txt" $targets
