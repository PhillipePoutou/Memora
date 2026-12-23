# Mascotte

Une petite planète vivante, dessinée pour Memora (#34) sans image tierce : le visage du logo Écho, un anneau, deux lunes en guise de mains et une huppe en queue de comète. Dessins provisoires, à confirmer.

| État | Fichier | Se reconnaît à |
| --- | --- | --- |
| Neutre | `neutre` | Sourire, lunes posées sur l’anneau |
| Concentration | `concentration` | Yeux fermés, lunes aux tempes, constellation au-dessus de la tête |
| Contrariété douce | `contrariete` | Corps affaissé, huppe tombante, sourcils levés, petit nuage |
| Aide | `aide` | Penchée vers l’élève, une étoile tendue |
| Victoire | `victoire` | Bras levés, yeux plissés, bouche ouverte, éclats |

Quatre fichiers par état : `-nuit` pour le thème sombre, `-jour` pour le clair, et pour chacun la même pose au milieu du mouvement, avec `-mouvement`. Le mouvement montre la pose, puis celle du milieu, puis la pose.

Pour remplacer un dessin, écraser son fichier en gardant son nom, sans toucher au code. Le format est un carré. Sans pose de mouvement, copier la pose de repos. Si ce que montre un état change, corriger aussi sa description dans `src/domain/mascot.rs`. Les tests de `desktop/src/ui/mascot.rs` vérifient :

- les vingt fichiers, et aucun autre SVG ;
- ni texte, ni image, ni style, ni animation, ni référence externe ;
- à 40, 64, 112 et 224 px, un contraste d’au moins 3:1 avec le fond pour la moitié des pixels pleins, et un visage encore présent ;
- à 40 px, des silhouettes différentes d’un état à l’autre, sans compter la couleur.
