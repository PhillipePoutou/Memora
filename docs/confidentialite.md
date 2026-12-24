# Confidentialité des données scolaires et des mineurs (MJ-PRIV-001)

Établi le 23 décembre 2026 pour le ticket [#54](https://github.com/PhillipePoutou/Memora/issues/54). **Ce document n’est pas un avis juridique.** Il prépare le travail et liste ce qu’un juriste doit trancher.

- **[Règle]** : texte officiel contraignant, cité en lien.
- **[CNIL]** : recommandation ou guide de la CNIL. Non contraignant, mais c’est la référence retenue.
- **[Interprétation]** : lecture faite pour Memora, qui peut être fausse.
- **[Juriste]** : à faire valider avant l’ouverture du service concerné.
- **[Provisoire]** : choix prudent, en attente de décision. Repris dans le [registre](decisions.md).

Aujourd’hui, seul le stockage local existe : profils, programmes, préférences, matières, plafonds, indisponibilités, chapitres, cours, notions, cycles, séances et leurs cases, résultats des révisions, déplacements de J, clés de saisie et de validation, évaluations et leurs préparations, emploi du temps, cartes, fiches et paquets, réglages des rappels, documents avec leurs textes et leurs brouillons de cours. Le cœur sait y ajouter l’import de Pronote (correspondances, accord déclaré, attente), qu’aucun écran n’utilise encore. L’analyse des documents existe dans le cœur, coupée et sans fournisseur. Tout le reste est une exigence pour un ticket à venir.

## Principes

1. L’application fonctionne en entier sans compte, sans réseau et sans service externe. Refuser un service n’enlève rien au parcours manuel.
2. Quatre usages séparés, chacun avec son propre accord et son propre retrait. En activer un n’en active aucun autre.
3. Tout service externe est désactivé au départ, pour tous les âges.
4. Ni publicité, ni mesure d’audience, ni revente, ni entraînement de modèles avec les données des élèves.
5. Une donnée qui n’est pas nécessaire n’est pas demandée. Ne sont jamais collectés : adresse postale, photo de l’élève, absences ou sanctions, messagerie, santé. Seule exception : la mention « absent » portée à la place d’une note, sans motif (#14).

## Les quatre usages

| | Stockage local | Synchronisation des J | Synchronisation des copies | Envoi ponctuel pour analyse |
|---|---|---|---|---|
| Finalité | Réviser sur cet appareil | Retrouver ses révisions sur un autre appareil | Retrouver ses pièces sur un autre appareil | Extraire ou expliquer une pièce choisie |
| Ce qui sort de l’appareil | Rien | Nom de profil, niveau et historique des programmes, préférences, matières, plafonds et indisponibilités, chapitres, cours, notions, fiches, cartes, cycles, déplacements, séances, évaluations, préparations, scores et notes, y compris ceux importés de Pronote | Pièces et leurs dérivés | Les pages choisies, recadrées et masquées, ou les passages choisis pour créer des supports |
| Destinataire | Personne | Serveur Memora et son hébergeur | Les mêmes | Serveur Memora s’il sert de relais, puis fournisseur d’IA |
| Accord | Aucun service à accepter | Création du compte, puis activation | Activation distincte | À chaque envoi, après aperçu |
| Retrait | Suppression dans l’application | Désactivation, ou suppression du compte | Désactivation, qui efface les copies du serveur | Annulation avant envoi, puis suppression du résultat |
| Si refusé | — | L’appareil garde tout, export possible (#42) | Les J se synchronisent sans aucun document | Saisie manuelle |
| Ticket | #3, livré en partie | #43, #44 | #44 | #28 à #32 |

L’écran d’accord de chaque usage reprend la ligne « Ce qui sort de l’appareil » en entier. Aucune autre donnée scolaire ne sort. La création du compte annonce à part les données de compte et techniques : courriel, tranche d’âge, preuve des accords, contact du parent, appareils enregistrés, marques de suppression, journaux.

La lecture de Pronote (#27) est un cinquième flux, de l’appareil vers le serveur de l’établissement, sans passer par Memora. Voir [plus bas](#27--pronote).

## Matrice par type de donnée

Accès local : toute personne qui ouvre la session du système peut lire les profils de l’appareil. La séparation entre profils évite les mélanges, elle ne protège pas d’un proche ([décision #3](decisions.md)). « Équipe » désigne les personnes qui exploitent le futur serveur.

Toutes les durées sur serveur sont **[Provisoire]**.

| Donnée | Finalité | Accès | Durée locale | Durée sur serveur | Suppression |
|---|---|---|---|---|---|
| Nom de profil (un pseudonyme suffit) | Distinguer les profils | Appareil, puis compte propriétaire | Jusqu’à suppression du profil | Vie du compte | Avec le profil |
| Niveau, spécialités, historique des programmes | Proposer les matières | Idem | Idem | Vie du compte | Idem |
| Établissement (facultatif) | Repère de l’élève, connexion Pronote | Appareil seulement | Idem | **Jamais envoyé** | En vidant le champ |
| Matières, dont nom d’enseignant (facultatif, donnée d’un tiers) | Organiser les cours | Appareil, puis compte. Nom d’enseignant : appareil seulement | Idem | Vie du compte, sans le nom d’enseignant | Avec la matière ou le profil |
| Plafonds et jours d’indisponibilité (dates seulement, sans motif) | Répartir la charge | Appareil, puis compte | Idem | Vie du compte | À l’unité ou avec le profil |
| Chapitres (titre, description), cours (titre, description, date, échéance), notions (titre, ordre, signal difficile) | Organiser ce qui est à réviser. Texte libre : il peut citer un tiers ou révéler une difficulté | Appareil, puis compte | Idem | Vie du compte | À l’unité ou avec le profil |
| Évaluations : matière, chapitres, type, date, état, source, note ou mention (« absent », « non noté », sans motif), barème, coefficient | Préparer les contrôles, garder les notes | Appareil, puis compte. Équipe : aucun accès courant | Idem | Vie du compte, sans le nom d’enseignant | À l’unité ou avec le profil |
| Préparations d’un contrôle : évaluation, chapitre, jour accepté, jour où elle a été faite. Sans score. La proposition et son refus ne sont pas enregistrés (#19). Leur nombre peut révéler une difficulté scolaire | Répartir les révisions avant un contrôle | Appareil, puis compte. Équipe : aucun accès courant | Tant que l’évaluation existe et n’est pas annulée | Vie du compte | Avec l’évaluation, à son annulation, ou avec le profil |
| Réglages des rappels : par type, activé ou non et heure | Rappeler à l’heure choisie | Appareil seulement **[Provisoire]** | Avec le profil | **Jamais envoyés** **[Provisoire]** | Avec le profil. Désactiver garde l’heure |
| Rappels : type et instant, texte fixe sans matière, chapitre, note ni nom. Visibles sur l’écran verrouillé. Sur ordinateur, calculés et envoyés par Memora ouverte (#33) | Prévenir l’élève | Système de l’appareil, et toute personne qui voit l’écran | La file à venir reste en mémoire. Une notification affichée suit les réglages du système | **Jamais envoyés** | Désactivé, fait ou reporté, le rappel ne part pas |
| Journal des rappels partis (`rappels-envoyes.txt`) : type et instant, rien d’un élève ni d’un profil | Ne rien envoyer deux fois | Appareil seulement | Tant que le dossier de Memora existe | **Jamais envoyé**, absent des sauvegardes | Avec le dossier de Memora. La suppression d’un profil ne le modifie pas |
| Nom d’enseignant d’une évaluation (facultatif, donnée d’un tiers) | Repère de l’élève | Appareil seulement | Idem | **Jamais envoyé** | En vidant le champ ou avec l’évaluation |
| Emploi du temps : créneaux (matière, jour, heures, lieu facultatif en texte libre, période, source), annulations et déplacements, semaines A et B. Il dit où se trouve l’élève, souvent mineur, et quand | Voir sa journée et sa semaine | Appareil seulement **[Provisoire]** | Idem | **Jamais envoyé** **[Provisoire]** | Créneau avec ses exceptions, repère de semaine à l’unité, ou avec le profil |
| Cartes (recto et verso, ou texte à trous avec la place des trous et les solutions), fiches (titre, texte), leurs rédactions précédentes, paquets (nom) et liaisons aux chapitres, cours et notions. Texte libre : il peut citer un tiers | Réviser | Appareil, puis compte | Idem | Vie du compte | À l’unité, avec toutes les rédactions, ou avec le profil. Corriger une carte garde l’ancien texte jusqu’à sa suppression |
| Images des fiches (illustrations, schémas) : photos ou dessins choisis par l’élève, qui peuvent montrer un tiers ou son nom. Métadonnées (lieu, appareil, date) retirées à l’ajout, sauf dans un bloc d’une version plus récente, gardé sans être lu | Réviser | Appareil, puis compte | Idem | Vie du compte, comme la fiche | Avec la fiche. Une image retirée d’une fiche reste avec ses anciennes rédactions jusque-là |
| Fichier d’une fiche exportée : titre, blocs et images, sans nom de profil, identifiant, matière ni liaison | Transférer une fiche | Qui détient le fichier | Choisie par l’élève : Memora ne peut pas l’effacer | **Jamais envoyé** par Memora | Par l’élève |
| Page à imprimer : la fiche entière, titre, blocs et images, sans nom de profil, identifiant, matière ni liaison. Écrite dans le sous-dossier `impression` des données, lisible par ce seul compte sur macOS et Linux | Imprimer | Appareil seulement, et l’application qui l’ouvre | Jusqu’à l’impression suivante, la fermeture de Memora ou son prochain lancement. Ce qu’en garde l’application d’impression échappe à Memora | **Jamais envoyée** par Memora | Automatique |
| Clés de saisie : identifiant aléatoire lié au cours et au J0 créés, sans contenu | Ne pas créer deux fois un cours soumis deux fois | Appareil seulement | Tant que le cours existe | **Jamais envoyées** | Avec le cours ou le profil |
| Cycles (palier visé, palier perdu après un zéro, date prévue) et résultats de chaque révision (date, date prévue, palier, seuil, score), avec le motif de l’intervalle qui suit un palier validé (nombre d’essais retenus, coefficient, fenêtre, délai). Les statistiques (#11) en sont calculées à la lecture, sans rien enregistrer de plus. Ils peuvent révéler une difficulté scolaire | Calculer les J, statistiques | Appareil, puis compte. Équipe : aucun accès courant | Idem | Vie du compte | Avec le cours ou le profil |
| Déplacements d’un J : date quittée, nouvelle date, origine (proposition acceptée ou choix de l’élève). La proposition et son refus ne sont pas enregistrés (#17), ni l’aperçu d’un déplacement volontaire et ses conflits (#18). Annuler un déplacement efface sa ligne | Montrer la date initiale, garder le tour du J, respecter les dates choisies | Appareil, puis compte. Équipe : aucun accès courant | Tant que le cycle existe, ou jusqu’à son annulation (#18) | Vie du compte | À l’annulation, ou avec le cours ou le profil |
| Séances : score confirmé, notions cochées avec leur titre d’alors, suite décidée. Une séance restée ouverte garde son score | Reprendre une séance, ne la compter qu’une fois. Elles peuvent révéler une difficulté scolaire | Appareil, puis compte. Équipe : aucun accès courant | Tant que le cycle existe. Une séance rendue obsolète est effacée si une suivante s’ouvre, sinon elle reste, par exemple sur un cycle archivé entre-temps | Vie du compte | Avec le cours ou le profil |
| Clés de validation : identifiant aléatoire lié à la séance terminée, sans contenu | Ne pas valider deux fois | Appareil seulement | Comme la séance | **Jamais envoyées** | Avec la séance |
| Pièces : photos de cahier, copies, sujets | Garder et analyser ses documents | Appareil. Compte si copies synchronisées | Jusqu’à suppression par l’élève | Tant que la synchronisation des copies est active | À l’unité, avec tous les dérivés |
| Dérivés : recadrage, vignette, texte extrait, transcription, analyse, brouillon, index | Comprendre la pièce | Comme la pièce | Comme la pièce. Brouillon abandonné : 30 jours | Comme la pièce | Avec la pièce |
| Activation de l’analyse : date et version du texte accepté. Sa présence dit que l’élève a déclaré 15 ans ou plus | Ne rien envoyer sans accord | Appareil seulement, hors des sauvegardes | Jusqu’à la coupure de l’analyse | **Jamais envoyée** | Coupure |
| Tâches d’analyse : clé aléatoire, fournisseur, date et empreinte de l’accord, état, référence donnée par le fournisseur. Ni image ni texte | Prouver l’accord, reprendre sans second envoi | Appareil seulement, hors des sauvegardes | Tant que le document existe **[Provisoire]** | La clé part avec les pages. La référence est renvoyée au seul fournisseur qui l’a donnée | Avec le document |
| Effacements dus au fournisseur : clé aléatoire, nom du fournisseur, sa référence s’il en a donné une, et date. Sans lien vers le document | Faire effacer une demande close | Appareil seulement, hors des sauvegardes | Jusqu’à l’effacement, 30 jours au plus | La clé et la référence lui sont renvoyées | Automatique |
| Brouillon de cours (#29) : matière, chapitre, résumé, notions et passages douteux tirés du texte d’un document. Il peut citer un tiers | Préparer un cours avant de le créer | Appareil seulement, hors des sauvegardes | Non accepté : 30 jours sans changement. Accepté : avec le document | **Jamais envoyé** | Abandon, purge, retrait d’une page ou suppression du document |
| Copie corrigée (#30) : évaluation rattachée, réponses, annotations, points, explications, cause des erreurs, réponse à la proposition. Révèle une difficulté scolaire et peut citer un tiers | Comprendre ses erreurs et adapter ses révisions | Appareil seulement, hors des sauvegardes et de la synchronisation | Jusqu’au détachement, ou à la suppression du document ou de l’évaluation. Réponses : avec le document | **Jamais envoyé** | Détachement, retrait d’une page, suppression du document ou de l’évaluation |
| Sujets blancs (#31, #49) : exemples choisis, avec l’enseignant de la matière et l’année scolaire, indications sur ses contrôles (choix et nombres), sujets, réponses attendues, copies remplies, corrections et note indicative. Révèlent une difficulté scolaire | S’entraîner | Appareil seulement, hors des sauvegardes et de la synchronisation. Les PDF sont écrits là où l’élève le demande : Memora ne peut plus les effacer | Jusqu’à la suppression du sujet. Un sujet composé reste après la suppression d’un exemple, et garde le nom de l’enseignant du jour où il a été préparé. Ce nom ne part jamais à l’analyse et n’est pas imprimé | Pour composer : textes relus des exemples choisis, noms de la matière et des chapitres, titres des notions, consigne. Pour corriger : texte relu de la copie, sujet et réponses attendues | Suppression du sujet, de la matière, ou de la photo pour sa correction |
| Pages ou passages envoyés pour analyse | Une seule analyse | Relais, fournisseur d’IA | Copie de travail effacée à la fin | Relais : 24 heures au plus, pour reprendre un échec. Fournisseur : aucune conservation, ou 30 jours au plus par contrat | Automatique |
| Secrets et identifiant de connexion Pronote, adresse de l’instance | Lire l’emploi du temps et les champs retenus | Stockage sécurisé du système | Jusqu’à déconnexion | **Jamais envoyés** | Déconnexion |
| Correspondances Pronote (référence locale de l’établissement, sans son adresse, source, identifiants distants, dernières valeurs reçues, réponses de l’élève), date du dernier import et de l’accord déclaré, attente demandée par Pronote | Éviter les doublons, y compris après une reconnexion, reconnaître une correction, ne pas insister | Appareil seulement | Accord : jusqu’à la déconnexion. Correspondance : aussi après le retrait d’un objet, pour qu’il ne revienne pas | **Jamais envoyées** | Déconnexion avec effacement, sauf celles des matières |
| Données importées de Pronote | Préremplir | Appareil, puis compte comme leurs équivalents saisis | Comme leurs équivalents saisis | Idem | Choix à la déconnexion : garder ou effacer |
| Adresse de courriel du compte, sessions | Se connecter | Compte, équipe habilitée | Session dans le stockage sécurisé | Vie du compte. Session inactive : 90 jours | Avec le compte |
| Tranche d’âge déclarée | Appliquer le bon parcours d’accord | Appareil, compte, équipe habilitée | Tant qu’un service externe est actif | Vie du compte | Avec le compte, ou au retrait du dernier service |
| Preuve des accords, du mineur et du parent : usage, date, version du texte, retrait | Prouver l’accord ([RGPD, art. 7.1][rgpd2]) | Compte, équipe habilitée | Tant que le service est actif | Vie du compte, puis durée à fixer **[Juriste]** | Après cette durée |
| Contact du parent (courriel), avant 15 ans | Recueillir l’accord, prévenir d’un changement | Équipe habilitée | — | Jusqu’aux 15 ans déclarés ou à la suppression du compte | Automatique, après l’avoir prévenu |
| Justificatifs servant à vérifier le parent | Vérifier une fois | Traitement automatique | — | Aucune conservation | Dès la vérification |
| Appareils enregistrés : identifiant aléatoire, nom choisi, dernier contact | Synchroniser, révoquer | Compte, équipe habilitée | Vie du compte | Jusqu’à révocation, puis 12 mois sans le nom. Une session (#43) révoquée est effacée aussitôt, sans rien garder | Automatique |
| Rattachement d’un profil : identifiants aléatoires du compte et du profil distant, clé de la demande. Ni adresse, ni jeton. Absent de l’archive | Retrouver la copie distante, ne pas l’envoyer deux fois | Appareil | Jusqu’au détachement ou à la suppression du compte | Ces mêmes identifiants, vie du compte | Avec le profil, au détachement ou avec le compte |
| Journal de synchronisation : objets changés, copie de leur dernier état commun, opérations sans réponse, version du texte accepté (#44). Ni jeton, ni adresse | Reprendre après une coupure, fusionner sans rien écraser | Appareil seulement, absent de l’archive | Opérations : jusqu’à la réponse du service. État commun : jusqu’au détachement | Celles de l’objet | Avec le rattachement ou le profil |
| Résultats contradictoires d’un même J : les deux suites entières, puis date, palier et score de la suite écartée (#44) | Laisser l’élève choisir, ne pas reposer la question | Appareil, puis compte | Suites : jusqu’au choix. Marque de la suite écartée : tant que le cycle existe | Vie du compte | Avec le cycle |
| Clés des envois synchronisés : identifiant aléatoire et numéro de révision, sans contenu (#44) | Ne pas écrire deux fois | Compte | Jusqu’à la réponse du service | 90 jours | Automatique |
| Marques de suppression d’un objet ou d’un compte : genre, identifiant (aléatoire, ou empreinte d’une image), révision et date, sans contenu. Même chose pour un profil, et pour le retrait d’un accord de synchronisation | Empêcher le retour d’une donnée effacée, y compris après restauration | Serveur, et appareils du compte pour ses objets | 12 mois | 12 mois, donc plus que les sauvegardes | Automatique |
| Journaux techniques | Sécurité, pannes | Équipe habilitée | Aucun journal local de données d’élève | 6 mois | Purge automatique |
| Sauvegardes du serveur | Reprise après incident | Équipe habilitée | — | 30 jours glissants | Expiration, voir [Sauvegardes](#sauvegardes) |

Compte sans connexion pendant 12 mois : message d’avertissement, puis effacement du serveur 30 jours après. Les données locales restent. **[Provisoire]**

## Mineurs

### Ce que disent les textes

| Sujet | Contenu |
|---|---|
| Âge du consentement | **[Règle]** Quand un service en ligne proposé directement au mineur repose sur le consentement, il consent seul à partir de 15 ans. Avant, il faut l’accord **conjoint** du mineur et « du ou des titulaires de l’autorité parentale » ([loi Informatique et Libertés, art. 45][lil], [RGPD, art. 8][rgpd2]) |
| Quel parent | **[CNIL]** L’accord d’un seul parent suffit en principe. L’autre doit pouvoir s’opposer ([recommandation 4][r4]) |
| Vérification | **[Règle]** « S’efforcer raisonnablement » de vérifier l’accord parental, compte tenu des moyens disponibles ([RGPD, art. 8.2][rgpd2]). **[CNIL]** Méthode proportionnée au risque, collecte minimale, données de vérification non conservées ensuite ([recommandation 7][r7]) |
| Contrat | **[CNIL]** Il n’existe pas de majorité numérique générale à 15 ans, et un mineur est en principe incapable de contracter. La CNIL juge cohérent d’admettre certains contrats dès 15 ans, sous conditions et sous réserve des juges ([recommandation 1][r1], page signalée « en cours de mise à jour ») |
| Information | **[Règle]** Termes clairs, simples et compréhensibles par un enfant ([RGPD, art. 12][rgpd3], [loi, art. 45 et 48][lil]) |
| Exercice des droits | **[CNIL]** Le mineur devrait pouvoir agir lui-même quand la démarche est un acte courant, sans priver les parents de ce droit ([recommandation 2][r2]) |
| Réglages | **[Règle]** Protection par défaut ([RGPD, art. 25][rgpd4]). **[CNIL]** Services supplémentaires et profilage désactivés, pas de réutilisation commerciale sauf raison impérieuse liée à l’intérêt supérieur de l’enfant ([recommandation 8][r8]). Pas d’interface trompeuse ([recommandation 6][r6]) |
| Consentement | **[Règle]** Libre, distinct, prouvable, aussi simple à retirer qu’à donner ([RGPD, art. 7][rgpd2]) |
| Effacement | **[Règle]** Droit à l’effacement, qui vise expressément les données collectées auprès d’un enfant par un service en ligne ([RGPD, art. 17.1.f][rgpd3]) |

### Lecture pour Memora

- **Usage local. [Interprétation]** La CNIL considère que le RGPD ne s’applique pas au logiciel fourni si deux conditions sont réunies : traitement décidé et contrôlé par la personne pour son seul compte, et environnement cloisonné où l’éditeur ne peut pas intervenir ([recommandation applications mobiles, § 3.3][mobile]). Memora sans service externe semble y répondre. Un rapport de panne automatique suffirait à changer cette analyse. La CNIL encourage malgré tout à minimiser et à sécuriser.
- **Pronote. [Juriste]** L’appareil échange alors avec un tiers, sans que Memora reçoive rien. Il n’est pas certain que cet usage reste dans ce cadre.
- **Serveur et IA. [Interprétation]** Le RGPD s’applique pleinement. L’exploitant du serveur est responsable de traitement, l’hébergeur et le fournisseur d’IA sont en principe ses sous-traitants. L’identité de l’exploitant n’est pas décidée.
- **Analyse d’impact (AIPD). [Règle]** Elle se fait avant le traitement en cas de risque élevé ([RGPD, art. 35][rgpd4]). La CNIL la demande en général dès deux critères parmi neuf ([infographie][aipd]). **[Interprétation]** Memora en réunit au moins deux : personnes vulnérables (mineurs) et évaluation (scores, notes). L’IA ajoute l’usage innovant. Une AIPD est donc requise avant #43 et avant #28. La CNIL va dans ce sens pour l’IA appliquée aux données d’élèves dans les établissements ([FAQ éducation][edu]).
- **Base légale. [Juriste]** Consentement pour l’envoi à l’IA et la synchronisation des copies, contrat ou consentement pour le compte. Le choix détermine si le seuil de 15 ans s’applique tel quel.
- **Données sensibles. [Interprétation]** Une copie peut révéler un aménagement (tiers temps, PAI, PAP) ou une opinion. Les données de santé et d’opinion sont en principe interdites de traitement, sauf exception ([RGPD, art. 9][rgpd2]). D’où le masquage avant envoi.

### Vérifications à appliquer [Provisoire]

1. **Usage local** : ni âge ni accord demandés. Le niveau scolaire ne sert jamais à déduire l’âge : un élève de 3e peut avoir 14 ou 15 ans.
2. **Première activation d’un service externe** : demander « moins de 15 ans » ou « 15 ans et plus », sans choix présélectionné ni date de naissance. Sans réponse, appliquer la règle des moins de 15 ans.
3. **Serveur et IA, moins de 15 ans** : fermés tant qu’un moyen de recueillir l’accord parental n’est pas validé par un juriste. Ensuite, accord du mineur **et** du parent, pour chaque usage.
4. **Serveur et IA, 15 à 17 ans** : accord du mineur, information que ses parents peuvent s’opposer et demander la suppression. Création du compte par le mineur seul : **[Juriste]**.
5. **Pronote, moins de 15 ans** : écran destiné au parent, avec accord déclaré avant la première connexion. Rien n’est envoyé à Memora.
6. **Retrait** : par le mineur ou le parent, en autant d’étapes que l’activation, sans perte des données locales.
7. **Passage à 15 ans** : l’élève change lui-même sa tranche dans les réglages. L’application lui repose la question une fois par an, sans demander de date. Son accord seul est alors recueilli, sans couper le service. Le parent déjà associé en est informé.
8. **Information** : un écran court par usage, au moment du choix, relu avec des collégiens avant ouverture.

## Export, révocation, effacement

### Export

- **[Règle]** Droit d’accès à ses données dans tous les cas ([RGPD, art. 15][rgpd3]). Droit de recevoir dans un format structuré et lisible par machine les données que l’on a fournies, seulement si le traitement est automatisé et repose sur le consentement ou un contrat ([art. 20][rgpd3]).
- L’archive de #42 remplit ce rôle pour les données locales : un fichier par profil, à un format documenté ([choix provisoires](decisions.md#choix-provisoires-de-la-sauvegarde-42)). Le serveur doit fournir un export équivalent, avec les accords donnés.
- Les secrets n’y figurent jamais : les tables, colonnes et préférences exportées sont une liste fermée. Les images des fiches sont un choix séparé ; une image retirée d’une fiche ne part pas, sauf si elle est portée par un bloc d’une version plus récente, que le cœur ne sait pas lire et emporte entier, même sans les images. Les documents (#28) en sont un troisième : pages d’origine non masquées, zones et textes. Ni l’accord donné à l’analyse ni ses tâches ne partent.
- L’archive peut être chiffrée par une phrase secrète ([sauvegarde chiffrée](sauvegarde-chiffree.md)). Le cœur le permet, l’écran ne le propose pas encore. Sans phrase, l’écran (#38) doit avertir avant d’écrire qu’elle contient en clair des données personnelles, dont le nom d’enseignant, l’établissement et les images des fiches. Dans les deux cas, Memora ne pourra pas l’effacer.
- **Une phrase secrète oubliée rend la sauvegarde illisible, définitivement.** Memora ne l’enregistre pas et ne peut pas la retrouver. L’écran doit le dire avant d’écrire.
- Elle reprend ce que la matrice dit ne jamais envoyer (établissement, enseignants, emploi du temps, clés, correspondances Pronote) : c’est l’élève qui la déplace, Memora n’envoie rien.

### Révocation

| Ce qui est révoqué | Effet attendu |
|---|---|
| Un appareil | Le serveur refuse ses sessions en 15 minutes au plus **[Provisoire]**. Au prochain contact, l’appareil efface ses secrets et les pièces reçues. Ses J restent locaux |
| La synchronisation des copies | Plus aucun transfert. Effacement des pièces et dérivés du serveur. Fichiers locaux intacts |
| La synchronisation des J | Plus aucun transfert. L’élève choisit de garder ou d’effacer les données du serveur |
| L’accord pour l’IA | Plus aucun envoi, tâches en attente annulées. Résultats déjà acceptés conservés |
| Pronote | Secrets effacés, plus aucun rafraîchissement. Données importées gardées ou effacées, au choix |
| Le compte | Effacement du serveur, retour au mode local |

**Limite à dire à l’élève** : un appareil hors ligne garde ce qu’il a déjà reçu. Aucun effacement à distance ne peut être garanti tant qu’il ne se reconnecte pas.

### Effacement d’une pièce et de ses dérivés

1. Chaque dérivé porte l’identifiant de sa pièce. Il ne peut pas exister sans elle.
2. L’effacement couvre l’original, les recadrages, les vignettes, le texte extrait, la transcription, l’analyse, les brouillons, les index, les fichiers temporaires et les PDF produits.
3. Les supports déjà acceptés (cartes, fiches) sont listés. L’élève choisit explicitement de les garder ou de les effacer. S’ils restent, l’extrait et le lien vers la pièce disparaissent.
4. Une suppression annule les tâches en cours. Un résultat arrivé après est jeté.
5. Sur serveur : inaccessible immédiatement, effacé du stockage actif en 24 heures **[Provisoire]**, demandé au fournisseur s’il conserve quelque chose. **[Règle]** Chaque destinataire est informé de l’effacement, sauf si c’est impossible ou exige des efforts disproportionnés ([RGPD, art. 19][rgpd3]).
6. Une marque de suppression sans contenu (identifiant, date) empêche un autre appareil de renvoyer la pièce. Elle est gardée 12 mois. Un appareil absent plus longtemps repart de l’état du serveur, après avoir présenté ses différences. **[Provisoire]**
7. En local, SQLite ne réécrit pas toujours l’espace libéré. C’est déjà le cas des dates d’indisponibilité retirées (#13), peu sensibles. Au plus tard avec la suppression d’un profil ou d’une pièce (#28), activer `secure_delete`, traiter le journal d’écriture et vérifier que le contenu a disparu du fichier. **Fait avec #28** : `secure_delete` est actif pour toute la base, SQLite supprime son journal après chaque écriture sans le réécrire, donc une trace peut rester dans l’espace libre du disque, et un test relit le fichier après la suppression d’un document. Ce qui a été supprimé avant cette version n’est réécrit qu’à la suppression d’un profil (#130). L’usure des disques SSD et les sauvegardes du système restent hors de portée, à signaler.

**[Règle]** Une demande adressée à l’exploitant reçoit une réponse en un mois au plus, prolongeable de deux mois si elle est complexe ([RGPD, art. 12.3][rgpd3]). Elle passe par un contact privé, jamais par un ticket public.

**Manque actuel** : ni une matière, ni une ligne de l’historique des programmes, ni un chapitre, un cours, une notion, un cycle, une séance terminée, un résultat de révision ou le déplacement d’un J déjà révisé ne peuvent être supprimés ([décisions #3, #4 et #5](decisions.md)). Les évaluations (#14) avec leurs préparations (#19), les créneaux et les repères de semaine (#22), les cartes, fiches et paquets (#25), ainsi qu’un déplacement annulé avant la séance (#18), le peuvent ; comme les documents (#28), et l’espace libéré est maintenant réécrit (point 7 ci-dessus). La matrice décrit la cible. C’est à résoudre avant toute mise en service.

**Suppression d’un profil (#130)** : le cœur efface le profil entier, une matière ou un chapitre compris, puis réécrit le fichier de la base. Il demande au client d’effacer les secrets et les fichiers gardés ailleurs, et le lui redemande jusqu’à ce que ce soit fait ([fonctionnement et limites](suppression-profil.md)). Aucun client ne le fait encore, et l’écran manque : c’est à faire avant toute mise en service.

## Sauvegardes

| Sauvegarde | Règle proposée |
|---|---|
| Serveur | Chiffrée, 30 jours glissants, puis effacée. Une copie isolée du réseau. Restauration testée avant ouverture, puis chaque trimestre **[Provisoire]** |
| Donnée effacée encore présente dans une sauvegarde | Jamais remise en service. Les marques de suppression, tenues hors de la sauvegarde et gardées 12 mois, sont rejouées avant de rouvrir après une restauration. Disparition totale en 31 jours au plus |
| Archive exportée par l’élève (#42) | Sous son contrôle. Durée libre, aucun effacement possible par Memora. La restaurer fait revenir ce qui avait été supprimé depuis |
| Sauvegarde automatique du système (iCloud, Google, Time Machine) | Sur mobile, base et pièces exclues ou chiffrées sans la clé. Secrets toujours exclus. Sur ordinateur, informer l’élève |

**[CNIL]** Protéger les sauvegardes comme les données d’origine, en isoler une hors ligne, tester la restauration, et prévoir les sauvegardes automatiques du système ([guide de sécurité CNIL][guide], fiches 17 et 23). La CNIL signale que la suppression dans les sauvegardes est une difficulté courante ([bilan][bilan]). Aucune durée chiffrée n’y a été trouvée : 30 jours est notre choix, à confirmer par un juriste.

Pour les journaux, le guide recommande une durée glissante de six mois à un an (fiche 16). Memora retient la borne basse.

## Exigences par ticket

Chaque exigence doit devenir un test ou un contrôle consigné dans la PR du ticket.

### #27 — Pronote

La reprise de l’intégration du POC, par un protocole non officiel et en lecture seule, est décidée. L’[audit](audit-pronote.md) décrit les voies d’accès et leurs risques. Ces exigences encadrent les identifiants.

| ID | Exigence | Vérification |
|---|---|---|
| P1 | Seules les fonctions de lecture d’une liste fermée sont appelables | Test : toute autre fonction est refusée avant le réseau |
| P2 | Nom d’utilisateur, mot de passe, jeton, code QR, code à 4 chiffres, identifiant d’appareil, adresse de l’instance et adresse iCal, si elle sert un jour de repli, sont absents de la base, des exports, des journaux et des erreurs | Test avec des valeurs marquées, recherchées dans chaque sortie, y compris en `Debug` |
| P3 | Secrets uniquement dans le stockage sécurisé du système, liés à l’appareil et non synchronisés. S’il est indisponible, rien n’est enregistré et la connexion est redemandée | Test avec un stockage fictif en échec, revue par plateforme |
| P4 | « Rester connecté » décoché au départ. Le jeton renouvelable est préféré au mot de passe, qui n’est gardé que si aucune autre voie n’existe et avec un accord explicite **[Provisoire]** | Test du réglage initial et du contenu enregistré |
| P5 | Connexion HTTPS avec certificat vérifié, seulement vers une liste fermée : l’instance choisie par l’élève et, s’il y en a un, le domaine d’identification (ENT, ÉduConnect) annoncé par cette instance. Ce domaine est affiché et confirmé par l’élève à la première connexion. Aucun relais Memora. L’adresse de l’instance est saisie ou lue dans le code QR. La recherche d’établissement du POC envoie une position approximative à l’annuaire d’Index Éducation : elle demande un accord à part, au moment de l’utiliser, et la position n’est pas conservée **[Provisoire]** | Test : aucun appel à l’annuaire sans accord. HTTP, certificat invalide et toute redirection hors de la liste refusés. Redirection vers le domaine confirmé acceptée |
| P6 | Un secret appartient à un seul profil. Un autre profil ne peut ni l’utiliser ni savoir qu’il existe | Test à deux profils |
| P7 | La déconnexion efface les secrets et la session, y compris hors ligne, et arrête tout rafraîchissement | Test : stockage vide, aucun appel après déconnexion |
| P8 | Ne sont pas conservés : messagerie, absences et sanctions de l’élève, données d’autres élèves, réponses brutes. Noms d’enseignants non importés, comme le prévoit l’audit. La mention portée à la place d’une note (« absent ») reste avec cette note | Test sur réponse fictive contenant ces champs |
| P9 | Après trop d’essais, arrêt sans relance automatique. Ne pas contourner la double authentification | Test des erreurs correspondantes |
| P10 | Avant la connexion : dire que l’accès n’est pas officiel, où vont les identifiants, comment se déconnecter. Écran parent avant 15 ans | Relecture de l’écran |
| P11 | Les correspondances (référence locale de l’établissement, source, identifiants distants) restent sur l’appareil, par profil. Après déconnexion, elles restent avec les données gardées, pour qu’une reconnexion ne crée pas de doublon | Test à deux profils, déconnexion puis nouvel import, puis contenu synchronisé (#44) |
| P12 | Vecteurs de test entièrement fictifs. Aucune capture d’une vraie session dans le dépôt, une PR ou un ticket | Revue du diff |

État de la lecture (#27, [première partie](pronote.md)) : P1, P2 pour les erreurs et `Debug`, P5 pour les adresses et les redirections, P6, P7, P8 et P9 sont couvertes par les tests de `memora-pronote`, et P12 par relecture. P3 : testée avec un stockage en échec, sur le trousseau macOS à la main et sur Windows en CI ; à vérifier sous Linux. P4 : le jeton seul est gardé, jamais le mot de passe ; la case décochée relève de l’écran. L’[import](pronote.md#import-dans-memora) couvre P2 dans la base, P11 (deux profils, déconnexion puis nouvel import) et l’attente de P9 d’un lancement à l’autre, par des tests sur données fictives. L’archive emporte les correspondances, qui ne contiennent ni adresse ni identifiant de connexion. **Manquent** : P10, avec l’écran, et P11 pour le contenu synchronisé (#44). Ni domaine ENT ni annuaire : aucun n’est joint.

### #28 à #32 — IA et documents

| ID | Exigence | Tickets | Vérification |
|---|---|---|---|
| I1 | T16 : une pièce d’un autre profil est introuvable, comme une pièce absente. Aucun chemin ni lien direct n’est exposé | #28 | Test à deux profils sur chaque lecture, écriture et suppression |
| I2 | Aucun envoi sans aperçu exact de ce qui part, recadrage et masquage proposés, puis accord pour cet envoi | #28 | Test : sans accord, aucun appel réseau |
| I3 | Pour une pièce, le fichier envoyé est l’image masquée aplatie, sans métadonnées (lieu, appareil, date), sans nom de fichier d’origine | #28 | Test sur une image fictive avec métadonnées |
| I4 | La requête ne contient ni nom de profil, ni établissement, ni enseignant, ni identifiant stable, ni autre cours. Pour les supports assistés, seuls partent les passages choisis et les titres des notions choisies | #28 à #32 | Test du contenu exact de la requête |
| I5 | Refus, absence de réseau ou panne : saisie manuelle disponible, rien de perdu | #28 à #32 | Test avec fournisseur fictif en échec |
| I6 | Suppression d’une pièce et de tous ses dérivés, même pendant une analyse | #28, #30 à #32 | Test : aucun reste en base, sur disque ni dans la file |
| I7 | Reprise d’une tâche sans second envoi inutile | #28 | Test : un seul appel pour une même clé |
| I8 | Le texte extrait est une donnée non fiable : il ne déclenche aucune action, lecture ou envoi | #28 à #32 | Test avec une consigne piégée dans une copie |
| I9 | Aucun cours, cycle, carte ni fiche n’est créé avant validation. Le brouillon reste local et séparé, récupérable après une panne, effacé à l’annulation ou après 30 jours | #29, #32 | Test d’annulation, de reprise et de purge |
| I10 | Une analyse ne change jamais seule un cycle ou une note. Ni classement, ni comparaison entre élèves | #30, #31 | T17, T20 |
| I11 | Les sujets d’exemple viennent du seul profil et ne sont jamais mis en commun, même pour un même enseignant | #31, #49 | Test à deux profils |
| I12 | Fournisseur : contrat de sous-traitance, aucun entraînement, conservation nulle ou de 30 jours au plus, lieu de traitement connu, liste des sous-traitants ([RGPD, art. 28][rgpd4], [chapitre V][rgpd5]). Traitement sur l’appareil à étudier d’abord, comme la CNIL le recommande aux établissements ([FAQ][edu]) | #28 | Fiche fournisseur signée avant activation |

État au cœur (#28, [détail](documents.md)), sans écran ni fournisseur : I1 à I8 sont couvertes par `tests/document.rs` et `tests/extraction.rs`, avec un fournisseur fictif, pour les documents et leur transcription. I2 : l’aperçu, l’accord et la tâche sont au cœur, montrer l’aperçu relève de l’écran. I4 : la demande ne porte que la clé de l’envoi, le but et les images ; un nom resté visible sur une page part avec elle si l’élève ne le masque pas. I9 est couverte pour le brouillon de cours par `tests/course_draft.rs` (#29), la purge ayant lieu au premier appel suivant. I1, I2 et I4 à I9 le sont pour les cartes et fiches proposées par `tests/support_draft.rs` (#32). I10 est couverte pour la copie corrigée par `tests/marked_copy.rs` (#30) : une analyse n’écrit ni cycle ni note. Pour elle, seuls partent le texte relu par l’élève et les titres des notions de l’évaluation (I2, I4). I2, I4, I6, I10 et I11 sont couvertes pour les sujets blancs par `tests/mock_exam.rs` (#31). I12 attend le choix d’un fournisseur. **Manque** : la question d’âge posée une fois par an.

### #42 — Sauvegarde

| ID | Exigence | Vérification |
|---|---|---|
| S1 | Aucun secret, jeton ni session dans l’archive | Recherche de secrets marqués dans l’archive (`tests/backup.rs`) |
| S2 | L’archive ne contient que le profil choisi. Les pièces sont décochées au départ et leur poids affiché | Test à deux profils |
| S3 | Avertissement avant écriture. Chiffrement par mot de passe proposé, sans récupération possible **[Provisoire]** | Relecture de l’écran, test de l’archive chiffrée |
| S4 | À l’import, refuser les chemins hors du dossier, les liens et les tailles excessives | Test avec archives piégées, base intacte |
| S5 | L’import rattache tout au profil choisi. Un propriétaire inscrit dans l’archive n’est jamais cru | Test avec un identifiant d’un autre profil |
| S6 | Les fichiers temporaires sont effacés, même après un échec | Test avec panne simulée |

État au cœur (#42) : S1, S4 et S5 sont couvertes par `tests/backup.rs`, et S2 pour le seul profil choisi. L’archive n’a pas de chemin interne et un import ne crée aucun fichier. Pour vérifier une archive sans la garder en mémoire, SQLite la charge dans une base temporaire, en clair, qu’il efface à sa fermeture ; sur Unix, son nom est retiré dès la création, même un arrêt brutal ne la laisse donc pas (S6, testé). Cette base est aussi en clair quand l’archive est chiffrée : vérifier les liens demande de la charger, et la garder en mémoire interdirait les profils riches en images. Un essai arrête net le programme au milieu d’une restauration et ne retrouve aucun fichier. Le contenu effacé peut rester sur le disque jusqu’à sa réécriture, comme celui de la base locale, en clair elle aussi. Sous Windows, c’est le système qui efface le fichier à l’arrêt du programme ; une coupure de courant à cet instant peut le laisser. Un fichier entamé est retiré si l’export est refusé ou échoue ; chiffré, il ne contient jamais rien en clair, même incomplet. Le choix des images et leur poids sont au cœur (S2) ; la case décochée relève de l’écran. Le client ordinateur (#38) avertit avant d’écrire et laisse la case des images décochée. Le chiffrement par phrase secrète est au cœur (S3) : la phrase n’est ni enregistrée, ni affichée, ni citée dans une erreur, et elle est effacée de la mémoire après usage, autant que le système et la bibliothèque le permettent. Les documents (#28) ne partent que sur demande expresse, avec leur poids annoncé. **Manque** : l’écran qui propose les documents et le chiffrement (S3).

### #43 — Serveur

| ID | Exigence | Vérification |
|---|---|---|
| V1 | T16 : propriétaire déduit de la session, jamais de la requête. Une ressource d’autrui répond comme une ressource absente | Test à deux comptes sur **chaque** route |
| V2 | Liens de fichiers courts, liés à la session et inutilisables par un autre compte | Test : lien copié refusé |
| V3 | Suppression du compte distincte de la déconnexion, complète, avec dérivés et fournisseurs. Subsistent seulement, pour leur durée, les marques de suppression du compte et de ses profils, et la preuve des accords | Test : aucune donnée scolaire, pièce, session ni courriel restant |
| V4 | Révocation d’un appareil effective en 15 minutes au plus | Test à deux sessions |
| V5 | Journaux : identifiant pseudonyme, route sans paramètres, code de réponse. Ni corps, ni nom, ni note, ni courriel, ni jeton, ni adresse IP complète. Purge à 6 mois | Test avec données marquées, contrôle de la purge |
| V6 | Export complet par le titulaire | Comparaison avec la base de test |
| V7 | Chiffrement en transit et au repos, sauvegardes comprises. Hébergement dans l’Union européenne **[Provisoire]** | Contrôle de configuration |
| V8 | Restauration : les suppressions sont rejouées avant réouverture | Exercice : supprimer une pièce et un compte, restaurer, constater l’absence des deux |
| V9 | Accès de l’équipe nominatif, avec double authentification, tracé et justifié | Revue des accès |
| V10 | Le parcours d’accord par âge est appliqué par le serveur, pas seulement par le client | Test : requête directe refusée sans accord |
| V11 | L’aperçu avant rattachement d’un profil local liste ce qui part. L’établissement et les enseignants restent locaux | Test du contenu envoyé |

État dans `server` au 23 décembre 2026 ([contrat](serveur.md)), sans mise en service :

- **Testées** : V1, V4, V5, V6 et V10 pour les routes actuelles. V11 dans le cœur (`tests/account.rs`), écran non fait. V3 pour les données actuelles, sans pièce ni fournisseur. V8 pour un compte et un profil, sur une base remise dans l’état d’avant la suppression, sans vraie sauvegarde.
- **Partielles** : V7, la connexion à une base distante sans chiffrement vérifié est refusée, le reste dépend de l’hébergement.
- **Synchronisation (#44)** : côté service, N1 à N4 et N7 ont leurs tests (`server/tests/sync.rs`), sur des pièces fictives pour N2 et N3. V3 couvre les objets synchronisés. V8 aussi, avec les accords retirés, sur une base remise dans un état antérieur. V6 est **partielle** : l’export donne les accords et le nombre d’objets, qui se lisent à part.
- **À venir** : V2 avec #28 et V9 avec l’exploitant.

### #44 — Synchronisation

| ID | Exigence | Vérification |
|---|---|---|
| N1 | Deux réglages indépendants : J et copies. Copies désactivées au départ. Une pièce ne part que si les deux sont actifs, car elle se rattache à un cours. Désactiver les J suspend les copies sans changer leur réglage | Test des quatre combinaisons |
| N2 | Copies désactivées : aucun fichier, vignette, nom de fichier, texte extrait ni analyse ne part | Test du contenu exact envoyé |
| N3 | Désactiver les copies les efface du serveur et arrête les transferts en cours | Test avec transfert interrompu |
| N4 | Une suppression se propage. Un appareil resté hors ligne ne fait pas réapparaître la donnée | Test à deux appareils, l’un en retard |
| N5 | Appareil révoqué : il ne lit ni n’envoie plus rien, efface secrets et pièces reçues au prochain contact, garde les J | Test à deux appareils |
| N6 | Le journal local des opérations ne contient aucun secret et se vide après confirmation | Test sur la base locale |
| N7 | Chaque profil a son propre journal et son propre curseur | Test : changer de profil n’envoie rien de l’autre |

État dans le cœur et le client `memora-sync` ([Synchronisation](synchronisation.md)), sans écran ni service ouvert :

- **Testées** : N1 et N2 (`tests/sync.rs`, `sync/tests/service.rs`, contenu exact des envois), N4, N6 et N7. L’établissement, les enseignants, l’emploi du temps, les rappels, les documents (#28), les brouillons de cours (#29) et la connexion à Pronote (#27) ne partent jamais, même avec l’accord sur les copies : un test classe chaque colonne de la base. Le jeton de Pronote n’est pas dans la base, et `memora-sync` ne dépend pas de `memora-pronote`.
- **Partielle** : N5, une session révoquée oublie ses jetons et n’envoie plus rien. Aucune pièce n’est encore sur le service.
- **À venir** : N3 et l’envoi des pièces. #28 les garde sur l’appareil seulement.

## Contrôles avant toute mise en service

Rien n’est coché. « Local » : première version distribuée sans service. « Services » : ouverture d’un serveur, de l’IA ou de Pronote.

**Local**

- [ ] Suppression d’un profil et de toutes ses données, contrôlée dans le fichier de la base.
- [ ] Base et pièces dans le dossier privé de l’application, lisibles par le seul compte système de l’élève.
- [ ] Sauvegardes automatiques du système réglées sur chaque plateforme.
- [ ] Aucun appel réseau pendant un parcours manuel complet, mesuré sur chaque client.
- [ ] Aucun rapport de panne ni statistique envoyés sans accord.
- [ ] Politique de confidentialité en termes simples et contact privé.
- [ ] Recherche de données réelles et de secrets dans le dépôt, les captures et les binaires.

**Services, en plus**

- [ ] Responsable de traitement identifié, délégué à la protection des données si nécessaire **[Juriste]**.
- [ ] AIPD réalisée. Si le risque reste élevé, consultation de la CNIL ([RGPD, art. 36][rgpd4]).
- [ ] Bases légales, parcours des moins de 15 ans et des 15 à 17 ans validés par un juriste.
- [ ] Avis juridique sur l’accès non officiel à Pronote et sur les conditions de l’éditeur, en particulier pour les mineurs.
- [ ] Registre des traitements ([RGPD, art. 30][rgpd4]) et contrats de sous-traitance signés.
- [ ] Transferts hors Union européenne : aucun, ou encadrés ([chapitre V][rgpd5]).
- [ ] T16 rejoué sur chaque route. Révocation vérifiée sur un second appareil réel.
- [ ] Restauration d’une sauvegarde avec suppressions rejouées.
- [ ] Purges constatées : journaux, sauvegardes, envois ponctuels, comptes inactifs.
- [ ] Procédure de violation de données : notification à la CNIL si possible en 72 heures, sauf absence de risque, et information des personnes en cas de risque élevé ([RGPD, art. 33 et 34][rgpd4]).
- [ ] Demandes d’accès et d’effacement testées, par un mineur et par un parent.
- [ ] Test d’intrusion indépendant.

## Examen du code actuel

Portée : `src` et `tests` au 23 décembre 2026, avec la sauvegarde locale (#42), les profils (#3), les matières (#4), les plafonds (#13), la structure des cours (#5), la saisie rapide (#6), les évaluations (#14), le moteur des J (#7), les séances (#8), les J finis (#10), l’adaptation des intervalles (#12), le tri des priorités (#15), la redistribution (#17), le déplacement volontaire (#18), l’emploi du temps (#22), les suggestions du jour (#23), les flashcards et fiches (#25), les textes à trous (#47), l’aide après trois échecs (#46), le groupement par chapitre (#16), la saisie groupée (#24), les fiches en blocs (#48), les rappels (#33) et le port de lecture scolaire (#26), qui n’a qu’un faux fournisseur, et l’entretien des J finis (#45). L’entretien n’ajoute ni table ni colonne : un cycle de plus, avec ses séances. Les vacances déclarées pour obtenir des propositions ne sont pas enregistrées, ni les refus.

| Point | Constat |
|---|---|
| Isolation entre profils | Chaque accès à un objet demande le propriétaire. Seuls la liste des profils et le profil actif n’en demandent pas, pour pouvoir changer de profil. Les matières d’un autre profil sont introuvables (`tests/subject.rs`), les plafonds sont propres à chaque profil (`tests/capacity.rs`), les chapitres, cours, notions et cycles aussi (`tests/course.rs`), comme les clés de saisie (`tests/new_course.rs`), la saisie groupée (`tests/batch.rs`), les évaluations (`tests/exam.rs`), l’emploi du temps (`tests/timetable.rs`), les suggestions du jour (`tests/suggestions.rs`), les résultats de révision (`tests/engine.rs`), l’historique par matière (`tests/history.rs`) et les séances (`tests/review.rs`), les cartes, fiches et paquets (`tests/support.rs`), les textes à trous (`tests/cloze.rs`), les fiches en blocs (`tests/sheet.rs`), le planning, la courbe et la simulation (`tests/planning.rs`), le tri des priorités (`tests/priority.rs`), le groupement par chapitre (`tests/group.rs`), l’adaptation des intervalles (`tests/adaptation.rs`), les J finis (`tests/archive.rs`) et l’aide après trois échecs (`tests/help.rs`), ainsi que la redistribution (`tests/redistribution.rs`), les préparations (`tests/preparation.rs`), le déplacement volontaire (`tests/reschedule.rs`), la sauvegarde (`tests/backup.rs`) et les réglages des rappels (`tests/reminder.rs`). Ajout : un identifiant forgé n’ouvre rien, et un test refuse toute table future sans propriétaire ou reliée sans lui (`tests/privacy.rs`). Il ne voit pas une relation sans clé étrangère déclarée. L’entretien aussi (`tests/maintenance.rs`), comme les brouillons de cours (`tests/course_draft.rs`) |
| Erreurs | **Corrigé** : l’erreur d’ouverture de la base contenait son chemin, donc souvent le nom du compte système. Les autres erreurs testées ne répètent pas la saisie. Celles du port scolaire (`ReadError`) ne transportent aucun texte |
| Journaux | Aucun. Clippy refuse désormais les écritures sur les sorties du programme dans le cœur |
| `Debug` des objets | `Profile`, `Subject`, les chapitres, cours, notions, évaluations, cycles, résultats de révision, séances, créneaux et jours de l’emploi du temps, cartes (recto ou texte troué seuls, jamais le verso ni les solutions), fiches et paquets (blocs compris, images réduites à leur taille), brouillons de saisie, lignes de saisie groupée (en mémoire, jamais enregistrées), suggestions du jour (calculées en mémoire, jamais enregistrées), bulles d’un chapitre et leurs séances (calculées, jamais enregistrées), jours de planning, courbes, J finis, rappels (type et instant seuls), demandes de réactivation, propositions de reprise en apprentissage, listes triées par priorité (composantes et explications), propositions de préparations (calculées, jamais enregistrées), préparations, propositions de redistribution et aperçus de déplacement (calculés, jamais enregistrés), aides après trois échecs (titres de notions, rectos et textes troués), état et copie d’un profil sur le service (son nom), objets disparus du service (titre ou recto), résultats à départager (titres et scores), aperçus de sauvegarde (nom du profil), aperçu et accord de suppression d’un profil (nom, rattachement) et les objets lus par le port scolaire affichent leur contenu, ce qui sert aux tests. Ne jamais les écrire dans un journal |
| Liaison mobile (#39) | Aucune donnée nouvelle, ni table. Ses erreurs ne contiennent ni saisie, ni chemin, ni SQL (`mobile/tests/api.rs`). Le message d’une panique, qui peut citer un texte de l’élève, n’est ni transmis ni écrit. Les objets rendus à Swift et à Kotlin s’affichent en entier s’ils sont écrits dans un journal : #40 et #41 ne doivent jamais le faire |
| Données de test | Fictives. Aucun nom, courriel, établissement ou secret réel trouvé dans `src` et `tests` |
| Réseau | Aucune dépendance réseau dans le cœur ni dans les clients. `memora-pronote` (#27) et `memora-sync` (#44) en ont une, et aucun client ne les utilise encore. Le [service facultatif](serveur.md) (#43) est un programme à part, qu’aucun client n’appelle. `SessionStatus` ne conditionne aucun cas d’usage local |

## État des critères de #54

| Critère | État | Débloqué par |
|---|---|---|
| T16 : aucun lien exploitable depuis un autre profil | Vérifié pour les profils, les matières, les plafonds, la structure des cours, les évaluations, l’emploi du temps, les séances, les résultats de révision et les supports saisis à la main. Documents non vérifiables | #28 (local), #43 (serveur) |
| Révocation sur un second appareil | V4 vérifiée. N5 vérifiée sans pièce | L’envoi des pièces, pas encore fait |
| Refuser les services externes laisse le parcours manuel | Vérifié dans le cœur : aucun service n’existe ni n’est requis. Écrans non vérifiables | #38 (client), #27, #28, #43 |
| Conservation des sauvegardes et contrôles avant mise en service | Documentés ici. Valeurs provisoires | Décision, puis #42 et #43 |

## Sources

Textes consultés le 23 décembre 2026 sur cnil.fr. Les recommandations sur les mineurs datent de 2021 : vérifier leur mise à jour avant l’ouverture d’un service.

- RGPD : [chapitre II][rgpd2] (art. 5 à 11), [chapitre III][rgpd3] (art. 12 à 23), [chapitre IV][rgpd4] (art. 24 à 43), [chapitre V][rgpd5] (art. 44 à 50).
- [Loi Informatique et Libertés][lil], articles 45 et 48.
- CNIL, droits numériques des mineurs : recommandations [1][r1], [2][r2], [4][r4], [6][r6], [7][r7] et [8][r8].
- CNIL, [recommandation relative aux applications mobiles][mobile], version du 8 avril 2025.
- CNIL, [guide de la sécurité des données personnelles][guide], version 2024 mise à jour en 2026.
- CNIL, [faut-il faire une AIPD ?][aipd]
- CNIL, [systèmes d’IA dans l’éducation][edu]. Cette FAQ vise les établissements : Memora s’en inspire sans y être directement soumis.
- CNIL, [bilan des contrôles sur le droit à l’effacement][bilan].

[rgpd2]: https://www.cnil.fr/fr/reglement-europeen-protection-donnees/chapitre2
[rgpd3]: https://www.cnil.fr/fr/reglement-europeen-protection-donnees/chapitre3
[rgpd4]: https://www.cnil.fr/fr/reglement-europeen-protection-donnees/chapitre4
[rgpd5]: https://www.cnil.fr/fr/reglement-europeen-protection-donnees/chapitre5
[lil]: https://www.cnil.fr/fr/le-cadre-national/la-loi-informatique-et-libertes
[r1]: https://www.cnil.fr/fr/recommandation-1-encadrer-la-capacite-dagir-des-mineurs-en-ligne
[r2]: https://www.cnil.fr/fr/recommandation-2-encourager-les-mineurs-exercer-leurs-droits
[r4]: https://www.cnil.fr/fr/recommandation-4-rechercher-le-consentement-dun-parent-pour-les-mineurs-de-moins-de-15-ans
[r6]: https://www.cnil.fr/fr/recommandation-6-renforcer-linformation-et-les-droits-des-mineurs-par-le-design
[r7]: https://www.cnil.fr/fr/recommandation-7-verifier-lage-de-lenfant-et-laccord-des-parents-dans-le-respect-de-sa-vie-privee
[r8]: https://www.cnil.fr/fr/recommandation-8-prevoir-des-garanties-specifiques-pour-proteger-linteret-de-lenfant
[mobile]: https://www.cnil.fr/sites/default/files/2025-04/recommandation-applications-mobiles-modifiee_suivi.pdf
[guide]: https://www.cnil.fr/sites/cnil/files/2026-05/cnil_guide_securite_personnelle.pdf
[aipd]: https://www.cnil.fr/sites/cnil/files/atoms/files/infographie_aipd.pdf
[edu]: https://www.cnil.fr/fr/education-mise-en-place-systeme-ia
[bilan]: https://www.cnil.fr/fr/droit-effacement-bilan-cnil-action-europeenne
