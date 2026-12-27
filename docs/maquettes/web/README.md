# Maquettes de Memora

Instantané du 27 décembre 2026 · [Suivi de la sauvegarde](https://github.com/PhillipePoutou/Memora/issues/144)

## Ouvrir les maquettes

Télécharger le dépôt, extraire le ZIP puis ouvrir [index.html](index.html) dans ce dossier. Conserver les sous-dossiers ensemble. GitHub affiche le code source des pages HTML. Pour servir les fichiers en local si nécessaire, lancer `python -m http.server 8080 --bind 127.0.0.1` dans ce dossier et ouvrir http://127.0.0.1:8080/.

Les données de démonstration sont fictives. Les modifications de la maquette restent dans le navigateur. Les services IA, les paiements et la synchronisation native ne sont pas inclus.

## Référence de travail

| Écran | Source | Tickets |
| --- | --- | --- |
| Aujourd’hui, cerveau, assimilation et immersion, saisie des indications | [Accueil](memora/index.html) · [Animation](memora/today.js) | #20, #52, #53, #136 |
| Planning, emploi du temps et agenda | [Navigation depuis l’accueil](memora/index.html) · [Logique](memora/school.js) | #9, #22 |
| Bibliothèque et sommaires par année | [Mes cours](memora/cours.html) | #135 |
| Illustrations des matières | [Galerie](memora/matieres.html) | #35 |
| Écho et logo provisoire Indigo | [Identité](memora/identite.html) · [Palettes](memora/logos.html) | #34, #51 |
| Icônes de rubriques à retravailler | [Icônes](memora/icones.html) · [Navigation](memora/navigation.html) | #51 |

Les décisions les plus récentes des tickets priment sur ces prototypes. Le cerveau est la seule animation retenue. La référence [emploi du temps](../aujourdhui-emploi-du-temps.svg) concerne sa rubrique dédiée. Les indications du jour se trouvent sous le cerveau.

## Explorations historiques

- [Memora · Planning](planning/index.html)
- [Memora · Galerie de logos](logos/index.html)
- [Memora · Quatre façons de réviser](themes/index.html)
- [Memora · Atelier des interfaces](atelier/index.html)
- [Memora — Astres en orbite](astres/index.html)
- [Memora — Aurore](aurore/index.html)
- [Memora — Icônes de navigation](navigation/index.html)
- [Memora — Atelier de logos](atelier-logos/index.html)
- [Méthodolo J — Maquettes](methodolo-j/index.html)

Les variantes et archives de Méthodolo J et de l’atelier sont accessibles depuis le [sommaire local](index.html).

## Conservation

Les dix dossiers reprennent les versions disponibles des dix projets, avec un prénom remplacé par « Élève » et deux liens entre projets rendus locaux et trois liens de retour adaptés au sous-dossier. Les anciennes révisions de chaque hébergement ne sont pas incluses. Le fichier SHA256SUMS permet de vérifier les 105 fichiers des prototypes par `sha256sum -c SHA256SUMS`.

Dépendances embarquées : [Lucide 0.468.0](LICENSE-Lucide.txt) et [Manrope](LICENSE-Manrope.txt).

