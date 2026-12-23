# Audit de la connexion Pronote (MJ-SYNC-001)

Établi les 22 et 23 décembre 2026, à partir de sources publiques et de la lecture du POC.

## Conclusion

- Aucune API publique destinée à une application d'élève n'a été trouvée.
- **La lecture directe par le protocole non officiel fonctionne pour l'emploi du temps** : le POC déclare l'avoir validée sur un compte élève réel. Sur le cas testé, l'obstacle principal n'est pas la faisabilité.
- **Décision du porteur du produit (23 décembre 2026)** : reprendre dans Memora l'intégration Pronote du POC. La saisie manuelle reste complète pour tous les champs, l'accès à Pronote reste en lecture seule et les secrets vont dans le stockage sécurisé de la plateforme. Ce choix remplace l'orientation « iCal officiel d'abord » de la première version de cet audit.
- **Risques qui demeurent** : le protocole n'est pas officiel, les CGVU n'autorisent ni l'ingénierie inversée ni le partage des identifiants, et une nouvelle version de Pronote peut couper l'accès. L'audit recommandait un avis juridique avant cette reprise, en particulier pour les mineurs.
- **Vérification reportée** : les [contrats communs](technique.md) demandent de vérifier les droits de connexion avant intégration. La décision engage la reprise sans cette vérification ; elle reste à faire.
- **Voies autorisées** : le lien iCal officiel pour l'emploi du temps et le partenariat avec Index Éducation restent les seules identifiées.

Cet audit n'est pas un avis juridique.

## POC examiné

Le POC est l'application [J-Method, renommée Méthodolo J][poc] (dépôt public, lu au commit `2a42af6` du 13 décembre 2026). Sa première version web, avec un connecteur Python local, reste au tag [`web-poc-final`][poc-web].

| Élément | Ce que fait le code | Validation déclarée par ses auteurs |
|---|---|---|
| Emploi du temps (iOS, Android) | Page officielle masquée, QR d'association, puis client HTTPS natif en lecture seule ([contrat][poc-contract]) | **Compte élève réel**, 17 novembre 2026, iPhone et Samsung, avec le [POC de connexion][poc-native] `native/` que les applications reprennent. ENT, double authentification et compte parent restaient à éprouver |
| Connexion directe (ordinateur) | Identifiant et mot de passe envoyés par le protocole natif | [Démonstration publique][poc-desktop] seulement |
| Connexion par ENT ou ÉduConnect | [Page mobile officielle][poc-ent], qui remet un jeton mobile | Comportement de la page observé le 4 décembre 2026. Aucune validation sur compte réel notée |
| Cahier de textes : contenus, devoirs, pièces jointes | [Lecture native][poc-notebook] | Sources divergentes. Un [message de commit][poc-download] déclare le téléchargement de pièces jointes vérifié sur compte réel (Android) ; la référence du protocole, rédigée juste avant, dit qu'aucun ne l'était. Un [défaut iOS][poc-ios-fix] de ce téléchargement a été corrigé le lendemain |
| Notes et moyennes publiées | [`DernieresNotes`][poc-grades], période courante | Aucune validation sur compte réel notée |
| Recherche d'établissement | [Annuaire non documenté][poc-directory] d'Index Éducation, à partir d'une position | Observé le 4 décembre 2026 |
| iCal (version web seulement) | [Lecteur partiel][poc-ical], qui suppose les annulations marquées « annulé » ou `STATUS:CANCELLED` | Aucune trace d'un essai sur un fichier réel |

Contrôles, absences d'enseignants : aucune lecture dédiée trouvée. Pour les annulations, le code lit `estAnnule` ; aucun cas réel n'est rapporté.

Sessions, d'après la [référence du protocole][poc-protocol] : jeton renouvelé à chaque connexion ; session perdue après environ deux heures d'inactivité (erreur 8, absente de la liste de pronotepy) ; erreur 25 après trop d'essais, avec arrêt d'au moins une heure ; double authentification non prise en charge en connexion directe. Secrets dans le Trousseau, Android Keystore ou DPAPI. Avec « Rester connecté », activé par défaut, le formulaire natif enregistre aussi le mot de passe.

Vérifications rejouées pour cet audit, sur données fictives et avec le réseau externe bloqué : les 10 tests Python du connecteur web et les 9 tests navigateur du script d'association passent. Les tests Swift et JVM des applications n'ont pas été lancés.

