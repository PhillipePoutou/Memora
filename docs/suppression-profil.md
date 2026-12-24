# Supprimer un profil de l’appareil (#130)

Le cœur et les services sont prêts. **Aucun écran n’existe**, et aucun client n’appelle encore ces fonctions.

## Pour un client

| Étape | Appel |
|---|---|
| 1. Montrer ce qui part et ce qui reste | `removal::preview` |
| 2. Proposer une sauvegarde | `backup::export`. `Content::saved` dit ce qu’elle garde, ce qu’elle ne garde qu’avec les documents, et ce qui est perdu dans tous les cas : copies corrigées, exemples de contrôles, sujets blancs, brouillons. Les images des fiches suivent le choix `Pictures` |
| 3. Signaler la copie en ligne | `Preview::link`, `unsent` et `withdrawal_unsent`. Ne jamais la présenter comme une sauvegarde : elle peut être vide ou partielle, même avec `unsent` à zéro |
| 4. Fermer ce qui travaille pour ce profil | Séance ouverte, analyse, échange, et session Pronote : encore ouverte, elle pourrait enregistrer un nouveau jeton après coup |
| 5. Au geste de l’élève seulement | `Preview::confirm`, puis `removal::remove` |
| 6. Aussitôt après, et à chaque lancement | `removal::finish`, hors du fil d’affichage. La base est verrouillée pendant sa réécriture : attendre la fin avant de laisser écrire l’élève |
| 7. Tant que `removal::next_owed` rend une heure | `removal::erase_owed`, une fois pour tout l’appareil |

`remove` répond `Conflict`, sans rien écrire, si le nom, les quantités ou le rattachement ont changé depuis l’aperçu : le montrer de nouveau. Aucun autre profil ne devient actif : revenir au choix du profil.

Le client fournit `Traces`, qui efface ce qu’il garde hors de la base :

- `erase_files` : sur ordinateur, les pages préparées pour l’impression (`impression/fiche-*.html`), déjà retirées à chaque lancement. Le journal des rappels ne contient que des types et des heures. Les documents et images sont dans la base ;
- `erase_secrets` : `Vault::delete` de `memora-pronote`. Les jetons de `memora-sync` sont ceux du compte, partagés par ses profils : ils restent.

`finish` rend ce qui n’a pas pu être effacé : `Files`, `Secrets` si le stockage du système est verrouillé, `Content` si la base est occupée ou le disque plein. Le profil est déjà supprimé dans tous les cas.

## Ce qui se passe

1. **Une seule transaction** efface les lignes du profil dans toutes les tables qui portent `profile_id`, lues dans la base elle-même. Elle note aussi ce qui reste à faire dans `profile_removals`. Une coupure laisse le profil entier, ou supprimé avec sa suite notée.
2. **Fichiers et secrets** sont effacés ensuite, un par un, et repris au lancement suivant s’il le faut.
3. **Le fichier de la base** est réécrit (`VACUUM`), et le journal WAL vidé s’il existe. `secure_delete` a déjà écrasé les lignes, mais une page réorganisée plus tôt peut garder une ancienne copie d’une ligne : seule la réécriture la retire. Elle demande temporairement jusqu’à deux fois la taille de la base.

Dans la base, il ne reste ensuite que les effacements encore dus à un fournisseur d’analyse : son nom, une clé tirée au hasard et sa référence, 30 jours au plus. Rien n’y désigne le profil.

## En ligne

- Rien n’est effacé ni demandé en ligne. La copie du service reste sur le compte. L’effacer est une autre demande : `Client::erase`, avec l’identifiant montré par l’aperçu, ou plus tard retrouvé par `Client::profiles`.
- Le rattachement part avec le profil. Un échange en cours s’arrête sans rien réécrire. Le profil ne revient que si l’élève l’ouvre lui-même depuis son compte (`sync::receive_profile`), ou restaure une sauvegarde.
- Un retrait d’accord que le service n’a pas encore reçu est abandonné. L’aperçu le signale : proposer d’abord un échange.

## Limites

- Le compte en ligne et la synchronisation sont mis de côté : aucun effacement en ligne n’est proposé avec la suppression. L’état local de synchronisation, lui, part entièrement.
- Si l’élève supprime le profil pendant un échange, des accords ou retraits qu’il avait déjà donnés peuvent encore être annoncés au service. Fermer l’échange avant (étape 4).
- L’espace libéré sur le disque n’est pas réécrit : le journal de SQLite, supprimé après chaque écriture, peut y laisser une trace. L’usure des disques SSD et les sauvegardes du système sont hors de portée.
- Une archive exportée appartient à l’élève : elle reste.

## Ajouter une table

Une table d’un profil porte `profile_id`, et se vide alors sans rien ajouter. `tests/removal.rs` échoue tant que sa constante `FILLED` ne la remplit pas. Une table sans `profile_id` fait échouer `tests/privacy.rs`.

```sh
cargo test -p memora --test removal --locked
```
