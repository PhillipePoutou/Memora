# Format d’une fiche mémo

Une fiche transférée est un fichier JSON en UTF-8, autonome : images comprises, sans propriétaire, identifiant, matière ni liaison. `sheets::export` l’écrit, `sheets::import` le relit dans la matière choisie.

```json
{"format":"memora.fiche","version":1,"title":"La cellule","blocks":[
  {"type":"heading","v":1,"level":1,"text":[{"t":"Structure"}]},
  {"type":"text","v":1,"text":[{"t":"Le noyau "},{"t":"contient","b":true,"h":true,"font":"serif"}]},
  {"type":"definition","v":1,"term":[{"t":"Membrane"}],"text":[{"t":"Enveloppe de la cellule"}]},
  {"type":"example","v":1,"text":[{"t":"La levure"}]},
  {"type":"illustration","v":1,"image":{"data":"<base64>"},"alt":"Photo d’une cellule","caption":""},
  {"type":"schema","v":1,"image":{"data":"<base64>"},"alt":"Schéma d’une cellule","caption":"Vue en coupe"},
  {"type":"pictogram","v":1,"name":"attention","label":"Ne pas confondre"}
]}
```

## Blocs

| `type` | Champs, tous présents | Contraintes |
|---|---|---|
| `heading` | `level`, `text` | niveau 1 à 3, texte visible |
| `text`, `example` | `text` | texte visible |
| `definition` | `term`, `text` | `term` peut être `[]` |
| `illustration`, `schema` | `image`, `alt`, `caption` | PNG ou JPEG en base64, `alt` visible, `caption` peut être vide |
| `pictogram` | `name`, `label` | `name` en `a-z`, `0-9`, `-` (40 au plus), `label` visible |

Un `text` est une liste de passages : `t` (le texte, retours à la ligne gardés), et au besoin `b` (gras), `h` (surlignage), `font` (`sans` par défaut, `serif`, `mono`).

Pictogrammes dessinés par le cœur à l’impression : `attention`, `important`, `idee`, `question`, `valide`, `fleche`. Un autre nom s’affiche par son seul libellé.

## Versions

- `version` est celle de l’enveloppe. Une version plus grande, ou un champ d’enveloppe inconnu, fait refuser le fichier entier : il n’est pas touché.
- `v` est la version d’un bloc, propre à chaque `type` ; une version antérieure reste lue. **Tout ajout à un bloc (champ, mise en forme, police) augmente son `v`.**
- Un bloc d’un `type` inconnu, d’un `v` plus grand, ou portant un champ, une mise en forme ou une police inconnus est gardé **au caractère près** : il se déplace, se supprime et repart à l’export, sans se modifier. À l’écran et à l’impression, il est signalé comme non pris en charge.
- Un bloc connu en `v` 1 mais mal formé, vide ou avec une image inutilisable fait refuser le fichier.

## Bornes

Titre de 200 caractères ; description, légende et libellé de 300 ; 500 blocs, 5 000 passages, 1 Mio par bloc connu tel qu’écrit dans le fichier, 12 images, fiche de 200 Kio hors images et blocs inconnus ; un bloc inconnu de 1 000 Kio (échappé en chaîne JSON) ; fichier de 12 Mio. Une image : 700 Kio et 4 096 pixels de côté au plus. **Le client réduit une photo avant de l’ajouter.** Seule la structure du fichier est vérifiée, pas les pixels.

À l’ajout comme à la lecture, les métadonnées d’une image (lieu, appareil, date, commentaires, vignette, données après la fin) sont retirées. L’orientation d’une photo JPEG est gardée. **Exception :** le contenu d’un bloc inconnu n’est pas interprété, donc une image qu’il porte garde ses métadonnées telles que la version qui l’a écrite les a laissées.

## Dans la base

La colonne `support_versions.blocks` garde ce même JSON, chaque `image` remplacée par son numéro dans `support_parts` et chaque bloc inconnu par `{"part":n}`, son texte d’origine étant dans `support_parts`. Une version qui apprend à lire un tel bloc y trouve son image en `{"data":…}`, qu’elle doit accepter comme un numéro. `front` est le titre et `back` le texte sans mise en forme, lu par les bibliothèques et les J. Une nouvelle version de bloc portant une image doit s’accompagner d’une migration : une version antérieure ne doit pas ouvrir cette base.

La [sauvegarde d’un profil](decisions.md#choix-provisoires-de-la-sauvegarde-42) emporte `blocks` et `support_parts`. Restaurer relit toutes les rédactions : une image ou un bloc manquant ou illisible fait refuser l’archive.
