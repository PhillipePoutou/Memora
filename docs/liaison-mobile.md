# Liaison Swift et Kotlin

La crate `memora-mobile`, dans `mobile/`, expose le cœur Rust aux futurs clients iPhone (#40) et Android (#41). [UniFFI](https://mozilla.github.io/uniffi-rs/) 0.33.0 en tire les deux interfaces : le contrat n’est écrit qu’une fois, en Rust. Le cœur ne dépend pas d’UniFFI et la liaison ne contient aucune règle métier.

| Fichier | Rôle |
|---|---|
| `mobile/src/api.rs` | L’objet `Memora` et ses opérations |
| `mobile/src/dto.rs` | Objets échangés. Dates en `AAAA-MM-JJ`, instants en secondes Unix, identifiants en texte |
| `mobile/src/error.rs` | Erreurs typées |
| `mobile/src/worker.rs` | Fil qui possède SQLite, fermeture, annulation, paniques |
| `mobile/bindgen.rs`, `mobile/bindings.toml` | Générateur et réglages : module Swift `MemoraCore`, paquet Kotlin `memora.core` |
| `tests/vecteurs/j3-j100.tsv` | Vecteurs communs aux trois langages |

## Exposé

| Besoin | Opérations |
|---|---|
| Profil | `profiles`, `active_profile`, `create_profile`, `switch_profile` |
| Matière et chapitre | `subjects`, `suggested_subjects`, `create_subject`, `chapters` |
| Nouveau J | `draft_course`, `create_course` |
| Aujourd’hui | `due_groups` : une bulle par chapitre |
| Séance | `open_group`, `confirm_score`, `check_notion`, `flag_notion`, `finish_review` |
| Planning | `planning` par jour, semaine ou mois |
| Simulation | `simulate`, avec un texte pour les lecteurs d’écran |

En Swift et en Kotlin, `due_groups` s’écrit `dueGroups`. Une séance s’ouvre toujours par sa bulle, même pour un seul J : les checklists restent vides tant qu’un score manque.

**Pas encore exposé** : modifier un profil, une matière, un chapitre, un cours ou une notion ; prochaines échéances au-delà de la vue, courbe, déplacement d’un J, plafonds et redistribution ; contrôles et préparations, y compris dans le planning ; emploi du temps et suggestions, saisie groupée, historique, moyenne, J finis et entretien, aide après trois échecs, cartes et fiches, rappels, sauvegarde, catalogue des pictogrammes.

Pour ajouter une opération :

1. Ajouter dans `dto.rs` les objets qui manquent et leur conversion. Une énumération simple du cœur se déclare avec `#[uniffi::remote(Enum)]`, sans copie.
2. Ajouter dans `api.rs` une méthode `async` qui rend `Result<_, MemoraError>`, et tout faire dans `self.run`, conversions comprises. Elle n’appelle qu’un cas d’usage : une règle manquante s’ajoute au cœur.
3. Nommer dans `InvalidInput` les refus que l’écran doit rattacher à un champ. Sinon ils arrivent en `Other`, avec leur texte.
4. Garder les sources dans `mobile/src`, sans sous-dossier : l’empreinte du contrat en dépend.
5. Tester en Rust, puis relancer les tests Swift et Kotlin.

## Fils d’exécution

SQLite ne s’exécute que sur un fil Rust nommé `memora`, créé par `Memora.open`, migrations comprises. Les opérations sont `async` en Swift et `suspend` en Kotlin : l’appelant, fil graphique compris, n’attend jamais la base. Elles s’exécutent une à une, dans l’ordre des appels. Deux appels simultanés ne se mélangent donc pas.

En Kotlin, le tout premier appel charge JNA et la bibliothèque sur le fil appelant, 0,2 seconde environ sur un Mac : faire `Memora.open` dans `withContext(Dispatchers.IO)`. Ne pas appeler avec `Dispatchers.Unconfined` : la suite s’exécuterait sur le fil de la base.

## Durée de vie

Garder un seul `Memora` par base, pendant toute la vie de l’application. L’ouvrir dans une portée qui vit aussi longtemps : une ouverture Kotlin annulée au dernier instant peut laisser la base ouverte jusqu’à la fin du processus.

| Situation | Comportement |
|---|---|
| `shutdown()` pendant une opération | L’opération en cours se termine et rend sa réponse. Celles qui attendent échouent avec `Closed`, sans rien écrire. `shutdown` rend la main une fois le fichier fermé |
| Appel après `shutdown` | `Closed`. Un second `shutdown` est sans effet |
| Kotlin, `close()` de l’objet | Libère l’objet, à faire après `shutdown()`. Une opération en cours se termine. Un appel suivant lève `IllegalStateException`, une faute de programmation |
| Objet libéré sans `shutdown` | La base se ferme d’elle-même après l’opération en cours, sans qu’on puisse l’attendre |
| Coroutine Kotlin annulée | L’attente cesse aussitôt. Une opération pas encore commencée n’a pas lieu, une opération commencée va à son terme |
| `shutdown()` dans une coroutine déjà annulée | La fermeture est demandée sans être attendue. Pour l’attendre : `withContext(NonCancellable) { memora.shutdown() }` |
| `Task` Swift annulée | UniFFI ne transmet pas l’annulation : l’opération a lieu et sa réponse arrive. Tester `Task.isCancelled` avant l’appel |
| Processus arrêté | Chaque écriture est une transaction : faite en entier ou pas du tout |

Après une annulation ou un doute, relire, ou renvoyer la même demande : `create_course` et `finish_review` portent une clé, et une seconde demande identique rend le premier résultat. C’est ce qui évite la double validation après une mise en arrière-plan.

## Erreurs

Les opérations échouent par `MemoraError`, `MemoraException` en Kotlin. L’objet reste utilisable après chacune, sauf `Closed`. Une exception Kotlin y échappe : un texte coupé au milieu d’un emoji lève `CharacterCodingException`, avant Rust et sans rien écrire. Couper les textes par caractère entier.

| Erreur | Que faire |
|---|---|
| `Invalid` | `input` nomme le champ, `detail` est affichable. Un score hors de 0 à 100 donne `RecallScore` et la séance attend toujours le sien |
| `NotFound`, `Conflict` | Relire puis proposer de recommencer |
| `Closed` | Rouvrir |
| `ContractMismatch` | Interfaces et bibliothèque de deux versions : corriger la construction de l’application |
| `UnsupportedDatabase` | Base d’une version plus récente : demander une mise à jour, sans y toucher |
| `DiskFull`, `Storage` | Prévenir. `code` est le code étendu de SQLite |
| `Internal` | Défaut de Memora. L’opération est annulée, `place` donne le fichier et la ligne |

Une panique dans une opération devient `Internal`. Son message, qui peut citer un texte de l’élève, n’est ni transmis ni écrit. Les erreurs ne contiennent ni saisie, ni chemin, ni SQL. Les objets, eux, contiennent les données de l’élève : ne jamais les écrire dans un journal.

## Version

Les interfaces générées ne sont pas versionnées dans Git : elles se régénèrent avec la bibliothèque. Trois contrôles repèrent un écart :

- `Memora.open` exige la version du contrat, `memoraContract` en Swift et `MEMORA_CONTRACT` en Kotlin. Elle réunit la version de la crate et une empreinte de `mobile/src`. Différente, elle donne `ContractMismatch` avant toute ouverture. UniFFI ne vérifie pas, lui, les champs des objets.
- UniFFI vérifie au premier appel la signature de chaque fonction. Un écart arrête alors le programme en Swift et lève une exception en Kotlin : il ne peut venir que d’une application mal construite.
- Le générateur refuse une bibliothèque d’une autre compilation que la sienne.

L’empreinte ne couvre pas le cœur : corriger une règle sans changer le contrat garde la même version.

## Générer et tester

Rust, à la racine du dépôt :

```sh
cargo clippy -p memora-mobile --all-targets --features bindgen,provoked-panic --locked -- -D warnings
cargo test -p memora-mobile --features bindgen,provoked-panic --locked
```

Swift, sur macOS avec Xcode :

```sh
mobile/tests/foreign.sh swift
```

Kotlin sur la JVM, avec `kotlinc` et `java` dans le `PATH` :

```sh
mobile/tests/foreign.sh kotlin
```

Sans eux, sur un Mac avec Android Studio :

```sh
STUDIO="/Applications/Android Studio.app/Contents"
export JAVA_HOME="$STUDIO/jbr/Contents/Home"
KOTLINC="$STUDIO/plugins/Kotlin/kotlinc/bin/kotlinc" JAVA="$JAVA_HOME/bin/java" \
    mobile/tests/foreign.sh kotlin
```

Le script compile, génère les interfaces dans `target/liaison-swift` ou `target/liaison-kotlin`, puis exécute les tests. En Kotlin, il télécharge deux bibliothèques dans `target/jars` et vérifie leur somme SHA-256. Il active `provoked-panic`, une panique volontaire réservée aux tests : une application ne doit jamais l’activer.

La CI rejoue les tests Rust et Kotlin sous Linux. Les tests Swift se lancent à la main sur un Mac.

## Pour #40 et #41

Pas encore vérifié : la compilation de la bibliothèque pour iPhone et Android, et l’exécution sur simulateur, émulateur ou appareil. Le code Swift généré passe seulement la vérification de types avec les SDK iPhone et simulateur.

- iPhone : compiler `memora-mobile` pour `aarch64-apple-ios` et `aarch64-apple-ios-sim`, puis réunir les bibliothèques statiques dans un XCFramework. Le code généré se compile en mode Swift 6.
- Android : compiler pour les architectures retenues avec le NDK. JNA s’ajoute en `@aar`, les coroutines sont celles de l’application. Régler `android = true` dans `bindings.toml`, et `java_8_compatible = true` si la version minimale d’Android est inférieure à 28.
- Exclure la base des sauvegardes automatiques du système, ou décider du contraire, relève de ces tickets ([confidentialité](confidentialite.md)).

## Dépendances et licences

| Composant | Version | Licence | Où |
|---|---|---|---|
| UniFFI | 0.33.0, exacte | MPL-2.0 | Bibliothèque livrée et générateur |
| `futures-channel` | 0.3 | MIT ou Apache-2.0 | Bibliothèque livrée |
| JNA | 5.19.1 | Apache-2.0 ou LGPL-2.1 | Client Kotlin |
| kotlinx-coroutines | 1.11.0 | Apache-2.0 | Client Kotlin |
| `anyhow`, `sha2`, `futures-executor` | `Cargo.lock` | MIT ou Apache-2.0 | Génération, compilation et tests |

La MPL-2.0 s’applique aux fichiers d’UniFFI, pas au code de Memora. Une application distribuée doit la mentionner et dire où trouver les sources d’UniFFI.
