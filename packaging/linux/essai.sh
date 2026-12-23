#!/usr/bin/env bash
# Installation propre puis mise à niveau, dans un conteneur Ubuntu neuf : les
# dépendances déclarées par le paquet doivent suffire.
# Usage, à la racine du dépôt : essai.sh ANCIEN.deb NOUVEAU.deb VERSION
set -euo pipefail
old=$1 new=$2 version=$3
export DEBIAN_FRONTEND=noninteractive
# L'image Docker d'Ubuntu n'installe pas /usr/share/doc ; un système ordinaire, si.
rm -f /etc/dpkg/dpkg.cfg.d/excludes

apt-get update -qq
# Hors paquet : un serveur d'affichage et Python pour l'essai lui-même.
apt-get install -qq --yes xvfb xauth python3 >/dev/null

apt-get install -qq --yes "./$old" >/dev/null
python3 packaging/base.py creer

apt-get install -qq --yes "./$new" >/dev/null
test "$(dpkg-query -W -f '${Version}' memora)" = "$version-1"
test "$(memora-desktop --version)" = "Memora $version"
for file in /usr/share/applications/memora.desktop \
  /usr/share/icons/hicolor/256x256/apps/memora.png \
  /usr/share/doc/memora/LICENCES.txt; do
  test -s "$file" || { echo "Absent du paquet : $file"; exit 1; }
done
grep -q 'option-ext' /usr/share/doc/memora/LICENCES.txt
grep -q 'The FreeType Project' /usr/share/doc/memora/LICENCES.txt
# Chargées depuis le système, donc non livrées (avis des licences).
for library in libasound libfontconfig; do
  ldd /usr/bin/memora-desktop | grep -q "$library" || { echo "Non liée : $library"; exit 1; }
done
python3 packaging/base.py intacte
xvfb-run --auto-servernum python3 packaging/base.py demarrer /usr/bin/memora-desktop

apt-get remove -qq --yes memora >/dev/null
test ! -e /usr/bin/memora-desktop
python3 packaging/base.py migree
