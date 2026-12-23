# Service facultatif (#43, #44)

Crate `server` : comptes, sessions, profils rattachés et leur synchronisation, en Rust avec PostgreSQL. **Aucun service n’est ouvert**, et les [contrôles avant mise en service](confidentialite.md#contrôles-avant-toute-mise-en-service) restent à faire. Sans compte, Memora fonctionne en entier : une session expirée n’empêche aucune révision.

## Règles communes

- JSON en UTF-8, 16 Kio au plus par requête, 8 Mio pour l’envoi d’objets synchronisés. Un champ inconnu est refusé. Instants en secondes Unix UTC.
- `Authorization: Bearer <access_token>`. Le compte vient toujours de la session, jamais de la requête.
- Un échec répond `{"error": "<code>"}`, sans répéter la saisie. Une coupure par taille (413) ou par durée (503 après 30 secondes) peut n’avoir aucun corps JSON.
- Aucune réponse ne se garde en cache.

| Code | Sens |
|---|---|
| 400, 405, 413, 415 | `unreadable_request` : requête illisible, méthode, taille ou type refusés |
| 401 | `session_required`, `session_expired`, `invalid_credentials` |
| 403 | `parental_consent_unavailable`, `wrong_password`, `sync_inactive`, `documents_inactive` |
| 404 | `not_found` : absent, **ou à un autre compte**, sans distinction |
| 409 | `version_conflict` : l’objet a changé depuis sa lecture, rien n’est écrit. `epoch_changed`, `cursor_expired` : relire toute la synchronisation |
| 422 | Valeur refusée, rien n’est écrit. Le code nomme le champ : `email`, `password`, `age_band`, `consent_version`, `label`, `name`, ou bien `body`, `confirmation`, `too_many_profiles`, `kind`, `id`, `operations`, `cursor`, `too_large`, `too_much_data` |
| 429 | `too_many_attempts` : limite d’essais ou d’usage atteinte, rien n’est écrit. `Retry-After` donne l’attente en secondes |
| 500 | `internal` : défaut du service |
| 503 | `unavailable` : base ou messagerie indisponible, ou service occupé. À réessayer après `Retry-After` |

## Contrat `/v1`

| Opération | Entrée | Résultat |
|---|---|---|
| `GET /health` | — | 204 si la base répond |
| `POST /accounts` | `email`, `password`, `age_band` (`under_15` ou `15_or_over`), `consent_version` | 202 `{"status":"check_email"}`, que l’adresse soit connue ou non |
| `POST /accounts/confirm` | `token` reçu par message, `password` de l’inscription | 204, compte créé. Valable 24 heures et une fois |
| `GET /account` | — | `id`, `email`, `age_band`, `created_utc`, `last_seen_utc`, `warned_utc` (avertissement d’inactivité) |
| `GET /account/export` | — | `account`, `consents`, `sessions`, `renewals` (instants de renouvellement), `profiles`, `sync` (accords et nombre d’objets par profil), `journal` |
| `POST /account/deletion` | `password` | 204, tout est effacé |
| `POST /sessions` | `email`, `password`, `label` facultatif | 201, jetons |
| `POST /sessions/refresh` | `refresh_token` | 200, nouveaux jetons. Les précédents ne valent plus |
| `GET /sessions` | — | `sessions` : `id`, `label`, `current`, `created_utc`, `last_used_utc` |
| `DELETE /sessions/current` | — | 204, déconnexion. Le compte et ses données restent |
| `DELETE /sessions/{id}` | — | 204, appareil révoqué aussitôt |
| `POST /profiles` | `request_key` (UUID tiré par l’appareil), `name` | 201, profil. Le même envoi répété rend 200 et le profil déjà créé, ou 404 s’il a été effacé depuis |
| `GET /profiles`, `GET /profiles/{id}` | — | `id`, `request_key`, `name`, `version`, `created_utc`, `updated_utc` |
| `PUT /profiles/{id}` | `version` lue, `name` | 200, version suivante |
| `DELETE /profiles/{id}` | — | 204, copie du service effacée, synchronisation comprise |
| `GET /profiles/{id}/sync` | — | `reviews`, `documents` (accords actifs), `epoch`, `head` |
| `POST /profiles/{id}/sync` | `usage` (`reviews` ou `documents`), `consent_version` | 200, même forme. Accord daté, un par usage |
| `POST /profiles/{id}/sync/withdrawal` | `usage`, `erase` | 200, même forme. Accord retiré pour tous les appareils. `erase` retire les contenus ; les suppressions déjà faites restent marquées |
| `GET /profiles/{id}/objects?epoch=…&after=…` | révision déjà lue, 0 au départ. `whole=true` à chaque page d’une lecture commencée à 0 | `objects` (`kind`, `id`, `revision`, `content` ou `null` si supprimé), `next`, `more` |
| `POST /profiles/{id}/operations` | `epoch`, `operations` : `key`, `kind`, `id`, `base`, `content` ou `null` | `results` : `key`, `status`, `revision` |

Jetons : `session_id`, `account_id`, `access_token`, `access_expires_utc`, `refresh_token`, `refresh_expires_utc`.

Pour le client :

- L’inscription ne propose aucun choix d’univers : après la connexion, ouvrir Aujourd’hui directement.
- Garder les jetons dans le stockage sécurisé du système, jamais dans la base ni l’archive.
- Une réponse de renouvellement perdue se redemande avec le même jeton pendant 60 secondes. Plus tard, réutiliser un ancien jeton ferme la session. Ne pas lancer deux renouvellements à la fois.
- Une réponse de confirmation perdue : essayer de se connecter.
- Après un 401 sans renouvellement possible, proposer de se reconnecter, sans fermer le profil local.

## Rattacher un profil local

Le cœur (`usecases::accounts`) prépare et garde le rattachement, sans rien envoyer. Le client porte la demande :

1. `preview` : ce qui partira (le nom, seul) et ce qui restera sur l’appareil. N’écrit rien.
2. `confirm`, après un accord explicite, avec la version montrée et l’`account_id` de la session. Rend `request_key` et `name`, à envoyer tels quels à `POST /profiles`.
3. Si le `name` reçu n’est pas celui accepté (profil renommé entre deux essais), envoyer d’abord `PUT /profiles/{id}` avec la `version` reçue et le nom accepté. Une coupure ici laisse la demande en attente, donc à reprendre.
4. `complete` avec l’`id` reçu.

| Situation | Que faire |
|---|---|
| Coupure avant la réponse | Montrer l’aperçu et confirmer de nouveau : même clé, donc aucun doublon |
| `Conflict` à `confirm` | Lire `link`. `LocalOnly` ou en attente pour ce compte : le profil a changé, montrer l’aperçu de nouveau. Déjà rattaché, ou en attente pour un autre compte : détacher d’abord |
| L’élève renonce à une demande en attente | Attendre la fin d’un envoi en cours. Chercher sa `request_key`, donnée par `link`, dans `GET /profiles`. Si elle y est, `DELETE /profiles/{id}`. Puis `detach` |
| `Conflict` à `complete` | La demande a été abandonnée pendant l’envoi : effacer l’`id` reçu par `DELETE /profiles/{id}` |
| 404 à l’envoi | Ce profil a été effacé du service depuis : `detach`, puis un nouvel accord s’il est voulu |
| 422 `name` | Nom de plus de 100 caractères, ou avec un caractère de commande : le faire corriger, puis montrer l’aperçu |
| 422 `too_many_profiles` | `detach`, et dire à l’élève d’effacer un profil du compte |

Chercher et effacer la copie se fait avec une session **du compte donné par `link`**, pas d’un autre : le service y répondrait comme si elle n’existait pas. Sans cette session, dire à l’élève que son nom peut rester sur ce compte avant de détacher.

`detach` oublie le rattachement : envoyer `DELETE /profiles/{id}` avant, sans quoi la copie resterait sur le service. `forget` fait de même pour tous les profils d’un compte supprimé. Une déconnexion n’appelle ni l’un ni l’autre.

## Synchroniser un profil

Le service garde le dernier état de chaque objet et le numérote. **Il ne lit pas le contenu et ne départage jamais deux résultats** : cela revient à l’élève, dans l’application.

- **Accords.** Créer un compte ou rattacher un profil n’autorise aucun envoi. Les J (`reviews`) et les copies (`documents`) ont chacun leur accord. Une pièce ne part que si les deux sont actifs, sinon l’envoi entier est refusé. Arrêter les J suspend les copies sans changer leur réglage. Arrêter les copies les efface toujours du service.
- **Écriture.** `base` est la révision connue de l’appareil, 0 pour un objet neuf. Si elle n’est plus la dernière, `status` vaut `conflict` et rien n’est écrit : relire, fusionner, renvoyer avec une nouvelle clé. Les autres opérations de l’envoi passent.
- **Reprise.** Une `key` déjà aboutie rend la même révision, sans rien écrire. Elle est gardée comme une session sans usage (`MEMORA_SESSION_DAYS`, 90 jours), dans la limite des 20 000 dernières du profil ; ensuite la répétition est un `conflict`. Une clé ne sert que pour un objet. Sans réponse, renvoyer la même opération à l’identique.
- **Lecture.** Garder `next` comme curseur une fois la page enregistrée, et continuer tant que `more` est vrai.
- **Suppression.** Le contenu part aussitôt, une marque sans contenu reste 12 mois. Elle est gardée même pour un objet inconnu du service : un autre appareil peut encore l’avoir. `deleted` : l’objet a été supprimé, puis le service restauré d’avant sa création, ne pas le renvoyer. Une image fait exception, car une autre fiche peut la montrer : après un `deleted` sur une fiche, l’appareil supprime ses images que plus aucune fiche ne montre. `cursor_expired` : l’appareil est absent depuis plus longtemps.
- **Époque.** Elle change après un effacement, une restauration, ou le retour de l’accord sur les copies si des pièces ont pu être supprimées entre-temps. Une révision n’est jamais donnée deux fois, même après une restauration : un contenu reçu sous une révision plus petite que celle déjà connue est plus ancien. `epoch_changed` : relire depuis 0, puis renvoyer ce qui manque.

Limites : 200 opérations par envoi, 2 Mio par objet, 256 Mio par profil et 512 Mio par compte, objets supprimés compris pour 1 000 octets chacun. Au-delà, `too_much_data` : l’envoi entier est refusé, l’appareil garde tout, et supprimer reste possible, avec 16 Mio de marge pour les marques. Un identifiant n’accepte que lettres, chiffres, point et tiret. Le service n’en contrôle que la forme : c’est l’appareil qui n’y met jamais de nom de fichier.

Limites d’usage d’un compte, tous appareils confondus, provisoires et [réglables](#réglages) : 300 demandes de synchronisation en cinq minutes, 512 Mio envoyés par heure, et deux demandes traitées à la fois. Huit autres attendent leur tour, cinq secondes au plus. Au-delà, la réponse est 429 avec `Retry-After`. Le renouvellement, le retrait d’un accord ou d’un profil, et les gestes à mot de passe ont chacun leur file, d’une place : la synchronisation d’un appareil trop actif ne les bloque pas. Fermer une session n’attend dans aucune file. `memora-sync` ne synchronise alors plus rien avant ce délai. Un retrait d’accord, un effacement et une déconnexion ne l’attendent pas.

L’export du compte ne contient pas les objets : ils se lisent en entier par `GET /profiles/{id}/objects?epoch=…&after=0`, puis `after=<next>&whole=true` tant que `more` est vrai. Après un arrêt sans effacement, il faut redonner l’accord pour les lire, ou les effacer.

## Protection

| Sujet | Choix |
|---|---|
| Mots de passe | Argon2id (19 Mio, 2 passes), sel par compte, quatre calculs à la fois |
| Jetons | 256 bits au hasard, seule leur empreinte SHA-256 est gardée |
| Existence d’un compte | Mêmes réponses, même calcul de mot de passe et mêmes écritures à l’inscription. Mêmes réponses et même calcul à la connexion |
| Essais | Comptés en base avant vérification. Adresses visées et réseaux n’y figurent que par une empreinte à clé secrète, une heure environ |
| Journal | Compté par heure : méthode, modèle de route, code, identifiant du compte. Effacé avec le compte. Ni corps, ni adresse, ni jeton, ni réseau |
| Sortie d’erreur | Textes fixes et code PostgreSQL, jamais son message |

## Réglages

Tout passe par des variables d’environnement. [`server/.env.example`](../server/.env.example) les liste avec de fausses valeurs ; le service ne lit pas ce fichier. Une valeur refusée empêche le démarrage et n’est pas affichée.

- `MEMORA_UNDER_15` n’accepte que `closed` : l’accord parental n’existe pas.
- `MEMORA_ACCESS_MINUTES` ne dépasse pas 15, délai de révocation promis.
- `MEMORA_LOG_DAYS` ne dépasse pas 180.
- `MEMORA_BACKUP_DAYS` décrit les sauvegardes de l’exploitant : le service n’en fait et n’en efface aucune. Il refuse seulement des marques de suppression plus courtes.
- `MEMORA_TRUSTED_PROXY=yes` seulement derrière un relais qui complète `X-Forwarded-For`. Sans ce réglage derrière un relais, tous les élèves partagent les mêmes limites. Avec lui sans relais, chacun choisit son réseau.
- Limites d’usage, provisoires : `MEMORA_SYNC_REQUESTS` (demandes en cinq minutes), `MEMORA_SYNC_MEBIBYTES` (Mio envoyés par heure), `MEMORA_ACCOUNT_MEBIBYTES` (Mio gardés), `MEMORA_ACCOUNT_REQUESTS` (demandes à la fois), toutes par compte. Réduire la place gardée n’efface rien.
- `MEMORA_DB_CONNECTIONS` borne les connexions à la base. La synchronisation en prend au plus la moitié, et les files d’un compte n’en prennent jamais autant qu’il y en a : le service refuse de démarrer sinon. Une attente sur un verrou de la base dure cinq secondes au plus. Les places se comptent par processus.
- Une base distante exige `sslmode=verify-full` dans `DATABASE_URL`.

## Exploitation

| Commande | Effet |
|---|---|
| `memora-server serve` | Migre la base, écoute, et purge toutes les heures |
| `memora-server purge` | Purge une fois |
| `memora-server deletions` | Écrit les marques de suppression, à garder **hors** des sauvegardes |
| `memora-server replay-deletions` | Relit ces marques, efface de nouveau et retire de nouveau les accords de synchronisation, en entier ou pas du tout. Ferme aussi toutes les sessions et retire les inscriptions en attente |

Après une restauration : `replay-deletions` avec les marques les plus récentes, **puis** `serve`. Même sans marque, cette étape est nécessaire : elle ferme les sessions, dont certaines ont pu être révoquées depuis la sauvegarde, et fait recommencer les préavis d’inactivité. Chacun se reconnecte, et une inscription non confirmée est à refaire. Une suppression faite après la dernière copie des marques reviendrait : les copier souvent.

Migrations dans `server/migrations`, mêmes règles que celles du cœur : numérotées, jamais modifiées, chacune entière ou absente. Une base plus récente que le service est refusée.

À l’arrêt demandé, les requêtes en cours ont 5 secondes pour finir, puis elles sont coupées.

À la charge de l’exploitant : relais HTTPS avec ses propres limites de durée, de connexions et de débit, chiffrement au repos, sauvegardes, et journaux de PostgreSQL. Régler `log_error_verbosity = terse` et ne pas journaliser les requêtes, pour qu’aucune valeur n’y figure.

## Essayer et tester

```sh
docker run -d --rm --name memora-essai -p 127.0.0.1:55432:5432 \
  -e POSTGRES_PASSWORD=mot-de-passe-factice postgres:18.7-alpine
export MEMORA_TEST_DATABASE_URL=postgres://postgres:mot-de-passe-factice@127.0.0.1:55432/postgres
cargo test -p memora-server --locked
docker stop memora-essai
```

Chaque test crée sa base et la supprime. Ne jamais viser une base réelle.

## Ce qui manque avant une ouverture

Envoi réel de messages, mot de passe oublié ou changé, changement d’adresse, accord parental, rappel annuel de la tranche d’âge, retrait d’un accord par un parent, et tous les contrôles de [Confidentialité](confidentialite.md).