### Provenance et licences

La [déclaration des tiers][poc-third-party] du POC indique que ses implémentations du protocole sont fondées sur pronotepy (licence MIT, dont l'avis doit accompagner la reprise) et qu'aucune dépendance Pawnote sous GPL n'est introduite. Pour la recherche d'établissement et la connexion ENT, elle déclare qu'aucun code de Papillon (GPL-3.0) ni de Pawnote 0.19+ (GPL-3.0 ou ultérieure) n'a été repris. #27 (MJ-SYNC-002) devra reprendre l'avis MIT de pronotepy et n'importer aucun code GPL sans décision sur la licence de Memora, qui n'en a pas à ce jour. Le dépôt `jmethod` n'a pas non plus de fichier de licence pour son propre code : son auteur doit confirmer les droits de reprise.

Le porteur du produit pensait que ce code venait de Papillon. Comparaison rapide du 23 décembre 2026 entre `jmethod` (`2a42af6`) et [Papillon][papillon] (`f807308`, GPL-3.0) :

- aucune ligne identique d'au moins 40 caractères (espaces ignorés, imports et commentaires exclus) entre les fichiers TypeScript, JavaScript, Swift et Kotlin ;
- la connexion par ENT repose sur le même mécanisme dans les deux projets : point d'entrée `hookAccesDepuisAppli`, `loginState` et cookies de la page mobile de Pronote. Ces noms appartiennent à la page officielle, et le script de `jmethod` est rédigé différemment.

Rien ne contredit la déclaration. Cette comparaison ne prouve pas l'origine du code : elle ne détecte ni traduction ni reformulation, et les bibliothèques Pawnote, dont Papillon dépend, n'ont pas été comparées.

## Ce qui n'a pas pu être vérifié

- **Aucune connexion** n'a été faite à un serveur Pronote, d'établissement ou de démonstration. Les validations ci-dessus sont celles que le POC déclare, je ne les ai pas reproduites.
- Le contenu exact du fichier iCal élève : matière, salle, cours annulés, évaluations, devoirs, fenêtre couverte, fréquence de mise à jour, expiration et révocation du lien.
- Les conditions propres au programme partenaire et aux connecteurs (tarif, délai, contrat, liste exacte des champs exportés), et l'ouverture d'un tel accès à une application installée sur l'appareil de l'élève.
- Les conditions d'utilisation d'ÉduConnect et des ENT régionaux sur la saisie d'identifiants dans une application tierce.
- La page officielle d'aide de l'espace parents sur l'emploi du temps (serveur injoignable lors de l'audit).
- La position de la CNIL sur les applications tierces utilisant un compte élève : rien de précis n'a été trouvé.

## Sources disponibles

| Source | Statut | Ce qu'elle permet | Limites |
|---|---|---|---|
| Saisie manuelle | Toujours disponible | Tous les champs, pour tous les profils | Effort de l'élève |
| Lien iCal de l'espace élève | Officiel | Emploi du temps et événements de l'agenda ([fiche Index Éducation][ical-sync]) | Dépend de l'établissement ([guide tiers][takt]). La fiche citée se trouve dans la rubrique de l'Espace Professeurs : le parcours élève est à confirmer. Le guide tiers décrit un export depuis l'emploi du temps lui-même |
| Connecteurs partenaires | Officiel, sur contrat | Exports chiffrés « données de vie scolaire » et « emploi du temps » ([CGVU][cgvu], [page partenaires][partenaires]) | Voir ci-dessous |
| API HYPERPLANNING | Officielle | Inaccessible aux élèves, selon [pronotepy][pronotepy] | Hors périmètre |
| POC J-Method / Méthodolo J | Non officiel | Voir « POC examiné » | Dépend de la version de Pronote |
| Bibliothèques non officielles ([pronotepy][pronotepy] en Python, Pawnote en JavaScript, [essais en Rust][rust]) | Non officiel, protocole reconstitué | Cours, annulations, devoirs, notes, moyennes, évaluations, absences de l'élève, selon le code de pronotepy | Voir autorisations et maintenance |
| Forum de l'éditeur | — | Une [question d'avril 2025 sur une API][forum] n'a reçu aucune annonce d'API | Réponse d'un participant du forum, pas un engagement de l'éditeur |

### Voie partenaire

