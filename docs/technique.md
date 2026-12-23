# Architecture native

Voir la [décision d’architecture](adr-001.md). Les contrats HTTP ci-dessous concernent les futurs services facultatifs. Les révisions locales passent directement par les cas d’usage Rust, à travers la [liaison](liaison-mobile.md) pour Swift et Kotlin.

## Modèle logique

Chaque objet métier porte un identifiant stable et un propriétaire. Contrôler les relations au sein du même compte.

| Objet | Attributs et contraintes |
|---|---|
| Profil, préférences | niveau, filière, fuseau, thème, sept plafonds entiers ≥ 0, séquence de référence versionnée |
| Matière | libellé, HEX, icône, enseignant facultatif, coefficient, difficulté. Identifiant indépendant du nom |
| Chapitre, cours, notion | parent, titre, description, date, échéance facultative du cours, ordre, signal difficile. Un cours sans titre peut reprendre celui du chapitre |
| Créneau, exception | matière, jour de semaine, heures locales, toutes les semaines ou A/B, période, lieu facultatif, source. Exception par date prévue : annulation ou déplacement. Repères A/B datés par profil. Distinct des cours à réviser |
| Cycle | cible, jour initial, version des règles, palier visé (jour nominal : 3 pour J3), palier perdu nullable, date prévue, état, version. Un cycle actif par cible et utilisateur |
| Échéance | cycle, nature, date de calcul, date prévue, date déplacée, motif, priorité. Une seule échéance normale ouverte par cycle |
| Résultat de cycle | cycle et version du cycle, date prévue, date locale effective, palier, seuil appliqué, version des règles, score entier 0–100. Un par séance, jamais modifié. Pour un palier validé : essais retenus, coefficient, fenêtre et délai de l’intervalle |
| Séance et items | échéance, date locale effective, score entier 0–100, seuil appliqué, instantané des notions et cases, origine, clé de requête unique |
| Évaluation | matière, chapitres via table de liaison (aucun pour une note importée), date prévue, type, état, source, enseignant facultatif, coefficient facultatif, barème facultatif, note ou mention reçue. |
| Préparation | évaluation, chapitre, jour accepté, jour où elle est faite. Ni palier ni score, aucun lien avec un cycle |
| Supports | cartes recto/verso, fiches en blocs ([format](format-fiche.md)), pièces, analyse par question, origine et statut de validation |
| Connecteur | établissement (référence locale), source, accord, état, dernier import réussi, attente. Correspondances uniques par profil, établissement, source et identifiant distant, avec les dernières valeurs reçues. Le secret reste dans le stockage du système, sans référence en base |
| Aperçu de déplacement | cycle et version, date quittée, date choisie et date du moteur, plafond et charge du jour, conflits. Calculé à la demande, jamais enregistré |
| Synchronisation | par profil : accords, époque, curseur. Dernier état commun de chaque objet, changements d’ici, opérations sans réponse, objets reçus. Résultats à départager et suites écartées par cycle. Voir [Synchronisation](synchronisation.md) |
| Proposition | date du calcul, versions des plafonds et des cycles, charge et places avant/après par jour, déplacements motivés, conflits. Calculée à la demande, jamais enregistrée |
| Déplacement | cycle et version du cycle, date quittée, nouvelle date, origine (redistribution ou choix de l’élève). Jamais modifié, effacé si l’élève l’annule avant la séance |

## Contrats proposés

Comptes, sessions et profils rattachés existent : leur contrat est dans [Service facultatif](serveur.md), et la synchronisation dans [Synchronisation](synchronisation.md). Les opérations ci-dessous restent des propositions.

API sous /v1. Déduire le compte de la session authentifiée. Dates métier au format AAAA-MM-JJ, instants techniques UTC. Les noms ci-dessous définissent les responsabilités, sans prétendre que ces routes existent.

| Opération | Entrée | Résultat |
|---|---|---|
| POST /courses | matière, chapitre, date optionnelle, notions | cours, cycle et date J0 |
| GET /planning | début et fin inclusifs | séances passées, prochaines échéances, contrôles et groupes |
| POST /cycles/{id}/simulate | date, score | étape, seuil, date et motif, sans écriture |
| POST /reviews/{id}/complete | version, clé unique, score avant révision, items cochés | séance et prochain J ou archivage |
| PATCH /reviews/{id}/date | version, date, confirmation des conflits | déplacement ou avertissements |
| POST /plans/preview puis POST /plans/{id}/accept | périmètre puis version | différences puis application atomique |
| GET /courses/{id}/history | cours autorisé | points datés, seuils et sources |
| POST /exams et POST /documents | métadonnées et dépôt privé | identifiant, état de traitement et erreurs récupérables |
| POST /analyses/{id}/confirm | transcription vérifiée et éléments choisis | enregistrement des seuls éléments acceptés |

Dans une seule transaction verrouiller la version, vérifier l’unicité, écrire la séance, fermer l’échéance puis ouvrir la suivante ou archiver. Une répétition réseau renvoie le résultat initial. Refuser les conflits de version (409) et valeurs invalides (422). Réessayer une tâche asynchrone sans dupliquer les supports. Le client ne décide jamais seul des permissions.

## Données scolaires

Exigences détaillées, durées et contrôles : [Confidentialité](confidentialite.md).

Ne pas publier de documents, notes, identifiants scolaires ni journaux nominatifs. Accès privé par défaut, documents isolés, durée de conservation et suppression explicites. Avant un envoi IA, proposer recadrage et masquage des noms, présenter le traitement et permettre une saisie manuelle. Traiter le texte extrait comme donnée non fiable. Prévoir les contrôles de confidentialité adaptés aux mineurs avant ouverture réelle. Vérifier les droits de connexion et la portée des services tiers avant intégration. Tests avec données fictives uniquement.
