#!/usr/bin/env bash
# Assemble Memora.app et le .dmg après construire.sh. Usage : paquet.sh VERSION DOSSIER
#
# Sans certificat : signature « ad hoc », sans identité. Avec les variables
# MACOS_CERT_P12 (base64) et MACOS_CERT_PASSWORD : signature Developer ID, puis
# notarisation si APPLE_ID, APPLE_TEAM_ID et APPLE_APP_PASSWORD sont là aussi.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$1 out=$2
built=target/paquets
tmp=$(mktemp -d)
keychain="$tmp/signature.keychain-db"
trap 'security delete-keychain "$keychain" 2>/dev/null || true; rm -rf "$tmp"' EXIT

app="$tmp/dmg/Memora.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"
cp "$built/memora-desktop" "$app/Contents/MacOS/"
cp packaging/icons/memora.icns "$app/Contents/Resources/"
cp "$built/LICENCES.txt" "$app/Contents/Resources/"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
ln -s /Applications "$tmp/dmg/Applications"

identity=-
options=()
if [ -n "${MACOS_CERT_P12:-}" ]; then
  password=$(uuidgen)
  echo "$MACOS_CERT_P12" | base64 --decode > "$tmp/certificat.p12"
  security create-keychain -p "$password" "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$tmp/certificat.p12" -k "$keychain" -P "$MACOS_CERT_PASSWORD" \
    -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
  identity=$(security find-identity -v -p codesigning "$keychain" |
    awk '/Developer ID Application/ { print $2; exit }')
  test -n "$identity" || { echo "Aucun certificat « Developer ID Application »."; exit 1; }
  options=(--keychain "$keychain" --options runtime --timestamp)
fi
codesign --force --sign "$identity" ${options[@]+"${options[@]}"} "$app"
codesign --verify --strict "$app"

notarize=
if [ "$identity" != - ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then notarize=yes; fi
submit() {
  xcrun notarytool submit "$1" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" --wait
}
# Ticket agrafé à l'application aussi : le premier lancement peut être hors ligne.
if [ -n "$notarize" ]; then
  ditto -c -k --keepParent "$app" "$tmp/application.zip"
  submit "$tmp/application.zip"
  xcrun stapler staple "$app"
fi

dmg="$out/memora-$version-macos-universel.dmg"
# hdiutil échoue parfois sur les runners avec « Resource busy ».
for attempt in 1 2 3; do
  hdiutil create -volname Memora -srcfolder "$tmp/dmg" -format UDZO -ov "$dmg" && break
  test "$attempt" -lt 3
  sleep 10
done

if [ -n "$notarize" ]; then
  codesign --force --sign "$identity" --keychain "$keychain" --timestamp "$dmg"
  submit "$dmg"
  xcrun stapler staple "$dmg"
fi
