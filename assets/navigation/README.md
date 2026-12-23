# Icônes de navigation « Relief »

Une icône par rubrique du menu, dessinée pour Memora, sans image tierce : silhouettes simples superposées, dégradés, couleurs propres à la rubrique. Dessins provisoires, en attendant les modèles de la galerie (#51). Les pictogrammes de matières, d’une seule teinte, sont dans [`../matieres`](../matieres).

| Fichier | Rubrique |
| --- | --- |
| `aujourdhui.svg` | Aujourd’hui |
| `planning.svg` | Planning |
| `j-finis.svg` | J finis |
| `statistiques.svg` | Statistiques |
| `mes-cours.svg` | Mes cours |
| `emploi-du-temps.svg` | Emploi du temps |
| `evaluations.svg` | Évaluations |
| `flashcards.svg` | Flashcards |
| `fiches-memo.svg` | Fiches mémo |
| `reglages.svg` | Réglages |
| `agenda.svg` | Agenda : pas encore d’écran, non affichée |
| `echo.svg` | Écho : pas encore d’écran, non affichée |

Pour remplacer une icône, écraser son fichier en gardant son nom. Les tests de `desktop/src/ui/drawing.rs` vérifient :

- un fichier par rubrique, et aucun autre SVG ;
- ni texte, ni image, ni style, ni référence externe ;
- à 16, 20, 24, 32 et 48 px, dans les deux thèmes et sur chaque fond, un contraste d’au moins 3:1 pour 60 % des pixels pleins, et un détail clair encore présent.

Une couleur reste au-dessus de 3:1 partout si sa luminance relative est comprise entre 0,18 et 0,21 environ.

Le soleil, la lune et la coche des boutons sont dans [`../interface`](../interface), en `currentColor`.
