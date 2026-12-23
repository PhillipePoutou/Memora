# Moteur des J

## Données et invariants

Un J chronologique est la différence en dates civiles locales depuis l’apprentissage initial. Le palier désigne l’objectif en cours. Un rattrapage au jour 6 peut donc viser J3. La dernière étape reste J100, même si sa validation arrive après cent jours. Aucun J160.

| Palier | J0 | J1 | J3 | J7 | J15 | J30 | J60 | J100 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Seuil initial expérimental (%) | 0 | 50 | 60 | 70 | 80 | 90 | 95 | 97 |
| Délai nominal suivant (jours) | 1 | 2 | 4 | 8 | 15 | 30 | 40 | fin |

Ces quotas proposés sont des paramètres à calibrer. Ils ne constituent pas une courbe scientifique universelle. Stocker le seuil et la version de règle au moment de la décision. Les paliers personnalisés doivent être croissants. Les dates suivantes sont des projections jusqu’à validation de la séance précédente.

Leur seule définition est `STAGES_V1`, dans `src/domain/engine.rs`. Les règles version 1 gardent les délais nominaux. Les règles version 2, celles des nouveaux cycles, ont les mêmes paliers et y ajoutent l’adaptation ci-dessous (`ADAPTATION_V2`). Changer un seuil, un palier, un coefficient ou le calcul demande une nouvelle version, sans toucher aux précédentes.

## Transition pure proposée

État au ticket #12 : `next_step(cycle, date, score, profil, charge)` applique la transition ci-dessous, sauf les préparations, qui vivent hors du cycle (#19). L’arbitrage de charge (#17) vient après, sur accord de l’élève. `profil` porte les essais réels de l’élève dans la matière, `charge` les révisions prévues de ses autres cycles et ses préparations à faire (#19). Une séance antérieure à l’échéance est refusée ([choix provisoires](decisions.md#choix-provisoires-du-moteur-7)).

