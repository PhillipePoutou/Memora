# Lecture et import de Pronote (#27)

La crate `memora-pronote` (dossier `pronote`) lit l’espace élève de Pronote et le présente au cœur par le port `SchoolSource`. Le cœur reste sans réseau et sans secret. L’[import](#import-dans-memora) range ce qui est lu dans les évaluations et l’emploi du temps. Aucun client n’utilise encore l’ensemble : l’écran vient après.

**Aucun essai n’a été fait contre un vrai serveur Pronote.** Tous les tests emploient un serveur et des données fictifs.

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
| Actualise | Voir l’[import](#import-dans-memora), qui lit la source par le port `SchoolSource` |
| Se déconnecte | `disconnect()`, sans attendre la lecture en cours, puis `school_import::disconnect` |

- `transport` : `Box::new(Https::new())`. `vault` : `Arc::new(SystemVault::new())`. `throttle` : un seul `Arc<Throttle>` pour toute l’application, sinon une nouvelle connexion contournerait l’attente après « trop d’essais ». Le créer au lancement par `Throttle::resumed(school_import::waiting(..))`.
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
| `homework`, `averages` | `NotSupported` | Rien dans Memora ne les reçoit |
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
- **Essais** : une session perdue est rouverte une fois et la lecture rejouée une fois. Si cela ne suffit pas, une erreur de lecture ne provoque plus de reconnexion pendant une heure. Si c’est la connexion qui échoue, aucune autre n’est tentée pendant une heure. Au moins une minute entre deux connexions d’une même source. Après « trop d’essais » (erreur 25), plus rien pendant une heure ; l’écran doit la garder d’un lancement à l’autre par `school_import::postpone`. Toute erreur à l’authentification, sauf la 25, vaut refus : le jeton est effacé et n’est pas réessayé.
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

## Import dans Memora

Module `memora::usecases::school_import`, sans réseau. La lecture ne touche pas à la base et l’écriture ne touche pas au réseau : une coupure pendant la lecture ne donne aucun lot, donc rien à écrire.

| Étape | Appel |
|---|---|
| Accord d’un parent déclaré | `declare_consent(store, profil, connu, maintenant)`, avant `PronoteSource::connect`. `connu` : l’établissement de `schools(..)` si c’est le même, `None` pour un nouveau, qui remplace un essai jamais abouti |
| Source ouverte | `connected(..)` |
| Avant chaque lecture | `ready(..)` : refuse après une déconnexion ou pendant l’attente |
| Lecture, hors du fil de l’interface | `fetch(&source, aujourd’hui)` : cours de deux semaines avant à quatre semaines après, notes d’un an |
| « Trop d’essais » (`Error::Blocked`, ou `Transient` avec un délai) | `postpone(..)` avec ce délai. La plus longue attente l’emporte, un jour au plus |
| Aperçu | `preview(..)` : bilan et questions, sans rien écrire |
| Écriture | `import(..)` : `Done(bilan)`, ou `ToDecide` tant qu’une question reste sans réponse |
| Dernier succès, établissements reliés | `schools(..)` |
| Déconnexion | `disconnect(.., Imported::Keep)` ou `Imported::Erase`, au choix de l’élève |

`import` écrit tout ou rien, dans une transaction. L’aperçu est la même écriture, abandonnée : il ne peut pas dire autre chose. Garder le lot et les réponses entre les deux, sans relire Pronote. Répondre sur les matières peut faire apparaître d’autres questions. Le lot ne dit pas d’où il vient : ne le présenter qu’au profil et à l’établissement dont la source l’a lu, et le jeter à la déconnexion.

Rien ne démarre seul : ni minuterie ni tâche de fond. L’écran décide quand actualiser.

### Ce que devient chaque objet

| Lu | Dans Memora |
|---|---|
| Matière | Reliée à celle de même nom, à la casse, aux accents et à la ponctuation près. Sinon question : associer, créer ou écarter. Créée d’office si toutes les matières du profil sont reliées à d’autres que ce lot cite encore : une matière renommée par l’établissement donne donc une question. Un lien fait ne se change plus |
| Cours | Un créneau d’un seul jour, de source `School`. Aucune semaine non lue n’est supposée |
| Cours aux mêmes jour, heures et matière qu’un créneau saisi | Relié à ce créneau, qui ne change pas et ne reçoit que les annulations |
| Cours qui chevauche un créneau saisi de la même matière | Question, une par créneau et une seule fois : `Follow` ou `Separate` |
| Annulation | Exception visible à sa date. Un créneau saisi couvert par plusieurs cours n’est annulé que s’ils le sont tous, et qu’aucun n’est d’état inconnu |
| Cours dont l’état est inconnu | Non ajouté ; s’il l’est déjà, inchangé. Compté dans `uncertain` |
| Note | Évaluation de source `School`, type « Autre », sans chapitre |
| Note déjà importée par un autre appareil, puis synchronisée (#44) | Reliée sans question si le jour, le résultat et le coefficient sont les mêmes. Changée depuis, à sept jours près : question. Plus loin ou dans une autre matière, elle est ajoutée |
| Note proche d’une évaluation saisie (même matière ; le même jour, ou à sept jours près sans résultat différent) | Question : la même, une nouvelle, ou écarter. Un résultat déjà saisi reste |
| Note proche d’une note déjà importée que ce lot ne contient plus (date ou rang changé) | Même question. « La même » suit la nouvelle date, sans seconde évaluation |
| Plusieurs notes le même jour dans la même matière | Reconnues par leur contenu. Si l’une change, question |
| Bonus ou note facultative | Importée sans coefficient, donc hors des moyennes calculées |
| Note au-dessus de son barème, élément sans matière, date ou heure impossible | Non importé, compté dans `skipped` |

### Corrections, retraits et absences

- La base garde les dernières valeurs reçues. Une valeur locale différente est une correction de l’élève : elle reste, champ par champ, et `kept` compte les nouveautés laissées de côté.
- Une évaluation ou un créneau retiré par l’élève ne revient pas.
- Ce qui manque dans une lecture n’est ni supprimé ni annulé. Un cours que Pronote retire sans l’annuler reste donc affiché.
- Un cours qui change d’heure dans Pronote paraît nouveau, car son identifiant contient l’heure. L’ancien reste, annulé si Pronote le dit. Si les deux suivent un même créneau saisi, l’annulation du nouveau n’y est donc pas reportée.
- Une note retirée par l’enseignant puis remplacée par une autre, le même jour, dans la même matière et au même rang, ne se distingue pas d’une correction : l’évaluation prend la nouvelle valeur. Si l’élève avait retiré cette évaluation, la note reste écartée, sans être comptée. Si l’ancienne valeur paraît à un autre jour proche, Memora demande.
- L’import ne lève que les annulations qu’il a posées. Celle de l’élève reste, même si Pronote a aussi annulé puis rétabli le cours. Une exception : si l’élève retire une annulation de l’import puis annule lui-même le même jour, sans lecture qui maintienne le cours entre les deux, Memora ne distingue pas les deux annulations et peut lever la sienne.
- Règle provisoire ([à confirmer](decisions.md#choix-provisoires-de-limport-de-pronote-27)) : deux établissements reliés au même profil peuvent se contredire sur un créneau saisi : l’un annule, l’autre maintient. Le créneau reste alors affiché comme prévu, quel que soit l’ordre des lectures. Une annulation déjà posée est retirée et comptée dans `restored`. Une annulation non posée est comptée dans `uncertain`, à chaque import : l’écran doit dire de vérifier auprès de l’établissement. La règle vaut aussi avec un établissement déconnecté dont les données sont gardées ; les effacer lève la contradiction au prochain import. Elle ne vaut que pour les créneaux saisis : deux créneaux importés restent affichés chacun. Si l’élève a lui-même changé ce jour-là, son choix reste et la contradiction peut ne plus être signalée.
- Corriger une évaluation importée demande de lui choisir un chapitre, comme pour toute évaluation saisie.

### En base

Migration 0021, jouée après la 0023 : établissements (référence locale aléatoire, sans nom ni adresse), correspondances des matières, cours et notes, réponses sur les créneaux. Les correspondances restent après une déconnexion, pour qu’une reconnexion ne crée pas de doublon. `Imported::Erase` retire les évaluations et créneaux créés par l’import, avec les chapitres et préparations que l’élève y a ajoutés ; les matières restent, faute de suppression possible, ainsi que les notes reportées sur ses propres évaluations. Les annulations posées par l’import sur ses créneaux sont retirées, sauf si un autre établissement du profil a déjà confirmé la même : tous les cours qu’il a lus sur ce créneau ce jour-là sont annulés, et aucun n’était d’état inconnu lors de cette lecture.

La sauvegarde emporte les correspondances et la date du dernier succès, jamais l’accord, la connexion ni l’attente : un profil restauré est déconnecté.
