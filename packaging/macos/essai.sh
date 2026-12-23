#!/usr/bin/env bash
# Installation puis mise à niveau depuis les .dmg. Usage : essai.sh ANCIEN.dmg NOUVEAU.dmg VERSION
set -euo pipefail
cd "$(dirname "$0")/../.."
old=$1 new=$2 version=$3
# Remplace l'application installée et crée des données : machines jetables seulement.
test -n "${CI:-}" || { echo "Réservé à la CI."; exit 1; }
app="$HOME/Applications/Memora.app"
mount=$(mktemp -d)

install_from() {
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$1"
  rm -rf "$app"
  mkdir -p "$(dirname "$app")"
  ditto "$mount/Memora.app" "$app"
  test -L "$mount/Applications"
  hdiutil detach -quiet "$mount"
}

install_from "$old"
python3 packaging/base.py creer
install_from "$new"

plist="$app/Contents/Info.plist"
read_key() { /usr/libexec/PlistBuddy -c "Print :$1" "$plist"; }
test "$(read_key CFBundleShortVersionString)" = "$version"
test "$(read_key CFBundleIdentifier)" = io.github.phillipepoutou.memora
test -s "$app/Contents/Resources/memora.icns"
grep -q 'option-ext' "$app/Contents/Resources/LICENCES.txt"
codesign --verify --strict "$app"
executable="$app/Contents/MacOS/memora-desktop"
for arch in arm64 x86_64; do lipo "$executable" -verify_arch "$arch"; done
test "$("$executable" --version)" = "Memora $version"
# Rien d'autre que les bibliothèques du système.
if otool -L "$executable" | grep -E '^\s' | grep -vE '^\s+(/usr/lib/|/System/Library/)'; then
  echo "Bibliothèque absente d'un Mac ordinaire."
  exit 1
fi
python3 packaging/base.py intacte
python3 packaging/base.py demarrer "$executable"
rm -rf "$app"
python3 packaging/base.py migree