La [brochure 2026][brochure] annonce des partenariats sans exclusivité, avec une évaluation portant sur la pertinence, la sécurité, la conformité, la qualité de service, l'accessibilité et l'éthique. Elle exige des sociétés détenues à au moins 76 % par des acteurs européens et des données hébergées en France ou en Europe. Contact publié : `contact.partenaire@index-education.fr`.

Les connecteurs sont activés par l'établissement, pas par l'élève. La page partenaires les présente pour les établissements en mode hébergé, et signale en note que certains existent aussi en mode non hébergé. Les [CGVU][cgvu] comprennent notamment un export « emploi du temps opérationnel » depuis EDT non hébergé.

Les deux exports depuis PRONOTE hébergé sont conçus pour des environnements numériques de travail (ENT) : « Export des données de vie scolaire **vers un ENT** » et « Export automatisé de l'emploi du temps **vers un socle ENT** ». Memora n'est pas un ENT, et rien de consulté ne dit qu'un tel accès lui serait ouvert. L'export des données de vie scolaire passe par une délégation d'authentification CAS depuis un service tiers, « dans le but de les afficher » : cela ne permet pas de conclure que Memora pourrait conserver ces données sur l'appareil.

## Autorisations

- **Contrat Pronote** ([CGVU du 16 septembre 2026][cgvu]) : l'identifiant et le mot de passe sont strictement personnels et ne doivent pas être divulgués à des tiers (§ 10.1). L'éditeur rappelle aux clients et aux utilisateurs qu'il n'autorise pas l'ingénierie inversée du logiciel (§ 17). La saisie d'un mot de passe dans une application locale qui ne le transmet à personne d'autre que Pronote est une question d'interprétation, à soumettre à un juriste.
- **Position publique de l'éditeur** : en janvier 2025, des établissements ont relayé [sa mise en garde contre l'application Papillon][amiens] (statut non officiel, risque pour les identifiants, contournement des choix pédagogiques comme le calcul d'une moyenne non publiée). Le même courrier indique : « Cette pratique n'est pas illégale en soi, car justifiée par le fait que l'utilisateur renseigne volontairement ses informations de connexion et aussi par le fait que Papillon n'a pas de finalité commerciale. » La seconde condition ne vaudrait pas forcément pour Memora.
- **Précédent** : en 2021, le développement de la bibliothèque `pronote-api` a été interrompu à la demande de l'éditeur ([Wikipédia][wiki], source secondaire).
- **Mineurs** : le public comprend des collégiens. Avant tout import : information lisible, accord du représentant légal lorsqu'il est requis, déconnexion et suppression des données importées.

## Sessions

| Voie | Fonctionnement | Secret à protéger |
|---|---|---|
| iCal | Pas de session : téléchargement d'une adresse fournie par l'élève | L'adresse contient un jeton d'accès (paramètre `icalsecurise` dans le [code de pronotepy][clients]). La traiter comme un mot de passe |
| Partenaire (CAS) | Délégation d'authentification décrite par les CGVU | Détails non publics dans les sources consultées |
| Non officielle | QR code et code à 4 chiffres ([documentation QR][qr]), puis jeton renouvelé à chaque connexion, identifiant d'appareil stable, double authentification possible, parcours différents selon les ENT ([code][clients]) | Jeton de reconnexion, code de double authentification, identifiants ENT |

Dans tous les cas : secret dans le trousseau du système, seule une référence en base (objet « Connecteur » des [contrats communs](technique.md)), jamais dans les journaux, les messages d'erreur ou les rapports, jamais envoyé à un serveur Memora.

## Clients natifs

Clients prévus par l'[ADR 001](adr-001.md) : GPUI (Windows, macOS, Linux), SwiftUI (iOS), Kotlin (Android). Linux n'est pas couvert par le POC.

| Voie | Compatibilité attendue (non testée par cet audit) |
|---|---|
| iCal | Requête HTTPS et lecture d'un format texte standard : réalisable une fois dans le cœur Rust pour tous les clients |
| Partenaire | Une authentification CAS suppose une vue web ou un service intermédiaire, à préciser avec l'éditeur. Un service intermédiaire contredirait le fonctionnement local et demanderait une décision |
| Non officielle | Le POC l'a réalisée deux fois, en Swift et en Kotlin, avec des vecteurs de test communs. Pour un cœur Rust, il faudrait une troisième implémentation. Les [projets Rust publics][rust] n'ont pas été évalués |

La synchronisation en arrière-plan sur iOS et Android n'a pas été étudiée. Une actualisation à l'ouverture et à la demande suffit pour un premier lot.

## Compatibilité web

La maquette Orbite est web, les clients prévus sont natifs. Le POC web ne se connectait pas depuis le navigateur seul : il passait par un [connecteur Python sur la machine][poc-connector], et son import iCal prévoyait le blocage par le navigateur.

| Voie | Depuis une page web (non testé) |
|---|---|
| iCal | Un navigateur ne laisse lire la réponse d'un autre site que si celui-ci l'autorise (CORS). Ce n'est pas vérifié pour Pronote. À défaut : import d'un fichier `.ics` choisi par l'élève. Un relais serveur recevrait l'adresse secrète, contre la règle de la section « Sessions » : déconseillé sans décision explicite |
| Partenaire | Parcours CAS à préciser avec l'éditeur, avec un service côté serveur probable |
| Non officielle | Même contrainte CORS, et les identifiants transiteraient par une page ou un relais : déconseillé |

## Matrice de capacités et décision par champ

Colonne « Non officiel » : **Réel** = validé sur un compte élève réel selon le POC ; **POC** = lu par le POC, sans validation réelle établie ; **Code** = prévu par pronotepy seulement. Aucune de ces mentions ne prouve qu'un établissement donné publie la donnée.

| Champ | iCal officiel | Partenaire | Non officiel | Décision |
|---|---|---|---|---|
| Horaires | Annoncé (emploi du temps) | Export « emploi du temps » annoncé | **Réel** | **Reprise du POC**. Saisie manuelle sinon ; iCal en repli, à vérifier sur un fichier réel |
| Annulations | Non vérifié | Non vérifié | POC (`estAnnule`) | Reprise de `estAnnule`, à valider sur un cas réel. En iCal, inconnu. La disparition d'un événement ne vaut pas annulation |
| Matières | Non vérifié (au mieux dans le libellé des cours) | Non vérifié | POC (avec l'emploi du temps ; la validation réelle ne détaille pas les champs) | Import en correspondance à confirmer, saisie manuelle toujours possible |
| Devoirs | Non annoncé | Non vérifié | POC (cahier de textes : voir la divergence dans « POC examiné ») | Reprise à valider sur compte réel, saisie manuelle toujours possible |
| Contrôles | Non vérifié (les événements d'agenda ne sont pas des contrôles garantis) | Non vérifié | Code partiel (`Lesson.test`, signalement sur un cours) | **Saisie manuelle** |
| Notes | Non annoncé | Non vérifié | POC | Reprise à valider sur compte réel, saisie manuelle toujours possible |
| Moyennes | Non annoncé | Non vérifié | POC (moyennes publiées) | Reprise des seules moyennes publiées, à valider. Ne jamais présenter un calcul de Memora comme une moyenne officielle |
| Absences d'enseignants | Non vérifié | Non vérifié | Pas de champ dédié trouvé, au mieux le texte libre `Statut` | **Pas d'import**, saisie manuelle du cours annulé |

La disponibilité varie selon l'établissement pour toutes les voies : options activées, contenus publiés, mode d'hébergement et ENT.

« Non annoncé » : la fiche officielle ne cite que l'emploi du temps et l'agenda. « Non vérifié » : aucune source consultée ne permet de répondre. Les absences *de l'élève*, lues par pronotepy, ne sont pas demandées par le produit et ne doivent pas être collectées.

## Restrictions

- Lecture seule. Les bibliothèques non officielles savent aussi écrire (devoir marqué comme fait, messages) : ne rien reprendre de cela.
- Aucune couverture promise à l'utilisateur : elle varie selon l'établissement, ses publications et son mode d'hébergement.
- Minimisation : ni messagerie, ni absences ou sanctions de l'élève, ni noms d'enseignants ou de camarades.
- Une lecture ratée ou un champ indisponible ne supprime ni ne modifie aucune donnée locale. L'absence d'un élément dans une liste lue ne vaut jamais suppression ni annulation : la période couverte par la source n'est pas connue. Les révisions manuelles restent prioritaires (scénario T18).
- Données fictives uniquement dans le dépôt et les tests.

## Coût de maintenance

Appréciations qualitatives, sans chiffrage en jours.

| Voie | Coût | Motifs |
|---|---|---|
| Manuel | Nul au titre de la connexion | — |
| iCal | Faible à moyen | Format standard, mais libellés variables selon les établissements et lien à ressaisir s'il change |
| Partenaire | Élevé au départ, puis contractuel | Dossier, critères de la société, activation établissement par établissement |
| Non officiel | Élevé et non maîtrisable | pronotepy est en [maintenance seule][pronotepy] et a publié des correctifs de compatibilité en septembre 2025, puis en mars, août et septembre 2026 ([versions][releases]). Une nouvelle version de Pronote peut couper l'accès. Les ENT ajoutent des parcours à entretenir. Entre le 17 novembre et le 5 décembre 2026, le POC a dû traiter l'expiration de session, les redirections ENT et un navigateur refusé par Pronote |

## Interface de lecture et faux fournisseur

[`src/school.rs`](../src/school.rs) définit le port `SchoolSource`, [`src/school/fake.rs`](../src/school/fake.rs) le faux fournisseur. Le premier adaptateur réel est la crate [`memora-pronote`](pronote.md) (#27) ; le cœur reste sans accès réseau.

| Situation | Valeur | Conduite attendue |
|---|---|---|
| Source disponible, champ fourni (liste éventuellement vide) | `Ok(Available)` | Importer (MJ-SYNC-002) |
| Aucun fournisseur | `Ok(Unavailable(NoProvider))` | Mode manuel |
| Champ non géré par le fournisseur | `Ok(Unavailable(NotSupported))` | Saisie manuelle |
| Champ non publié par l'établissement | `Ok(Unavailable(NotShared))` | Saisie manuelle, l'expliquer |
| Réseau, délai, maintenance, quota | `Err(Transient)` | Réessayer plus tard, garder les données |
| Session expirée ou révoquée | `Err(Unauthorized)` | Proposer de se reconnecter, sans réessai automatique |
| Format ou version non compris | `Err(Incompatible)` | Ne rien importer, signaler, sans réessai |
| Annulation impossible à déterminer | `Lesson.cancelled = None` | Ne pas afficher « maintenu » |

Le faux fournisseur simule les sept lectures pour que les écrans et l'import puissent être développés. Cela ne dit rien de ce qu'un fournisseur réel saura lire : la matrice ci-dessus fait foi.

Contrats communs : les dates restent au format `AAAA-MM-JJ`, les objets lus portent un identifiant externe, sauf la moyenne (`Average`, rattachée à la matière et à la période en cours), dont la clé d'import reste à définir dans MJ-SYNC-002, et aucun secret ne traverse le port. Le rattachement au compte et à la source, l'état du connecteur, la dernière synchronisation et l'unicité des correspondances relèvent du stockage, donc de MJ-SYNC-002.

Correspondance avec les erreurs vues par le POC : erreur 25 → `Transient` avec `retry_after` d'au moins une heure ; session perdue → reconnexion par le fournisseur, puis `Unauthorized` si elle échoue ; double authentification à faire → `Unauthorized`. MJ-SYNC-002 a complété le port : salle, indicateurs bonus et facultatif des notes, mention réduite à « absent » ou « non noté ».

## Ce que MJ-SYNC-002 (#27) devra porter

Chemins dans `jmethod` à `2a42af6`. Aucun code n'est porté par cet audit. `…/pronote` désigne `apps/android/shared/src/commonMain/kotlin/fr/jmethod/app/pronote`.

| Chemin | Rôle |
|---|---|
| `native/shared/protocol-reference.md`, `protocol-vectors.json` | Protocole, sessions, erreurs, vecteurs synthétiques : référence pour le cœur Rust |
| `…/pronote/PronoteCrypto.kt`, `PronoteClient.kt` ; `apps/ios/JMethod/Pronote/ProtocolCrypto.swift`, `ProtocolCodec.swift`, `PronoteClient.swift` | Chiffrement, transport, lecture de l'emploi du temps |
| `…/pronote/PronotePolicy.kt`, `PronoteGuards.kt`, `PronoteSessionGuard.kt` | Liste blanche en lecture seule, contrôle des adresses, expiration et blocage après trop d'essais |
| `native/shared/CONTRACT.md`, `PronoteAutomation.js` | Association par la page officielle et QR (téléphone) |
| `native/shared/ent-login.md`, `PronoteEntHook.js`, `apps/desktop-helpers/` | Connexion ENT ou ÉduConnect, dont les auxiliaires macOS et Windows |
| `native/shared/school-directory.md`, `…/pronote/SchoolDirectory.kt` | Recherche d'établissement (envoie une position approximative à Index Éducation) |
| `…/pronote/LoginStore.kt`, `SessionVault.kt` ; `KeystoreSealer.kt`, `TokenVault.kt` (Android), `DesktopStores.kt` (macOS, Windows), `PronoteKeychain.swift` (iOS) | Secrets dans le stockage sécurisé. Rien pour Linux : à écrire |
| `native/shared/notebook-reference.md`, `notebook-vectors.json`, `…/pronote/Notebook.kt` | Devoirs, contenus, pièces jointes |
| `…/pronote/SchoolGradeRules.kt`, `docs/today-dashboard.md` | Notes et moyennes publiées |
| `…/pronote/PronoteEventMapper.kt`, `apps/ios/JMethod/Pronote/LessonConverter.swift` | Correspondance vers les créneaux locaux |

À décider dans #27 : conserver ou non le mot de passe (le POC le fait par défaut avec « Rester connecté »), et la synchronisation en arrière-plan.

## Suite proposée

1. MJ-SYNC-002 : partir du POC, pour l'emploi du temps d'abord (seule lecture dont la validation réelle est claire), avec l'avis MIT de pronotepy.
2. Valider sur compte réel chaque champ ajouté ensuite, dont une annulation pour la partie « cours ensuite annulé » de T18. Aucune donnée réelle dans le dépôt.
3. Prévoir avant ouverture à des mineurs : information, accord du représentant légal et avis juridique.
4. Facultatif : vérifier un fichier iCal réel et contacter le programme partenaire, comme voies de repli autorisées.

[cgvu]: https://www.index-education.com/contenu/telechargement/doc/CGVU-INDEX-EDUCATION-2026.pdf
[partenaires]: https://www.index-education.com/fr/pronote-info326-connecteurs-partenaires.php
[brochure]: https://www.index-education.com/contenu/telechargement/doc/brochure-partenaires-pronote-2026.pdf
[ical-sync]: https://docs.index-education.com/docs_fr/fr-pronote-support-fiche-158-3290-synchroniser-son-emploi-du-temps--son-agenda-pronote-avec-son-agenda-personnel.php
[takt]: https://takt.day/fr/guides/pronote-exporter-emploi-du-temps
[forum]: https://forum.index-education.com/questions/11436/quand-pronote-fournira-elle-une-interface-de-programmation-dapplication-api
[qr]: https://docs.index-education.com/docs_en/en-pronote-support-page-1569-5280-connecting-for-the-first-time-from-a-smartphone-via-qr-code.php
[pronotepy]: https://github.com/bain3/pronotepy
[clients]: https://github.com/bain3/pronotepy/blob/master/pronotepy/clients.py
[releases]: https://github.com/bain3/pronotepy/releases
[amiens]: https://college-compere-morel-breteuil.60.ac-amiens.fr/recommandations-relatives-a-lapplication-papillon/
[wiki]: https://fr.wikipedia.org/wiki/Pronote
[rust]: https://github.com/julesjung/libellule
[poc]: https://github.com/hadrienl/jmethod/tree/2a42af6833b305f33dca8305d642ee1344fd736d
[poc-web]: https://github.com/hadrienl/jmethod/tree/web-poc-final
[poc-native]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/README.md
[poc-desktop]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/apps/android/README.md
[poc-ent]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/shared/ent-login.md
[poc-notebook]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/shared/notebook-reference.md
[poc-grades]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/docs/today-dashboard.md
[poc-directory]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/shared/school-directory.md
[poc-contract]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/shared/CONTRACT.md
[poc-download]: https://github.com/hadrienl/jmethod/commit/5e95ddb
[poc-ios-fix]: https://github.com/hadrienl/jmethod/commit/d1997ae
[poc-third-party]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/shared/THIRD_PARTY.md
[papillon]: https://github.com/PapillonApp/Papillon/tree/f807308
[poc-protocol]: https://github.com/hadrienl/jmethod/blob/2a42af6833b305f33dca8305d642ee1344fd736d/native/shared/protocol-reference.md
[poc-ical]: https://github.com/hadrienl/jmethod/blob/web-poc-final/src/lib/icalParser.ts
[poc-connector]: https://github.com/hadrienl/jmethod/blob/web-poc-final/docs/pronote-unofficial.md