Entrées : état du cycle, jour réel D, score entier S avant révision, type de séance, profil par matière et occupation par date. Sortie : nouvel état, date, seuil, justification et éventuelle demande d’arbitrage. Une simulation appelle le même calcul sans écrire ; la courbe et sa projection aussi (`src/domain/planning.rs`, [choix provisoires](decisions.md#choix-provisoires-du-planning-et-de-la-courbe-9)).

```text
si score absent ou hors [0,100] : rejeter la validation
si préparation supplémentaire : enregistrer sans avancer le cycle
si J0 : viser J1 demain, même avec 0 %
si S = 0 :
    conserver le jour d’origine et le palier à reconquérir
    reprendre demain au seuil de J1
si S < seuil : revoir demain le même palier
si dernier palier validé : archiver, aucune prochaine échéance
si reprise en cours et objectif non atteint :
    viser le palier suivant demain
sinon :
    sortir de reprise
    calculer la différence entre les deux paliers de référence
    appliquer les ajustements autorisés depuis D
    proposer la date et son motif
```

La reprise quotidienne jusqu’au palier perdu est une hypothèse. Un deuxième zéro conserve l’objectif d’origine. Un J15 à 0 % mène à J16 avec seuil 50 %, puis J17 à 60 % si le premier est validé. Un résultat positif insuffisant au palier J100 déclenche un nouvel essai le lendemain. Après plusieurs difficultés, proposer une méthode de rappel, des cartes ciblées ou un découpage du cours, sans conclure que l’élève triche. L’aide (#46, `src/domain/help.rs`) est proposée au troisième échec de suite du cycle, J0, simulations et préparations exclus ([choix provisoires](decisions.md#choix-provisoires-de-laide-après-trois-échecs-46)).

## Personnalisation expérimentale

Livrée par #12 pour les règles version 2 ([choix provisoires](decisions.md#choix-provisoires-de-ladaptation-12)). Chaque palier validé enregistre son motif avec le résultat : essais retenus, coefficient, fenêtre et délai choisi.

Conserver tous les essais par utilisateur, matière, cours et palier. Exclure démos et simulations. Retenir les cinq essais précédents du même palier et de la même matière. Dès trois observations, raccourcir de 20 % si au moins deux scores sont sous le seuil, ou allonger de 10 % si tous sont au moins trois points au-dessus. Sinon conserver le délai de base. Arrondir au jour le plus proche, minimum un jour.

Si le score atteint le minimum entre 100 et le seuil majoré de 20 points, autoriser jusqu’à un quart du délai nominal supplémentaire arrondi au supérieur. Choisir la date la moins chargée dans cette fenêtre, la plus tardive à égalité. Ne pas sauter de palier. Ces coefficients sont provisoires. Les échecs au dernier palier entrent dans le profil de l’intervalle qui y mène, car J100 ne possède aucun intervalle sortant. Avant production, comparer les résultats avec les intervalles non ajustés.

## Entretien d’un J fini

Livré par #45 ([choix provisoires](decisions.md#choix-provisoires-de-lentretien-45)). Sur demande de l’élève, un J fini ouvre un **cycle d’entretien** distinct. Le cycle d’origine, ses résultats et son dossier ne changent pas. Il n’y a pas de J0, ni de relance automatique, ni de J160.

| Palier | J1 | J3 | J7 | J15 | J30 | J60 | J100 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Seuil expérimental (%) | 80 | 85 | 90 | 92 | 95 | 97 | 97 |

Ces paliers forment les règles version 3 (`STAGES_MAINTENANCE_V1`). Le calcul est celui de la version 2 : sous le seuil, même palier le lendemain ; à zéro, reprise depuis J1 jusqu’au palier perdu ; intervalles adaptés et fenêtre de charge. Le profil d’adaptation de l’entretien ne retient que des essais d’entretien.

Après des échecs répétés, une reprise en apprentissage est proposée, jamais imposée. Des cours des années passées sont aussi proposés les jours légers ou en vacances. Refuser ou ignorer une proposition n’écrit rien.

## Priorités et charge

Le score trie les J dus, sans modifier leur maîtrise. Proposition non validée, chaque entrée étant normalisée sur 100 : 0,35 × proximité du contrôle + 0,30 × difficulté du cours + 0,20 × retard + 0,15 × difficulté historique de la matière. À titre de test, (100,80,20,60) donne 72 et (0,60,100,40) donne 44. Définir les normalisations avant activation. Normalisations (#15), provisoires, sur 100 et arrondies par défaut (`src/domain/priority.rs`) :

| Entrée | Calcul | Donnée insuffisante |
|---|---|---|
| E, contrôle | (14 − jours restants) / 14 : 100 le jour même, 0 à 14 jours ou plus. Prochaine évaluation prévue du chapitre, ni annulée ni notée | Jamais : sans contrôle connu, 0 |
| D, cours | Part des notions signalées difficiles parmi celles de la cible (notion, cours ou chapitre) | Aucune notion |
| R, retard | Jours de retard / 14, plafonné à 100 | Jamais |
| H, matière | Part des restitutions sous le seuil dans la matière, J0 exclu. Un retard ne compte pas | Moins de 3 restitutions |

Les poids sont calculés au centième et restent inactifs jusqu’à arbitrage : le tri actif est le tri de repli. En absence de données, proposer un tri explicable par contrôle imminent, rattrapage, échéance initiale puis identifiant stable. Une révision tardive réussie ne subit aucune pénalité de mémoire.

Sept plafonds indépendants en nombre de J, modifiables dans Réglages, zéro pour un jour indisponible. Sur surcharge, protéger d’abord les plus prioritaires. Pour chaque excédent, chercher une place compatible avec le prochain contrôle, la disponibilité, les choix manuels et la capacité restante. Présenter avant/après, explications et conflits. Aucune redistribution avant accord. Sans place, laisser visible et proposer un arbitrage. Ne jamais abandonner une tâche silencieusement. Livré par #17 (`src/domain/redistribution.rs`, [choix provisoires](decisions.md#choix-provisoires-de-la-redistribution-17)), sans changer le calcul des échéances par `next_step`.

Avant un contrôle, des préparations ciblées (#19, `src/domain/preparation.rs`, [choix provisoires](decisions.md#choix-provisoires-des-préparations-ciblées-19)) prennent les places libres des sept jours précédents. Elles comptent dans la charge, mais n’appellent jamais `next_step` et n’écrivent aucun résultat : seul le J fait avancer son cycle, avant comme après le contrôle.

Les J à faire un même jour dans un même chapitre partagent une bulle (#16, `src/domain/group.rs`, [choix provisoires](decisions.md#choix-provisoires-du-groupement-par-chapitre-16)). Chacun garde sa séance, son seuil et sa suite, et compte pour une révision dans la charge.

Le glisser-déposer exprime un choix explicite. Autoriser les dates en conflit avec avertissement et confirmation. Conserver date initiale et nouvelle date, recalculer la priorité. Attendre la réalisation effective pour recalculer la suite. Distinguer report choisi et oubli. Si « demain » est indisponible, signaler le conflit et proposer la première date libre sans l’imposer. Livré par #18 côté cœur (`src/domain/reschedule.rs`, [choix provisoires](decisions.md#choix-provisoires-du-déplacement-volontaire-18)) ; le glisser-déposer relève de #38.
