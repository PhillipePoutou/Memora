# Audit de la connexion Pronote (MJ-SYNC-001)

Établi le 22 décembre 2026, à partir de sources publiques seulement.

## Conclusion

- Aucune API publique destinée à une application d'élève n'a été trouvée.
- **Recommandé, à confirmer** : la saisie manuelle pour tous les champs. Le seul import à étudier est le **lien iCal officiel** de l'emploi du temps, activé par l'élève, si son établissement le propose et après vérification sur un fichier réel.
- **Déconseillé en l'état** : la reproduction du protocole privé de Pronote (bibliothèques non officielles) et la collecte des identifiants Pronote, ENT ou ÉduConnect.
- **À instruire avant d'espérer les notes ou les devoirs** : un partenariat avec Index Éducation.

Cet audit n'est pas un avis juridique.

## Ce qui n'a pas pu être vérifié

- **Application existante (POC)** : elle n'a pas été examinée. Son code n'est pas dans ce dépôt, et la recherche dans le code des dépôts GitHub du même propriétaire n'a rien donné. Son connecteur, sa méthode d'authentification et les champs qu'il lisait restent inconnus.
- **Aucune connexion** n'a été faite à un serveur Pronote, d'établissement ou de démonstration. Rien ci-dessous n'a été observé sur un compte réel.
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

Clients prévus par l'[ADR 001](adr-001.md) : GPUI (Windows, macOS, Linux), SwiftUI (iOS), Kotlin (Android).

| Voie | Compatibilité attendue (non testée) |
|---|---|
| iCal | Requête HTTPS et lecture d'un format texte standard : réalisable une fois dans le cœur Rust pour tous les clients |
| Partenaire | Une authentification CAS suppose une vue web ou un service intermédiaire, à préciser avec l'éditeur. Un service intermédiaire contredirait le fonctionnement local et demanderait une décision |
| Non officielle | pronotepy (Python) et Pawnote (JavaScript) ne s'intègrent pas tels quels à un cœur Rust : réécriture ou moteur embarqué. Les [projets Rust publics][rust] n'ont pas été évalués |

La synchronisation en arrière-plan sur iOS et Android n'a pas été étudiée. Une actualisation à l'ouverture et à la demande suffit pour un premier lot.

## Compatibilité web

La maquette Orbite est web, les clients prévus sont natifs.

| Voie | Depuis une page web (non testé) |
|---|---|
| iCal | Un navigateur ne laisse lire la réponse d'un autre site que si celui-ci l'autorise (CORS). Ce n'est pas vérifié pour Pronote. À défaut : import d'un fichier `.ics` choisi par l'élève. Un relais serveur recevrait l'adresse secrète, contre la règle de la section « Sessions » : déconseillé sans décision explicite |
| Partenaire | Parcours CAS à préciser avec l'éditeur, avec un service côté serveur probable |
| Non officielle | Même contrainte CORS, et les identifiants transiteraient par une page ou un relais : déconseillé |

## Matrice de capacités et décision par champ

« Code » signifie qu'une bibliothèque non officielle prévoit la lecture. Ce n'est pas la preuve qu'un établissement publie la donnée.

| Champ | iCal officiel | Partenaire | Non officiel | Décision |
|---|---|---|---|---|
| Horaires | Annoncé (emploi du temps) | Export « emploi du temps » annoncé | Code (`Lesson.start`, `end`) | **Import iCal candidat**, à vérifier sur un fichier réel. Saisie manuelle sinon |
| Annulations | Non vérifié | Non vérifié | Code (`Lesson.canceled`, `status`) | **Inconnu** tant qu'un fichier réel n'a pas montré comment elles sont marquées. La disparition d'un événement ne vaut pas annulation |
| Matières | Non vérifié (au mieux dans le libellé des cours) | Non vérifié | Code (`Subject`) | **Saisie manuelle**. L'import pourra seulement proposer une correspondance à confirmer |
| Devoirs | Non annoncé | Non vérifié | Code (`Homework`) | **Saisie manuelle** |
| Contrôles | Non vérifié (les événements d'agenda ne sont pas des contrôles garantis) | Non vérifié | Code partiel (`Lesson.test`, signalement sur un cours) | **Saisie manuelle** |
| Notes | Non annoncé | Non vérifié | Code (`Grade`) | **Saisie manuelle** |
| Moyennes | Non annoncé | Non vérifié | Code (`Average`) | **Pas d'import**. Ne jamais présenter un calcul de Memora comme une moyenne officielle |
| Absences d'enseignants | Non vérifié | Non vérifié | Pas de champ dédié trouvé, au mieux le texte libre `Lesson.status` | **Pas d'import**, saisie manuelle du cours annulé |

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
| Non officiel | Élevé et non maîtrisable | pronotepy est en [maintenance seule][pronotepy] et a publié des correctifs de compatibilité en septembre 2025, puis en mars, août et septembre 2026 ([versions][releases]). Une nouvelle version de Pronote peut couper l'accès. Les ENT ajoutent des parcours à entretenir |

## Interface de lecture et faux fournisseur

[`src/school.rs`](../src/school.rs) définit le port `SchoolSource`, [`src/school/fake.rs`](../src/school/fake.rs) le faux fournisseur. Aucun adaptateur réel, aucun accès réseau, aucune écriture en base.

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

Contrats communs : les dates restent au format `AAAA-MM-JJ`, les objets lus portent un identifiant externe, sauf la moyenne (`Average`, rattachée à la matière et à la période en cours), qui n'est pas importée, et aucun secret ne traverse le port. Le rattachement au compte et à la source, l'état du connecteur, la dernière synchronisation et l'unicité des correspondances relèvent du stockage, donc de MJ-SYNC-002.

## Suite proposée

1. Obtenir le code du POC, ou confirmer qu'il est abandonné.
2. Faire vérifier un fichier iCal élève réel par son titulaire (ou son représentant légal), hors dépôt, et n'en rapporter que la structure avec des valeurs fictives.
3. Décider s'il faut contacter le programme partenaire.
4. Réduire MJ-SYNC-002 à l'emploi du temps tant que les autres champs n'ont pas de source autorisée. La partie « cours ensuite annulé » de T18 dépend du point 2.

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
