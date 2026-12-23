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
# Python sert à l'essai seulement. Sans les paquets « recommandés » : les dépendances
# déclarées doivent suffire à charger l'exécutable.
apt-get install -qq --yes --no-install-recommends python3 >/dev/null

apt-get install -qq --yes --no-install-recommends "./$old" >/dev/null
memora-desktop --version
python3 packaging/base.py creer

apt-get install -qq --yes --no-install-recommends "./$new" >/dev/null
test "$(dpkg-query -W -f '${Version}' memora)" = "$version-1"
test "$(memora-desktop --version)" = "Memora $version"
for file in /usr/share/applications/memora.desktop \
  /usr/share/icons/hicolor/256x256/apps/memora.png \
  /usr/share/doc/memora/LICENCES.txt; do
  test -s "$file" || { echo "Absent du paquet : $file"; exit 1; }
done
grep -q 'option-ext' /usr/share/doc/memora/LICENCES.txt
grep -q 'The FreeType Project' /usr/share/doc/memora/LICENCES.txt
# Chargée depuis le système, donc non livrée (avis des licences).
ldd /usr/bin/memora-desktop
ldd /usr/bin/memora-desktop | grep -q libasound || { echo "Non liée : libasound"; exit 1; }
python3 packaging/base.py intacte
# Pour ouvrir la fenêtre : un serveur d'affichage, et le pilote logiciel recommandé.
apt-get install -qq --yes xvfb xauth mesa-vulkan-drivers >/dev/null
xvfb-run --auto-servernum python3 packaging/base.py demarrer /usr/bin/memora-desktop

apt-get remove -qq --yes memora >/dev/null
test ! -e /usr/bin/memora-desktop
python3 packaging/base.py migree
