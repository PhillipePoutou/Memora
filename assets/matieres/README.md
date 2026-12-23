# Pictogrammes de matières

Dessinés pour Memora, sans image tierce. Le [catalogue](../../src/domain/subject_icon.rs) donne à chacun son identifiant, son libellé et son texte de remplacement. Les icônes de navigation (#51) ne vont pas dans ce dossier.

Un fichier `<identifiant>.svg` par entrée du catalogue, et aucun autre SVG :

- grille `0 0 24 24`, trait de 2 aux bouts et angles arrondis ;
- `currentColor` pour le trait et les rares aplats, aucune autre couleur, pour être teinté ;
- ni texte, ni image, ni référence externe ;
- lisible à 16 px.
