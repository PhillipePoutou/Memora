# Synchronisation entre appareils (#44)

Facultative et désactivée au départ. Le cœur tient le journal, fusionne et calcule les dates. `memora-sync` ne fait que l’échange HTTPS décrit dans [Service facultatif](serveur.md#synchroniser-un-profil). **Aucune adresse de service n’est fournie, et aucun écran n’existe encore.**

## Pour un client

| Besoin | Appel |
|---|---|
| Montrer ce qui partira | `Sent::ALL` et `Withheld::ALL`, en entier avant chaque accord |
| Donner ou retirer un accord | `sync::agree`, `sync::stop`, un par usage : J, copies |
| Ouvrir un profil du compte sur un autre appareil | `Client::profiles`, puis `sync::receive_profile`, puis l’accord |
| Échanger | `sync::run(&store, &mut client.remote()?, &profil)`, hors du fil d’affichage |
| Savoir où on en est | `sync::situation` : réglages, objets en attente, choix à demander |
| Départager deux résultats | `disputes::list`, puis `disputes::choose` avec la version et la suite montrées |
| Longue absence | `sync::missing`, puis `sync::resolve_missing` |

`run` rend `Off` sans rien envoyer si aucun accord n’est actif. Une erreur ne perd rien : la relancer reprend où l’échange s’est arrêté. Les jetons passent par le trait `Vault`, à brancher sur le stockage sécurisé du système.

`waiting` au-dessus de zéro après un échange réussi : un objet dépasse 2 Mio et reste sur l’appareil.

## Journal

1. Des déclencheurs SQLite notent chaque objet changé dans la transaction qui le change. Avant le premier accord, rien n’est noté. Après un retrait, les identifiants changés restent notés sur l’appareil, sans partir.
2. Un envoi fige ses opérations : clé, révision de départ et contenu. Sans réponse, elles repartent à l’identique. Refusées en entier par le service, elles redeviennent de simples changements : la lecture continue, et les suppressions passent encore, pour faire de la place.
3. Une page lue est enregistrée avec son curseur, puis tout est rangé en une seule transaction. Un arrêt laisse les objets en attente.
4. Une donnée que l’application ne saurait pas relire annule le rangement. Un objet d’une version plus récente aussi : `Failure::Newer`.

Un envoi vise 2 Mio, pour une connexion lente. Une demande s’arrête après 60 secondes : sur une connexion très lente, une page de lecture chargée d’images peut ne jamais arriver. À revoir avant une ouverture. Les images d’une fiche partent avant elle, en plusieurs envois s’il le faut.

Les documents (#28) n’ont pas de transfert : rien n’en part, même avec l’accord sur les copies. Un brouillon de cours (#29) ou de supports (#32) non plus : seuls partent le cours, les cartes et les fiches acceptés, comme s’ils étaient saisis. D’une copie corrigée (#30), ni le rattachement, ni l’analyse, ni les questions, ni la réponse : seul un J avancé part, comme tout déplacement. D’un sujet blanc (#31, #49), rien : ni exemples et leur rangement par enseignant et année, ni sujet, ni copie, ni correction. De Pronote (#27) ne partent que les matières et les notes, avec leur nom et la mention qu’elles viennent d’un import. Son jeton est dans le stockage sécurisé du système, hors de la base.

Une nouvelle table ou colonne doit être classée dans `src/storage/sync/tests.rs` : elle part, avec ses déclencheurs, ou elle reste. Rien ne part par défaut.

## Fusion

Chaque objet est comparé à son dernier état commun. Un champ changé d’un seul côté garde ce changement. Les autres règles sont dans les [choix provisoires](decisions.md#choix-provisoires-de-la-synchronisation-sur-lappareil-44).

Après un effacement ou une restauration du service, l’état commun n’est plus sûr. La révision reçue départage : la même, rien n’a bougé ; plus petite, le service est revenu en arrière et l’appareil garde ce qu’il a ; plus grande, un appareil en retard a pu remplir le service. Dans ce dernier cas, les deux histoires d’un cycle sont réunies, et les rédactions passées d’une carte ou d’une fiche disent laquelle est la plus récente.

Un cycle est une suite de résultats. Deux suites identiques, ou dont l’une prolonge l’autre, n’en font qu’une. Sinon les deux sont gardées en entier : la première reçue par le service reste en vigueur, l’autre attend. Le choix installe une suite, refait le calcul du moteur pour son dernier résultat et marque l’autre comme écartée. La marque suit le cycle, pour qu’un appareil en retard ne rouvre pas la question, sauf dans de rares cas où elle est reposée sans rien perdre. Une nouvelle suite reçue pendant que la question est à l’écran périme le choix : `choose` répond `Conflict`.

Deux cycles ouverts hors ligne pour la même cible sont réunis, et celui qui reste retient l’identifiant de l’autre. Un cycle fini ou arrêté, puis repris dans un nouveau, ne l’est pas : le nouveau cycle retient celui qu’il reprend, et cette information voyage avec lui. L’ancien, même prolongé ailleurs et dans quelque ordre qu’ils arrivent, garde ses résultats et ses suites à départager, mais reste fini. Seule la date du nouveau compte. Il en va de même si l’ancien a été réuni ailleurs à un autre cycle entre-temps.

## Tests

`tests/sync.rs` coupe l’échange à chaque appel. `sync/tests/service.rs` relie deux bases au vrai service par le réseau local de la machine, avec PostgreSQL ; la CI le lance dans le job `serveur`.

```sh
cargo test -p memora --test sync --locked
MEMORA_TEST_DATABASE_URL=… cargo test -p memora-sync --locked
```
