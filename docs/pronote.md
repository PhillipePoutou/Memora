# Lecture de Pronote (#27)

La crate `memora-pronote` (dossier `pronote`) lit l’espace élève de Pronote et le présente au cœur par le port `SchoolSource`. Le cœur reste sans réseau et sans secret. Aucun client n’utilise encore cette crate : l’import en base est la suite de #27, l’écran vient après.

Le protocole n’est pas officiel. Voir l’[audit](audit-pronote.md) pour les risques et la [confidentialité](confidentialite.md#27--pronote) pour les exigences P1 à P12.

## Provenance

Repris du POC [jmethod](https://github.com/hadrienl/jmethod) au commit `2a42af6`, avec l’accord de son auteur, et réécrit en Rust. Le POC se fonde sur [pronotepy](https://github.com/bain3/pronotepy), dont l’avis MIT est dans [`pronote/licenses`](../pronote/licenses/PRONOTEPY-MIT). Il doit accompagner toute distribution. Aucun code GPL. Les vecteurs de test viennent du POC et sont synthétiques.

## Pour l’écran à venir

Tous ces appels sont bloquants : les faire hors du fil de l’interface.

| Geste de l’élève | Appel |
|---|---|
| Déclare l’accord d’un parent | `ParentalConsent::declared_by_student()`, exigé par `connect` |
| Présente le code QR de Pronote et ses quatre chiffres | `PronoteSource::connect(transport, throttle, Login::Qr { .. }, consent, keep)`, avec `keep: Keep { vault, profile, stay_connected }` |
| Saisit son compte Pronote | `Address::parse(saisie)`, puis `Login::Password { .. }` |
| Coche « Rester connecté » (décoché au départ) | `stay_connected: true`. Sinon rien n’est écrit, et le jeton d’une connexion précédente est effacé |
| Rouvre Memora | `PronoteSource::resume(transport, throttle, keep)`. `None` : se reconnecter. N’envoie rien avant la première lecture. `stay_connected` y est toujours pris pour vrai |
| Actualise | `lessons`, `grades`, puis `subjects`, du port `SchoolSource` |
| Se déconnecte | `disconnect()`, sans attendre la lecture en cours |

- `transport` : `Box::new(Https::new())`. `vault` : `Arc::new(SystemVault::new())`. `throttle` : un seul `Arc<Throttle>` pour toute l’application, sinon une nouvelle connexion contournerait l’attente après « trop d’essais ».
- Après `connect`, `stays_connected()` dit si le jeton est vraiment gardé. Il ne l’est jamais après une connexion par mot de passe, ni si le stockage sécurisé a refusé : l’annoncer.
- `disconnect()` peut échouer à effacer le jeton. La source est coupée malgré tout ; le dire et proposer de recommencer.
- `connect` n’est pas interruptible : pour annuler, attendre son retour puis appeler `disconnect()`. S’il échoue, aucun nouveau jeton ne reste : il faut un nouveau code QR. Le jeton d’une connexion précédente reste, sauf si le nouveau l’avait déjà remplacé.
- Garder la même source tant que Memora est ouvert : ses délais entre deux connexions se perdent avec elle.
- `connect` échoue par `Error`, dont le texte français peut être affiché. Les lectures échouent par `ReadError` : `Transient` avec un délai à respecter, `Unauthorized` pour se reconnecter, `Incompatible` pour ne rien importer.

### Deux connexions, un seul jeton

| | Code QR | Identifiant et mot de passe |
|---|---|---|
| Ce que Pronote rend | Un jeton, remplacé à chaque connexion | Aucun jeton |
| Rester connecté | Oui | Non : à saisir de nouveau après une fermeture ou une session perdue |
| Validation déclarée par le POC | Compte élève réel | Démonstration publique seulement |

Le mot de passe sert à la connexion, puis est effacé de la mémoire. Aucune fonction ne peut l’écrire dans le stockage.

## Ce qui est lu

| Port | État | Détail |
|---|---|---|
| `lessons` | Lu | Huit semaines au plus par appel, une requête par semaine. Horaires, salle, annulation (`estAnnule`) |
| `grades` | Lu | Une seule période : celle que Pronote propose, sinon celle qui contient la fin de l’intervalle. Note, barème, coefficient, bonus, facultatif |
| `subjects` | Déduit | Matières rencontrées dans les cours et les notes déjà lus |
| `homework`, `averages` | `NotSupported` | Rien dans Memora ne les reçoit encore |
| `tests`, `teacher_absences` | `NotSupported` | Saisie manuelle, comme décidé par l’audit |

Un onglet fermé par l’établissement donne `NotShared`, jamais une liste vide. Ne sont pas transmis : nom de l’élève, enseignants, commentaires, moyennes de classe. Une mention devient « absent » ou « non noté » : une dispense ou une inaptitude toucherait à la santé.

### Identifiants stables

Les identifiants `N` de Pronote changent à chaque session. S’en servir créerait un doublon à chaque import. Les identifiants rendus sont calculés :

| Objet | Identifiant | Limite |
|---|---|---|
| Matière | Libellé sans casse, accents ni ponctuation | Une matière renommée par l’établissement paraît nouvelle |
| Cours | Date, heure de début, matière | Un cours déplacé paraît nouveau. Une annulation garde l’identifiant |
| Note | Date, matière, rang parmi les notes de ce jour et de cette matière | Si une note s’ajoute le même jour dans la même matière, les rangs peuvent se décaler : l’import doit alors demander, pas écraser |

Quand une autre matière remplace un cours à la même heure sans annulation déclarée, l’état du premier est inconnu (`cancelled: None`).

## Sécurité

- **Lecture seule** : sept fonctions, dans une liste fermée du code. Aucune fonction d’écriture n’existe.
- **Adresses** : HTTPS vers `*.index-education.net` seulement, sans port ni compte dans l’adresse. Chaque adresse est construite à partir de celle de l’élève, jamais d’une réponse. Aucune redirection n’est suivie.
- **Certificats** : autorités de Mozilla seulement. Un certificat ajouté au système, comme celui d’un filtre d’établissement, est refusé.
- **Réponses** : 8 Mio reçus, 16 Mio décompressés, 1 000 lignes par liste, 120 caractères par libellé, sans caractère de contrôle ni d’inversion du sens de lecture. Une date, une durée ou une note incomprise est ignorée. Une liste mal formée fait échouer la lecture.
- **Essais** : une session perdue est rouverte une fois et la lecture rejouée une fois. Si cela ne suffit pas, une erreur de lecture ne provoque plus de reconnexion pendant une heure. Si c’est la connexion qui échoue, aucune autre n’est tentée pendant une heure. Au moins une minute entre deux connexions d’une même source. Après « trop d’essais » (erreur 25), plus rien pendant une heure ; cette attente n’est pas encore gardée d’un lancement à l’autre. Toute erreur à l’authentification, sauf la 25, vaut refus : le jeton est effacé et n’est pas réessayé.
- **Double authentification** : signalée, jamais contournée.
- **Secrets** : masqués en `Debug`, effacés de la mémoire à leur libération, absents des erreurs. Les copies temporaires faites par le JSON et la pile réseau ne sont pas toutes effacées. Une déconnexion pendant une lecture n’efface la mémoire qu’à la fin de celle-ci, ou quand la source est libérée.
- **Journaux** : `ureq` écrit l’hôte au niveau `debug` et l’adresse au niveau `trace` de la crate `log`. Aucun journal n’est installé aujourd’hui ; s’il en vient un, exclure `ureq`, `ureq_proto` et `rustls`.

### Stockage du jeton

Un secret par profil : jeton, identifiant, adresse et identifiants d’appareil.

| Système | Stockage | Vérifié |
|---|---|---|
| macOS | Trousseau de session, non partagé par iCloud | À la main, secret fictif |
| Windows | Gestionnaire d’identification, limité à cet ordinateur | En CI, secret fictif |
| Linux | Secret Service (GNOME Keyring, KWallet), échange chiffré | Seulement l’échec sans service, en CI |

Sans stockage sécurisé, rien n’est écrit ailleurs : la session continue en mémoire et la connexion sera redemandée.

## Limites

- **Aucun essai contre un vrai serveur Pronote**, de démonstration ou d’établissement.
- Établissements hébergés par Index Éducation seulement, espace élève seulement. Ni espace parent, ni ENT, ni ÉduConnect.
- Le client annonce les mêmes navigateurs que le POC, seuls validés.
- Une adresse IP suspendue est reconnue au mot « suspendue » de la page, sans exemple réel.

## Vérifier

```sh
cargo clippy -p memora-pronote --all-targets --locked -- -D warnings
cargo test -p memora-pronote --locked
# Trousseau ou Secret Service d’une session ouverte, avec un secret fictif effacé ensuite :
cargo test -p memora-pronote --locked system_vault -- --ignored
```

Les tests rejouent un serveur fictif en mémoire. Ceux du transport n’ouvrent que des connexions vers la machine elle-même.
