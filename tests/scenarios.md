# Recette de référence

Utiliser des données fictives. Pour les tests de base, profil neutre, journée disponible et bonus désactivé sauf mention contraire.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| T01 | J0, 0 % | J1 demain, aucun échec comptabilisé |
| T02 | J3, 40 %, puis 55 % puis 60 % | J4 puis J5 au seuil 60 %, ensuite J9 |
| T03 | Palier J3 réussi au jour 6 | J10 à 70 %, délai de 4 jours |
| T04 | J15, 0 %, puis 55 % et 65 % | J16 à 50 %, J17 à 60 %, J18 à 70 % selon la reprise proposée |
| T05 | Palier J100, 85 %, puis 97 % | J101, puis J finis avec historique intact |
| T06 | J3 à 100 %, bonus prototype actif | J8 si même charge, J7 si J8 est plus chargé |
| T07 | 10 J lundi, 3 mardi, 4 mercredi, plafonds 6,6,6 | Proposition possible 6,5,6. Prioritaires maintenus. Refus sans écriture |
| T08 | Plafonds tous nuls, contrôle demain | Afficher conflit. Aucun déplacement silencieux |
| T09 | J7 déplacé au jour 10 puis réussi au seuil | Délai de 8 jours à partir de la séance, donc J18 |
| T10 | Deux cours du même chapitre dus ensemble, scores 40 % et 90 % à J3 | Une présentation, deux historiques et deux échéances indépendants |
| T11 | 2 cases sur 5, score 80 % | Terminaison autorisée, avancement 40 %, score 80 %, cases vierges au prochain J |
| T12 | Simulation 0 % puis fermeture | Aucun nouvel historique, aucune modification du planning |
| T13 | Double validation, deux onglets puis reprise réseau | Une seule séance et une seule échéance ouverte |
| T14 | Six J dus puis un terminé, bulles en taille standard sur ordinateur | Quatre satellites visibles, le cinquième remplace celui terminé, progression 1/6 |
| T15 | Contrôle J10, préparation J9, prochain palier J15 | Le J15 subsiste. Aucun rappel de préparation après contrôle |
| T16 | Compte B demande le document de A | Aucun contenu ni lien accessible. A peut supprimer son document |
| T17 | Note très basse après auto-évaluation élevée | Suggestion explicable. Refus sans changement de cycle |
| T18 | Import Pronote répété, cours ensuite annulé | Aucun doublon, annulation visible, révisions manuelles préservées |
| T19 | J effectué au changement d’heure | Le lendemain reste la prochaine date civile du profil |
| T20 | Copie peu lisible, note incertaine | Demande de vérification, aucune note inventée ni intégrée automatiquement |
| T21 | Aucun J prévu | État de repos sans division par zéro ni fausse séance terminée |
| T22 | Historique de démonstration ou d’une autre matière | Aucun effet sur les coefficients du cours testé |
| T23 | J fini réactivé, J1 d’entretien à 79 % puis 80 % | Même palier le lendemain, puis J3 au seuil 85 %. Le J d’origine est intact |
| T24 | Ancien cours proposé puis ignoré ; réactivation demandée deux fois | Aucune écriture au refus. Un seul cycle en cours, aucun J160 |
