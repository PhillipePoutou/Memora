#!/usr/bin/env bash
# Compile l'application pour Mac Intel et écrit ses licences. Aucun secret ici.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=11.0
target=x86_64-apple-darwin

cargo build --release --locked -p memora-desktop --target "$target"
out=target/paquets
mkdir -p "$out"
cp "target/$target/release/memora-desktop" "$out/memora-desktop"
python3 packaging/licences.py "$out/LICENCES.txt" "$target"
