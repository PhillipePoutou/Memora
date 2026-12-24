# Recette de référence

Utiliser des données fictives. Pour les tests de base, profil neutre, journée disponible et bonus désactivé sauf mention contraire.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| T01 | J0, 0 % | J1 demain, aucun échec comptabilisé |
| T02 | J3, 40 %, puis 55 % puis 60 % | J4 puis J5 au seuil 60 %, ensuite J9 |
| T03 | Palier J3 réussi au jour 6 | J10 à 70 %, délai de 4 jours |
| T04 | J15, 0 %, puis 55 % et 65 % | J16 à 50 %, J17 à 60 %, J18 à 70 % selon la reprise proposée |
| T05 | Palier J100, 85 %, puis 97 % | J101, puis J finis avec historique intact |
| T06 | J3 à 100 %, bonus prototype actif | J8 si même charge, J7 si J8 est plus chargé |
| T07 | 10 J lundi, 3 mardi, 4 mercredi, plafonds 6,6,6 | Proposition possible 6,5,6. Prioritaires maintenus. Refus sans écriture |
| T08 | Plafonds tous nuls, contrôle demain | Afficher conflit. Aucun déplacement silencieux |
| T09 | J7 déplacé au jour 10 puis réussi au seuil | Délai de 8 jours à partir de la séance, donc J18 |
| T10 | Deux cours du même chapitre dus ensemble, scores 40 % et 90 % à J3 | Une présentation, deux historiques et deux échéances indépendants |
| T11 | 2 cases sur 5, score 80 % | Terminaison autorisée, avancement 40 %, score 80 %, cases vierges au prochain J |
| T12 | Simulation 0 % puis fermeture | Aucun nouvel historique, aucune modification du planning |
| T13 | Double validation, deux onglets puis reprise réseau | Une seule séance et une seule échéance ouverte |
| T14 | Six J dus puis un terminé, bulles en taille standard sur ordinateur | Quatre satellites visibles, le cinquième remplace celui terminé, progression 1/6 |
| T15 | Contrôle J10, préparation J9, prochain palier J15 | Le J15 subsiste. Aucun rappel de préparation après contrôle |
| T16 | Compte B demande le document de A | Aucun contenu ni lien accessible. A peut supprimer son document |
| T17 | Note très basse après auto-évaluation élevée | Suggestion explicable. Refus sans changement de cycle |
| T18 | Import Pronote répété, cours ensuite annulé | Aucun doublon, annulation visible, révisions manuelles préservées |
| T19 | J effectué au changement d’heure | Le lendemain reste la prochaine date civile du profil |
| T20 | Copie peu lisible, note incertaine | Demande de vérification, aucune note inventée ni intégrée automatiquement |
| T21 | Aucun J prévu | État de repos sans division par zéro ni fausse séance terminée |
| T22 | Historique de démonstration ou d’une autre matière | Aucun effet sur les coefficients du cours testé |
| T23 | J fini réactivé, J1 d’entretien à 79 % puis 80 % | Même palier le lendemain, puis J3 au seuil 85 %. Le J d’origine est intact |
| T24 | Ancien cours proposé puis ignoré ; réactivation demandée deux fois | Aucune écriture au refus. Un seul cycle en cours, aucun J160 |

## Cas limites et attentes (#55)

[La matrice](../docs/recette.md) relie chaque scénario à son ticket et à ses tests.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| Q01 | Un point sous chaque seuil, au seuil, puis 100 % | Sous le seuil, même palier demain. Au seuil, palier validé |
| Q02 | Zéro au J15, puis zéro le lendemain | J1 demain, J15 reste le palier à reconquérir |
| Q03 | Cours du 28 février, en 2027 et en 2028 | J1 le 1er mars en 2027, le 29 février en 2028 |
| Q04 | Score −1 ou 101 | Refus sans écriture, puis le bon score est accepté |
| Q05 | Aucun historique | Intervalles nominaux, aucun score absent compté comme zéro |
| Q06 | Rappels et emploi du temps au changement d’heure | Aucun jour perdu ni doublé, heures locales gardées |
| Q07 | Restauration d’une sauvegarde | Mêmes dates, scores et liaisons. Une restauration interrompue n’écrit rien |
| Q08 | Animations réduites, puis des J terminés | Journée à jour sans attendre d’animation |
| Q09 | Deux appareils donnent des résultats contradictoires | Les deux résultats restent jusqu’au choix de l’élève, puis un score et une échéance partout (S44) |
| Q10 | Recettes à l’écran ci-dessous | À la main |

## Liaison Swift et Kotlin (#39)

Automatisés, sauf L09. « Trois langages » : Rust, Swift et Kotlin.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| L01 | [Vecteurs](vecteurs/j3-j100.tsv) J3 et J100, dans les trois langages | Paliers, seuils, motifs et dates identiques. Simulation, validation et seconde validation donnent la même suite |
| L02 | Score −1, 101 ou 256, à J3 et à J100, dans les trois langages | Erreur `RecallScore`, rien n’est écrit, puis le bon score est accepté |
| L03 | Fermeture pendant des opérations | Celle en cours aboutit, les autres échouent avec `Closed`. La base rouverte contient exactement ce qui a abouti. L’ordre exact est imposé dans le test Rust, laissé au hasard en Swift et en Kotlin |
| L04 | Appel après fermeture, seconde fermeture | `Closed`, puis aucun effet |
| L05 | Deux validations simultanées de la même séance | Une seule séance, deux réponses identiques |
| L06 | Attente abandonnée | Une opération commencée se termine, une opération en attente n’a pas lieu. Prouvé en Rust. En Kotlin, la base reste cohérente. En Swift, la réponse arrive quand même |
| L07 | Interfaces d’une autre version | `ContractMismatch`, aucun fichier créé |
| L08 | Panique pendant une opération | Erreur `Internal` sans le message d’origine, qui n’arrive sur aucune sortie. Base encore utilisable |
| L10 | Texte Kotlin coupé au milieu d’un emoji | `CharacterCodingException`, rien n’est écrit, base encore utilisable |
| L11 | Écran SwiftUI qui importe `MemoraCore` | Compile sans préfixer `View` |
| L09 | À la main : échanger deux champs d’un objet dans `mobile/src/dto.rs`, recompiler la bibliothèque sans régénérer Kotlin, relancer l’ancien programme | `ContractMismatch` à chaque ouverture |

## Service facultatif (#43)

Automatisés avec des données fictives : V01 à V16 dans `server/tests`, sur un vrai PostgreSQL, V17 à V21 dans `tests/account.rs`.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| V01 | Inscription d’une adresse déjà connue, puis d’une adresse neuve | Même réponse 202. Seul le message reçu diffère |
| V02 | Connexion : compte absent, non confirmé, mauvais mot de passe | Même réponse 401 |
| V03 | Inscription avec « moins de 15 ans », ou sans tranche d’âge | 403, rien n’est enregistré |
| V04 | Inscription avec un champ `universe` | 422 : aucun choix d’univers |
| V05 | Un tiers inscrit l’adresse de A, A ouvre le message | Sans le mot de passe du tiers, aucun compte. A peut s’inscrire ensuite |
| V06 | Session de 15 minutes échue, puis renouvelée. 90 jours sans renouvellement | 401, puis nouveaux jetons sans mot de passe. Au-delà, session fermée, compte gardé |
| V07 | Réponse de renouvellement perdue, redemandée en 60 secondes. Vieux jeton réutilisé plus tard | Nouveaux jetons, puis session fermée |
| V08 | Révoquer un second appareil | Refusé dès la requête suivante |
| V09 | Compte B sur chaque route visant un objet de A (T16) | Même réponse qu’un objet absent, y compris avec une version fausse. Objet de A intact |
| V10 | Deux écritures de la même version, puis des noms vides ou trop longs | Une seule passe, l’autre reçoit 409. 422 sans écriture |
| V11 | Déconnexion, reconnexion, puis suppression du compte | Données retrouvées, puis absentes de toute la base. Restent la marque et la preuve de l’accord |
| V12 | Requêtes portant des données marquées | Absentes du journal. Mots de passe et jetons absents de toute la base |
| V13 | 180 jours, 12 mois, puis 30 jours de préavis | Journal purgé, avertissement, puis compte effacé. Une connexion pendant le préavis l’annule |
| V14 | Marques rejouées sur une base restaurée, dont une ligne abîmée | Tout ou rien. Compte et profil effacés de nouveau, sessions fermées, préavis repris à zéro |
| V15 | Migrations depuis une base vide, depuis le schéma précédent, interrompues, base plus récente | Schéma courant, comptes gardés, reprise possible, refus sans changement |
| V16 | Service tué pendant des écritures, puis relancé. Connexions coupées par la base | Aucune écriture annoncée perdue, session valable, aucun doublon. Reprise sans relance |
| V17 | Aperçu du rattachement, fermé puis accepté | Rien d’écrit avant l’accord. Seuls une clé et le nom partent. Établissement et enseignants annoncés comme restant sur l’appareil |
| V18 | Profil renommé entre l’aperçu et l’accord | Refus, nouvel aperçu à montrer |
| V19 | Application fermée avant la réponse du service, ou réponse arrivée après un abandon | Même clé à la reprise. La réponse tardive ne rattache rien |
| V20 | Révision d’un profil rattaché, session expirée | Même résultat que sans compte |
| V21 | Sauvegarde d’un profil rattaché, puis restauration. Compte supprimé | Copie locale, aucun identifiant dans l’archive. Profils gardés, redevenus locaux |

## Documents privés et extraction (#28)

Automatisés dans `tests/document.rs`, `tests/extraction.rs` et `tests/backup.rs`, avec un fournisseur fictif et des images dessinées.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| D01 | Pages ajoutées, déplacées, retirées, puis ordre incomplet | Ordre gardé après relance. Ordre faux et version dépassée refusés |
| D02 | PDF, GIF, PNG tronqué ou aux pixels illisibles, 4 097 pixels, 11 pages | Refus, rien n’est écrit |
| D03 | Nom masqué puis page recadrée | Aucun pixel du nom dans la copie à envoyer. Original intact |
| D04 | Photo couchée, avec lieu et appareil | Redressée, zones bien placées, métadonnées absentes |
| D05 | Compte B sur chaque opération visant un document ou une analyse de A (T16) | « Introuvable », comme un absent. A peut supprimer le sien |
| D06 | Document supprimé | Ni ligne, ni image, ni texte dans le fichier de la base |
| D07 | Analyse coupée, moins de 15 ans, âge non dit, aucun fournisseur, aperçu refusé | Aucun envoi. Le texte se saisit à la main |
| D08 | Aperçu accepté | La demande contient les images montrées, à l’octet près, le but et une clé aléatoire |
| D09 | Page, ordre ou zone changés après l’accord | Tâche annulée, accord refusé, rien ne part |
| D10 | Réponse perdue, puis relance de l’application | Réponse retrouvée par sa clé, un seul envoi |
| D11 | Arrêt juste avant l’envoi. Fournisseur qui ne sait pas répondre | Un seul envoi. Puis arrêt sans renvoi, nouvel accord demandé |
| D12 | Hors ligne, occupé, refus, aucune réponse en 24 heures | Reprise ou échec expliqué. Document et texte intacts |
| D13 | Copie peu lisible, note incertaine (T20) | Passages signalés, page muette dite illisible, « à vérifier ». Aucune note créée |
| D14 | Consigne piégée dans une copie | Gardée comme texte, aucun autre effet |
| D15 | Réponse démesurée ou citant une page inconnue | Refusée en entier |
| D16 | Suppression, annulation ou coupure pendant l’échange | Réponse jetée, effacement demandé au fournisseur jusqu’à réussir |
| D17 | Huit fils sur la même tâche, départ lent, horloge reculée de deux heures | Un seul envoi |
| D18 | Sauvegarde sans, puis avec les documents. Archive abîmée | Absents, puis identiques à l’arrivée, sans accord ni tâche. Refus, base intacte |
| D19 | Zones d’une page abîmées dans la base | Sa tâche échoue, les autres avancent. Document visible et réparable |
| D20 | Analyse coupée puis réactivée | L’accord pas encore utilisé ne vaut plus |
| D21 | Fournisseur retiré, remplacé ou hors ligne, avec une tâche ou un effacement dû | L’heure du prochain essai avance toujours, jusqu’à l’abandon |

## Recette à l’écran, client ordinateur : contrôles, préparations et déplacement

Profil fictif avec une matière et un cours du jour.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R38-1 | Saisir au clavier un contrôle dans cinq jours, puis refuser la proposition | Contrôle listé, aucune préparation. « Préparations » la repropose |
| R38-2 | Accepter la proposition, puis éloigner la date de trois semaines | La préparation à retirer est listée avant l’écriture. « Ne rien changer » la garde |
| R38-3 | Avec un contrôle demain et sa préparation, terminer le J du jour | Aujourd’hui annonce la préparation restante, sans « Rien à faire ». « Marquer faite » la retire |
| R38-4 | Déplacer un J sur un jour à zéro | Conflit affiché, premier jour libre proposé, rien d’écrit avant « Déplacer quand même » |
| R38-5 | Annuler ce déplacement | Date d’origine retrouvée, aucun « reporté du A au A » |
| R38-6 | Refaire R38-1 à R38-5 en petite fenêtre, zoom 200 %, dans les deux thèmes | Tout contrôle atteint reste visible, avec un focus lisible |

## Recette à l’écran, client ordinateur : J finis, entretien, historique, notes et moyenne

Profil fictif avec deux matières. Un J fini s’obtient en validant tous ses paliers : préparer la base à l’avance.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R38-7 | Filtrer « J finis » par année, matière puis chapitre, ouvrir un J | Seuls les J retenus. Essais et cases lisibles, aucune échéance créée |
| R38-8 | « Réactiver », « Ne rien changer », puis réactiver pour de bon | Rien d’écrit au refus. « J1 d’entretien » sur la bulle, l’accueil, le planning, la séance et son résultat |
| R38-9 | Un jour léger puis un jour chargé, avec un J fini d’une année passée ; cocher « Je suis en vacances » | Proposé le jour léger ou en vacances, sinon absent |
| R38-10 | Trois essais d’entretien sous le seuil, « Continuer l’entretien », rouvrir, « Reprendre en apprentissage » | Rien ne change au refus. Après accord, J0 du jour, sans mention d’entretien |
| R38-11 | Historique d’une matière avec un J3 échoué puis réussi, filtrer par chapitre | Les deux essais, et « pas encore de score » plutôt que 0 % là où rien n’est mesuré |
| R38-12 | Saisir enseignant, barème, coefficient et note, puis passer à « Absence » | La note disparaît sans devenir zéro |
| R38-13 | Saisir 7/10 et 16/20, coefficient 1, ouvrir Statistiques, changer de durée, glisser, survoler un point | 15 sur 20. Courbe lisible, lacunes vides, valeurs écrites dessous. Aucune moyenne sur Aujourd’hui |
| R38-14 | Refaire R38-7 à R38-13 au clavier, petite fenêtre, zoom 200 %, dans les deux thèmes | Menu à dix entrées utilisable, focus visible, rien hors de l’écran |

## Recette à l’écran, client ordinateur : emploi du temps, suggestions et saisie groupée

Profil fictif avec deux matières.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R38-15 | Déclarer la semaine B, ajouter un cours « Semaines B » le jour même, passer de Jour à Semaine puis avancer de deux semaines | Mêmes cours dans les deux vues. Absent en semaine A, présent en semaine B |
| R38-16 | Annuler le cours d’une semaine B, puis le rétablir | « Annulé » écrit et trait discontinu, lisibles sans la couleur. Semaine B suivante et J inchangés |
| R38-17 | Déplacer un cours au lendemain, puis retirer le créneau avec « Ne rien changer », puis pour de bon | « Reporté » et « Déplacé » aux deux jours. Rien n’est retiré au refus. Aucun J ne change |
| R38-18 | Ouvrir le détail d’un contrôle depuis son losange, déplacer le contrôle, puis l’annuler | Aucun ancien losange, à aucun jour |
| R38-19 | Avec un cours annulé aujourd’hui, ouvrir les suggestions, les fermer, les revoir, les préparer | Cours annulé absent. Planning inchangé. Lignes non confirmées, rien de créé |
| R38-20 | Trois lignes dont une avec une date illisible, en confirmer deux, créer, corriger, recréer | La ligne créée est verrouillée, les autres gardent leur saisie, un seul J de plus au second essai |
| R38-21 | Commencer un contrôle, un créneau, un cours et une saisie groupée, changer d’écran et revenir | Saisies retrouvées, rien d’écrit |
| R38-22 | Refaire R38-15 à R38-21 au clavier, petite fenêtre, zoom 200 %, dans les deux thèmes | Menu à quatorze entrées utilisable, focus visible, rien hors de l’écran |

## Recette à l’écran, client ordinateur : cartes et fiches

Profil fictif avec une matière, deux chapitres et un J0 à faire.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R38-23 | Créer une carte sur deux lignes, liée au chapitre, avec un nouveau paquet ; la retourner, la cacher | Entrée passe à la ligne. Verso absent avant le retournement, avec un lecteur d’écran aussi. Animation de dépliage |
| R38-24 | Créer un texte à trous long de plusieurs paragraphes, masquer trois passages au clavier puis à la souris, le corriger | Passages surlignés et soulignés, mise en page gardée, solutions intactes après correction |
| R38-25 | Retourner une carte avec les animations réduites | Le verso s’affiche d’un coup |
| R38-26 | Dans la séance, avant puis après le score, cocher une case, ouvrir une carte et une fiche, revenir | Rien avant le score. Au retour, cases et score inchangés, J non terminé |
| R38-27 | Filtrer par cours, décocher ses liaisons sous la carte, retirer le filtre | La carte quitte le cours et reste dans la bibliothèque |
| R38-28 | Commencer une carte, changer d’écran, revenir, puis annuler | Saisie retrouvée, rien d’écrit |
| R38-29 | Refaire R38-23 à R38-28 au clavier, petite fenêtre, zoom 200 %, dans les deux thèmes | Focus visible, curseur toujours à l’écran pendant la saisie d’un long texte, rien hors de l’écran |
| R38-30 | Créer une fiche avec chaque sorte de bloc, mettre un mot en gras, surligné et dans chaque police, déplacer et retirer des blocs, enregistrer | Mise en forme visible dans l’éditeur et en lecture, ordre gardé. Le bloc à corriger est nommé |
| R38-31 | Ajouter une grande photo prise debout, un PNG transparent, un fichier renommé en `.png` | Photo droite et réduite, fenêtre utilisable pendant la réduction, message pour le fichier illisible |
| R38-32 | Annuler chaque dialogue de fichier, puis exporter une fiche et l’importer | Rien ne change à l’annulation. La fiche importée est identique |
| R38-33 | Imprimer une fiche de plusieurs pages avec un schéma, puis fermer Memora | A4, aucun schéma coupé, aucun bouton. Le fichier temporaire annoncé a disparu |
| R38-34 | Ouvrir une longue fiche et une longue carte au verso long, puis retourner la carte | La lecture commence au début |
| R38-35 | Avec un lecteur d’écran, lire une fiche et l’éditer | Titres annoncés comme tels, images décrites, blocs numérotés, état de « Gras » annoncé |
| R38-36 | Refaire R38-30 à R38-32 au clavier seul, petite fenêtre, zoom 200 %, dans les deux thèmes | Focus visible, rien hors de l’écran |

## Recette à l’écran, client ordinateur : sauvegarde (#42)

Profil fictif avec une matière, un J et une fiche illustrée.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R38-37 | Enregistrer le profil sans les images, puis avec, dans deux fichiers | Avertissement de fichier lisible avant le choix. Poids des images annoncé, case décochée au départ. Le second fichier est plus gros |
| R38-38 | Choisir le nom d’un fichier existant, puis annuler le dialogue | Refus, fichier inchangé. Rien à l’annulation |
| R38-39 | Sur un autre ordinateur sans réseau ni profil, ouvrir « Restaurer une sauvegarde », choisir le fichier, restaurer, ouvrir le profil | Contenu montré avant écriture. Dates, scores, fiches et liaisons identiques |
| R38-40 | Restaurer un fichier sur l’appareil qui l’a écrit, abandonner à la confirmation, recommencer et garder les deux | Doublon nommé. Rien avant la confirmation, puis deux profils |
| R38-41 | Choisir un fichier tronqué, une image, un dossier | Message clair, aucun profil ajouté ni modifié |
| R38-42 | Avec un profil volumineux, lancer l’export vers une clé, changer d’écran, tenter un enregistrement, revenir | Fenêtre fluide, « en cours » affiché, enregistrement refusé avec la saisie gardée, résultat présent au retour |
| R38-43 | Exporter puis restaurer sur un volume plein | Message de place insuffisante, aucun fichier entamé, base intacte |
| R38-44 | Refaire R38-37 à R38-41 au clavier, petite fenêtre, zoom 200 %, dans les deux thèmes, puis avec un lecteur d’écran | Focus visible, rien hors de l’écran, état « en cours » et résultat annoncés |

## Sauvegarde chiffrée, au cœur (#42)

L’écran viendra ensuite. Tests automatiques dans `tests/backup.rs` et `src/domain/envelope.rs`, sauf mention.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| C42-1 | Exporter un profil avec une phrase secrète, l’ouvrir et le restaurer ailleurs | Mêmes dates, scores, images et liens qu’avec l’archive en clair. Rien de lisible dans le fichier |
| C42-2 | Se tromper de phrase, puis donner la bonne | Message propre à la phrase, qui ne la cite pas. Le second essai réussit sans rechoisir le fichier |
| C42-3 | Ouvrir un fichier chiffré modifié, tronqué ou allongé, puis un fichier étranger | « Abîmée » ou « pas une archive », base intacte |
| C42-4 | Ouvrir une archive en clair, ancienne ou récente | Reconnue sans demander de phrase |
| C42-5 | Ouvrir un fichier piégé, au coût de calcul ou à l’en-tête démesurés | Refus immédiat |
| C42-6 | Arrêter net le programme pendant une restauration | Aucun fichier en clair laissé, aucun profil ajouté |
| C42-7 | Restaurer un fichier chiffré par l’outil `age` officiel | Même contenu que l’original |
| C42-8 | À la main : ouvrir avec l’outil `age` officiel un fichier chiffré par Memora | Identique à l’archive en clair, octet pour octet. Fait le 23 décembre 2026, outil `age` 1.4.0, macOS |
| C42-9 | Choisir une phrase de 11 caractères, ou sur deux lignes | Refus expliqué avant d’écrire |

## Recette à l’écran, client ordinateur : icônes et rappels (#35, #33)

Profil fictif avec deux matières, un J et une note.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R38-45 | Changer l’icône d’une matière, annuler, recommencer et enregistrer | Aperçu avant écriture, couleur inchangée |
| R38-46 | Regarder cette matière dans Aujourd’hui, Planning et Statistiques, dans les deux thèmes, à 100 % et 200 % | Même pictogramme partout, teinté, reconnaissable à 16 px, y compris sur un bouton choisi |
| R38-47 | Parcourir les 18 pictogrammes dans le choix | Tous dessinés et distincts les uns des autres |
| R38-48 | Activer un rappel, changer son heure, le couper, relancer Memora | Réglages retrouvés, heure gardée. L’écran dit que les rappels partent quand Memora est ouverte. Coupé, aucune notification ne part |
| R38-49 | Refaire R38-45 et R38-48 au clavier, petite fenêtre, zoom 200 %, puis avec un lecteur d’écran | Focus visible, rien hors de l’écran, icônes et états annoncés |

## Recette sur système réel, client ordinateur : envoi des rappels (#33)

Profil fictif avec un J du jour. Un type déjà parti ne repart pas le même jour : faire chaque essai un autre jour, ou avec un dossier de données neuf (`MEMORA_DATA_DIR`). L’envoi est couvert par `desktop/src/tests/reminders.rs` avec un système factice ; ce qui suit se fait sur macOS, Windows et Linux.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R33-01 | Activer le rappel des J deux minutes plus tard, laisser Memora ouverte | Une seule notification, « Tes J t’attendent. », sans matière ni nom |
| R33-02 | Relancer Memora juste après, reculer l’horloge avant l’heure | Aucune seconde notification |
| R33-03 | Couper le rappel, ou faire le J, avant l’heure | Rien ne part |
| R33-04 | Mettre l’ordinateur en veille avant l’heure, le réveiller le même jour, puis refaire en le réveillant le lendemain | Une notification dans la minute le même jour ; rien pour la veille |
| R33-05 | Couper les notifications dans les réglages du système | Windows : l’écran dit qu’elles sont coupées. macOS et Linux : rien ne s’affiche, Memora reste utilisable |
| R33-06 | Linux sans service de notification | L’écran dit qu’un rappel n’est pas parti, le reste fonctionne |
| R33-07 | Aucun rappel activé, premier lancement | Aucune demande d’autorisation du système |
| R33-08 | Memora ouverte sans rappel proche, réorganisation activée, observer le moniteur d’activité | Pas de processeur consommé en continu |
| R33-09 | Sous Windows, cliquer sur la notification | Noter ce qui s’ouvre : le nom emprunté à PowerShell peut ouvrir une console |

## Recette à l’écran, client ordinateur : navigation et thèmes (#51)

Profil fictif avec deux matières, un J en retard, une note, une carte et une fiche.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R51-1 | Ouvrir chaque rubrique du menu, puis chaque onglet de Mes cours et de Réglages | Rubrique et onglet affichés repérables sans la couleur : fond et graisse, plus un trait à gauche pour la rubrique du menu. Aucune entrée Agenda ni Écho |
| R51-2 | Regarder le menu à 100 %, 150 % et 200 %, dans les deux thèmes | Icônes nettes et distinctes, logo reconnaissable |
| R51-3 | Cliquer sur le soleil, fermer Memora, le rouvrir | Thème clair retrouvé. La lune ramène au sombre. Affichage montre le même choix |
| R51-4 | Basculer le thème pendant la saisie d’un contrôle et d’une fiche | Saisie intacte, champs lisibles |
| R51-5 | Survoler, presser, puis atteindre au clavier un bouton de chaque sorte, dans les deux thèmes | États distincts, focus toujours visible |
| R51-6 | Dans Statistiques, aller jusqu’à aujourd’hui, puis activer « Période suivante » | Bouton grisé, sans effet, le clavier y reste |
| R51-7 | Commencer une carte, passer à Fiches mémo, commencer une fiche, revenir aux Flashcards | Les deux saisies sont retrouvées |
| R51-8 | Réduire la fenêtre à 420 × 420, zoom 200 %, et parcourir le menu et chaque écran au clavier | Menu au-dessus, noms gardés, rien de coupé ni hors de l’écran |
| R51-9 | Parcourir le menu, les onglets et une journée du planning avec un lecteur d’écran | Rubriques et onglets annoncés avec leur état. Chaque J lu en une phrase complète, icônes de rubrique muettes |
| R51-10 | Filtrer les Flashcards par matière, passer aux Fiches mémo, revenir, puis passer par Planning | Filtre gardé entre les deux, oublié après Planning |

## Recette à l’écran et à l’oreille, client ordinateur : sons (#37)

Profil fictif avec deux J à faire aujourd’hui, et un second profil.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R37-1 | Ouvrir Réglages, puis Sons, sur un profil neuf | Sons coupés, 40 % choisi |
| R37-2 | Terminer un J sons coupés | Aucun son, J enregistré |
| R37-3 | Activer les sons, écouter les deux aperçus à 20 % puis à 100 % | Deux sons distincts, brefs, sans claquement, le second volume nettement plus fort, fin non coupée, y compris au casque sans fil. Planning inchangé |
| R37-4 | Terminer l’avant-dernier J du jour, puis le dernier | Un seul son à chaque fois : validation, puis fin de journée |
| R37-5 | Double-cliquer sur « Terminer » | Un seul son |
| R37-6 | Couper le son du système, puis le baisser, et terminer un J | Rien, puis plus faible |
| R37-7 | Sans périphérique de sortie, ou sortie débranchée pendant un son, terminer un J | Validation immédiate, sans message ni blocage, et aucun son sur un autre périphérique que la sortie par défaut |
| R37-8 | Changer de profil, puis revenir | Chaque profil retrouve ses réglages, aussi après redémarrage |
| R37-9 | Parcourir l’écran Sons au clavier, petite fenêtre, zoom 200 %, deux thèmes, puis avec un lecteur d’écran | Focus visible, rien hors de l’écran, états annoncés |
| R37-10 | Refaire R37-3 à R37-7 sous Windows et Linux | Même résultat |

## Recette à l’écran, client ordinateur : mascotte (#34)

Un profil neuf, et un profil fictif avec un J à faire aujourd’hui.

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R34-1 | Ouvrir un profil neuf, dans les deux thèmes | Mascotte souriante à côté de « Bienvenue », un seul petit mouvement, puis plus rien ne bouge |
| R34-2 | Ouvrir une séance | Mascotte concentrée, yeux fermés, à côté de « De quoi te souviens-tu ? » |
| R34-3 | Confirmer un score sous le seuil une première, puis une deuxième fois | Aucune mascotte ni remarque après le score |
| R34-4 | Échouer une troisième fois de suite au même cours | Mascotte tendant une étoile, dans l’aide. « Fermer l’aide » retire les deux |
| R34-5 | Terminer le dernier J du jour, passer par Planning, revenir | Elle saute une fois à l’arrivée du J au centre, puis reste joyeuse sans bouger au retour |
| R34-6 | Laisser une préparation à faire en terminant le dernier J | Mascotte neutre, sans fête ni reproche |
| R34-7 | Choisir « Réduites » dans Affichage, ou réduire les animations du système avant le lancement, puis refaire R34-1 et R34-5 | Mêmes états, immobiles |
| R34-8 | Changer de fenêtre pendant le mouvement, puis revenir | Il s’arrête et ne reprend pas |
| R34-9 | Choisir « Masquée » dans Affichage, puis refaire R34-1 à R34-5 | Aucune mascotte, aucun vide à sa place, tout s’enregistre pareil. Choix retrouvé après redémarrage, propre au profil |
| R34-10 | Regarder chaque état en fenêtre de 420 × 420, au zoom de 200 % | Reconnaissable, rien de coupé, textes et boutons atteignables |
| R34-11 | Parcourir ces écrans avec un lecteur d’écran | Chaque état est décrit une fois, comme une image, sans prendre le clavier |
| R34-12 | Une fois la journée finie, agrandir et réduire la fenêtre | Au centre, la mascotte rapetisse puis s’efface. Avec elle, ni dessin ni texte ne touche l’anneau. Le mouvement ne recommence pas |

## Lecture de Pronote (#27)

Automatisés dans `pronote/src/tests`, contre un serveur fictif, sauf P27-12. L’import en base suit, sous P27-15 et au-delà.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| P27-1 | Vecteurs synthétiques du POC : chiffrement, code QR, enveloppes, réponses | Octets identiques |
| P27-2 | Même cours et même note lus dans deux sessions où Pronote change ses identifiants | Mêmes identifiants pour Memora |
| P27-3 | Cours maintenu, puis annulé | Même identifiant, annulation visible |
| P27-4 | Connexion par code QR, puis réouverture | Session rouverte par le dernier jeton. Un autre profil ne voit rien |
| P27-5 | Connexion par mot de passe, puis session perdue | Rien dans le stockage. Reconnexion demandée, aucun réessai |
| P27-6 | Session perdue une fois, puis deux fois de suite | Une reconnexion et une reprise, puis échec sans insister |
| P27-7 | Erreur 25, puis nouvelle connexion | Aucune requête pendant une heure |
| P27-13 | Jeton refusé, sans clé ou par l’erreur 23 | Jeton effacé, aucun second essai |
| P27-14 | Lecture toujours refusée, répétée chaque minute | Une seule reconnexion, les autres lectures continuent |
| P27-8 | Coupure pendant une lecture, puis juste après le renouvellement du jeton | Le nouveau jeton est gardé et la lecture suivante réussit |
| P27-9 | Déconnexion, y compris pendant une connexion en cours | Stockage vide, plus aucune requête, réponse tardive jetée |
| P27-10 | Stockage sécurisé indisponible | Session en mémoire, rien d’écrit, et `stays_connected` le dit |
| P27-11 | Redirection, HTTP, hôte voisin, espace parent, réponse énorme, dates et textes piégés | Refusés ou ignorés, sans donnée secrète dans l’erreur |
| P27-12 | À la main, sous Linux avec un Secret Service ouvert | Le secret fictif est écrit, relu puis effacé |

## Synchronisation entre appareils (#44)

Automatisés dans `tests/sync.rs` avec un service en mémoire, et dans `sync/tests/service.rs` avec le vrai service sur PostgreSQL pour S44-1 à S44-6, S44-23 et le premier envoi de S44-18. S44-30 est dans `server/tests/restart.rs`. Deux appareils partagent un profil.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| S44-1 | Compte créé et profil rattaché, sans accord de synchronisation | Aucune demande ne part |
| S44-2 | Même J validé 80 % sur les deux appareils hors ligne | Un seul résultat, une seule échéance |
| S44-3 | Même J à 40 % et à 90 % | Les deux sont montrés, rien n’est supprimé. Après le choix : un score actif, la date du moteur, identique partout |
| S44-4 | Réponse perdue à n’importe quel moment de l’échange, puis arrêt brutal | La reprise n’écrit rien deux fois et ne perd rien |
| S44-5 | J synchronisés, copies désactivées | Aucun document demandé ni envoyé. Ni établissement, ni enseignant |
| S44-6 | Session expirée ou révoquée | Les révisions continuent, puis tout repart après une connexion |
| S44-7 | Une séance de plus avant de choisir ; choix opposés ; troisième appareil en retard | La question reste ou revient, le résultat déjà écarté ne la rouvre pas |
| S44-8 | Même fiche réécrite des deux côtés | Deux fiches, aucune perte |
| S44-9 | Suppression pendant qu’un autre appareil modifie | L’objet reste supprimé partout |
| S44-10 | Même cours commencé sur les deux appareils | Un seul cycle |
| S44-11 | Accord retiré avec effacement, hors ligne | Rien ne part dès cet instant. Le service est vidé au retour, l’autre appareil s’arrête, tout reste sur les appareils |
| S44-12 | Service vidé ou restauré d’une vieille sauvegarde | Les appareils le remplissent de nouveau sans doublon, sans rendre ce qui a été supprimé entre-temps |
| S44-13 | Plus d’un an d’absence | Les objets disparus du service attendent un choix |
| S44-14 | Donnée d’une version plus récente de Memora | Rien n’est rangé, mise à jour demandée |
| S44-15 | Résultats à départager dans une sauvegarde | Restaurés, le choix reste possible |
| S44-16 | Service restauré avec des objets dans leur état de la veille | Personne ne recule : résultats, textes et titres plus récents sont renvoyés |
| S44-17 | Service vidé, puis rempli d’abord par un appareil en retard | Aucun résultat ni texte perdu |
| S44-18 | Fiche de douze grandes images, envoi coupé, puis fiche supprimée | Plusieurs envois sous la limite. Aucune image ne reste sur le service |
| S44-19 | Service plein | La lecture continue, supprimer passe, tout repart quand il y a de la place |
| S44-20 | Dernière séance contradictoire d’un J repris depuis | Quel que soit l’appareil qui synchronise le premier, les deux cycles restent séparés. Le choix aboutit, la sauvegarde aussi, seule la date du J repris compte. Même chose pour un entretien quitté pour un nouvel apprentissage, même s’il a été réuni entre-temps à l’entretien d’un autre appareil |
| S44-21 | Fiche très longue liée depuis l’autre appareil | L’appareil d’origine garde ses anciennes rédactions |
| S44-22 | Fiche créée puis supprimée après la sauvegarde que le service a restaurée | Elle ne revient pas d’un appareil en retard. Son image peut servir dans une autre fiche |
| S44-23 | Documents, textes lus, brouillons de cours, analyses et Pronote connecté, copies activées ou non | Ni titre, ni page, ni texte, ni identifiant n’en part. La matière et la note importées arrivent |
| S44-24 | Pronote connecté sur les deux appareils | Une note déjà synchronisée est reconnue, une note corrigée pose une question, une note déjà reliée puis retirée ne revient pas. Matière créée des deux côtés : la note suivante n’est comptée qu’une fois |
| S44-25 | Le second appareil synchronise le premier | Niveau, spécialités et fuseau de l’appareil d’origine restent, et arrivent sur l’autre |
| S44-26 | Trois résultats pour le même J, le troisième reçu pendant que la question est à l’écran | Choix refusé, question reposée avec les trois |
| S44-27 | Limite d’usage atteinte pendant un échange | L’appareil n’insiste pas avant le délai donné. L’élève continue, rien n’est perdu, la suite part ensuite. Un retrait d’accord et une déconnexion passent sans attendre |
| S44-28 | Compte plein, tous profils confondus | Envoi refusé en entier, rien ne change sur l’appareil. Supprimer passe et rend la place aux autres profils |
| S44-29 | Beaucoup de demandes d’un même compte à la fois | Les autres comptes sont servis sans attendre. Les demandes en trop reçoivent un délai |
| S44-30 | Service tué pendant une écriture, avant puis pendant sa validation par la base | Toute écriture confirmée reste. L’écriture interrompue est absente si la validation n’était pas partie, entière sinon |

## Date d’un cours corrigée et J0 (#131)

Automatisés dans `tests/course_date.rs`, et dans `tests/sync.rs` pour S131-10 et S131-11.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| S131-1 | Cours daté dans le futur par erreur, corrigé à aujourd’hui | Le J0 se fait tout de suite, le J1 suit le lendemain |
| S131-2 | Corrigé vers le passé, puis vers d’autres dates futures | Jour initial et date prévue suivent le cours |
| S131-3 | Cycles de notions, du chapitre, d’un cours voisin | Seuls les J0 de ce cours et de ses notions, à l’ancienne date, bougent |
| S131-4 | Au moins une séance validée, ou cycle fini puis repris | Ni cycle ni historique ne changent |
| S131-5 | J0 déplacé par l’élève, pas avant la nouvelle date | Sa date est gardée. L’annuler rend le nouveau J0 |
| S131-6 | J0 déplacé par l’élève avant la nouvelle date | Le J va à la nouvelle date, sans déplacement à annuler |
| S131-7 | J0 déplacé par une redistribution acceptée | Le J va à la nouvelle date. Les plafonds peuvent proposer de nouveau |
| S131-8 | Séance commencée, non validée | Score et cases gardés, validation possible à partir du nouveau J0 |
| S131-9 | Sauvegarde puis restauration après correction | Même J0, même date choisie |
| S131-10 | Corrigé sur un appareil, J déplacé sur l’autre hors ligne | Même résultat que sur un seul appareil, quel que soit l’ordre |
| S131-11 | Corrigé sur un appareil, J0 validé sur l’autre hors ligne | Le résultat et son J0 sont gardés |
| S131-12 | Ancienne date remise | J0, date prévue et date choisie reviennent |
| S131-13 | Corrigé vers un jour plein | Le J y va, et la redistribution propose de le déplacer |

## Import de Pronote (#27)

Automatisés dans `tests/school_import.rs`, `tests/backup.rs` et `pronote/src/tests/import.rs`, sur données fictives. Aucun n’a été joué contre un vrai serveur Pronote.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| P27-15 | Même lecture importée deux fois, dans deux sessions | Aucun cours ni aucune note en double, rien d’écrit la seconde fois |
| P27-16 | Cours importé, puis annulé, puis maintenu | Annulation visible à sa date, puis retirée |
| P27-17 | Lecture coupée, ou panne au milieu de l’écriture | Base identique |
| P27-18 | Déconnexion, puis arrivée d’un lot lu avant | Refusé. Se reconnecter ne crée aucun doublon |
| P27-19 | Déconnexion avec effacement | Seuls les objets créés par l’import partent |
| P27-20 | L’élève corrige, annule ou retire, puis importe | Sa correction reste, l’objet retiré ne revient pas |
| P27-21 | Matière au nom différent, note proche d’une évaluation saisie, créneau chevauché | Question avant toute écriture, réponse retenue |
| P27-22 | Une note s’ajoute le même jour dans la même matière, ou l’une d’elles change | Aucune autre note écrasée ; question si le doute reste |
| P27-23 | Deux profils | L’établissement de l’un est introuvable pour l’autre |
| P27-24 | « Trop d’essais », puis relance de Memora | L’attente continue, aucune requête |
| P27-25 | Sauvegarde puis restauration | Profil déconnecté, sans accord ; réimporter n’ajoute rien |
| P27-27 | Note redatée, ou matière renommée par l’établissement | Question, puis aucune seconde note |
| P27-28 | Horloge en avance pendant l’attente, puis remise à l’heure | Bloqué un jour au plus |
| P27-29 | Deux établissements du profil : l’un annule un cours, l’autre le maintient | Cours affiché comme prévu dans les deux ordres, signalé à vérifier |
| P27-26 | Profil sans Pronote | Matières, évaluations et créneaux entièrement manuels |

## Paquets du client ordinateur (#56)

R56-1 à R56-4 sont joués par le workflow `Paquets`, sur une machine jetable et pour chaque système (macOS : pas encore, faute de runner). R56-5 a été vérifié à la main le 23 décembre 2026. Voir [livraison](../docs/livraison.md).

| ID | Geste | Résultat vérifiable |
|---|---|---|
| R56-1 | Installer un paquet, poser une base au schéma 9 avec un cours et une révision | Base lisible |
| R56-2 | Mettre à niveau par le nouveau paquet | Version, licences et icône en place, base ni touchée ni effacée |
| R56-3 | Lancer l’application installée | Base migrée au dernier schéma, cours, date et score inchangés, application encore ouverte |
| R56-4 | Désinstaller | Application retirée, données gardées |
| R56-5 | Ajouter une dépendance sous licence non admise | La fabrication s’arrête |
| R56-6 | Installer sur une vraie machine un paquet téléchargé, puis restaurer une sauvegarde | À la main, pas encore fait |
| R56-7 | Installer sous Windows, laisser partir un rappel | Raccourci identifié (automatisé), notification au nom de « Memora » (à la main, pas encore fait) |

## Photo du cahier (#29)

Automatisés dans `tests/course_draft.rs`, avec un fournisseur fictif. La prise de vue et les écrans ne sont pas faits.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| PC1 | Copie transcrite avec matière, chapitre, phrases et puces | Brouillon rempli, aucun cours ni J |
| PC2 | Texte saisi à la main, sans analyse ni matière reconnue | Brouillon proposé, matière à choisir avant d’accepter |
| PC3 | Passages incertains et illisibles | Notion marquée, passages joints |
| PC4 | Notion retirée, champs corrigés, relance, puis acceptation | Seul le contenu corrigé est créé, avec un J0. Version dépassée refusée |
| PC5 | Arrêt juste après la création, puis nouvelle validation | Même cours, un seul cycle |
| PC6 | Abandon | Ni chapitre, ni cours, ni notion, ni J |
| PC7 | Même titre déjà présent dans la matière | Signalé, créé seulement après confirmation |
| PC8 | Autre profil, ou matière d’un autre profil | Introuvable, rien ne change |
| PC9 | Consigne écrite sur la copie | Elle reste du texte, rien n’est créé ni envoyé |
| PC10 | 30 jours sans changement, ou document supprimé | Brouillon effacé. Accepté, il reste tant que le document existe |
| PC11 | Page masquée après le brouillon | Signalé dépassé, à relire avant d’accepter. L’ancien texte n’est pas reproposé |
| PC16 | Texte réécrit sans changement de pages, écran resté sur l’état précédent | Signalé dépassé, l’ancien écran ne lève pas le signal |
| PC17 | Abandon puis nouveau brouillon, écran resté sur l’ancien | Acceptation refusée |
| PC12 | Sauvegarde avec les documents | Aucun brouillon dans l’archive (`tests/backup.rs`) |
| PC13 | Modification ou abandon pendant une acceptation | Refusée, rien n’est créé |
| PC14 | Page retirée après le brouillon | Aucun texte de la page ne reste dans le brouillon |
| PC15 | Chapitre d’une autre matière, ligne « Matière : » au milieu d’une copie | Chapitre refusé, ligne gardée dans le résumé |

## Copie corrigée (#30)

Automatisés dans `tests/marked_copy.rs`, avec un fournisseur fictif. Aucun écran n’existe.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| CC1 | J7 évalué à 90 %, copie à 39 % sur les questions comparables (T17) | Message, explication avec les deux pourcentages, proposition. Refus : aucun J, score ni évaluation changé, la proposition ne revient pas |
| CC2 | Proposition acceptée, arrêt brutal, nouvelle validation, copie rattachée de nouveau ou autre copie du même contrôle | J avancé une seule fois, palier et score intacts. S’annule comme un déplacement |
| CC3 | Panne pendant l’acceptation | Ni J avancé, ni réponse notée |
| CC4 | Texte, pages, questions, J, plafonds ou contrôle changés après l’affichage | Accepter et refuser sont tous deux rejetés, à relire |
| CC5 | Copie peu lisible, barème absent, nombre que la copie ne porte pas (T20) | « À vérifier », aucune note, aucune proposition. Le texte est relu par l’élève avant toute analyse |
| CC6 | Total des questions, barème de l’évaluation absent ou note reçue différente | Total « à vérifier ». L’évaluation n’est jamais notée |
| CC7 | Écart de 30 points, puis moindre. Erreurs de méthode, sans cause, une seule question, notions inconnues | Écart signalé à 30 points. Rien dans les autres cas |
| CC8 | Aucun jour libre, puis un seul | Message sans proposition, puis ce jour proposé |
| CC9 | Questions corrigées, puis nouvelle analyse. Ancien écran | Corrections gardées. Ancien écran refusé |
| CC10 | Aucune analyse ni transcription | Questions saisies à la main |
| CC11 | Aperçu de l’analyse accepté | Seuls partent le texte relu et les titres des notions, comme montrés |
| CC12 | Texte changé ou copie détachée avant l’envoi ou la réponse | Tâche arrêtée, réponse jetée et effacée chez le fournisseur |
| CC13 | Réponse vide, d’un autre type ou citant une notion inconnue | Refusée en entier |
| CC14 | Consigne écrite sur la copie | Elle reste du texte, sans aucun effet |
| CC15 | Autre profil, sur chaque opération (T16) | Introuvable, rien ne change |
| CC16 | Page retirée, évaluation changée ou supprimée, document supprimé | Questions effacées |
| CC17 | Sauvegarde avec les documents | Ni rattachement, ni question dans l’archive (`tests/backup.rs`) |
| CC18 | Nouvelle analyse terminée, écran resté sur la précédente | Enregistrement refusé. La nouvelle analyse est montrée, ou signalée derrière les corrections de l’élève |
| CC19 | Points changés par l’élève, absents de la copie | « À vérifier » jusqu’à sa confirmation |
| CC20 | Chapitres de l’évaluation changés après l’analyse | Questions toujours modifiables, aucun écart |
| CC21 | Réponse donnée, puis cycle retiré par la synchronisation (`tests/sync.rs`) | Cycle retiré, la réponse part avec lui |
| CC22 | Note prêtée à une autre question, numéro d’exercice ou date complète pris pour une note | « À vérifier ». Une fraction ou une date courte (« 5/10 ») ne se distingue pas d’une note |
| CC23 | Deux cycles réunis par la synchronisation, avec une réponse sur chaque appareil (`tests/sync.rs`) | La réponse vaut pour le cycle qui reste, la proposition ne revient pas |
| CC24 | Copie relue, analysée, corrigée et tranchée, puis synchronisation, copies activées ou non (`tests/sync.rs`) | Rien n’en part. Seul le J avancé arrive sur l’autre appareil |
| CC25 | Base déjà passée par la 0024, synchronisation active (`storage::migrations`) | La 0027 s’ajoute, rien n’est perdu ni noté au journal |

## Sujets blancs (#31)

Automatisés dans `tests/mock_exam.rs`, avec un fournisseur fictif, sauf mention. Aucun écran n’existe.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| SB1 | PDF élève relu en entier, textes et métadonnées, avec des réponses marquées | Aucune réponse, explication ni nom. Changer les réponses ne change pas un octet du fichier |
| SB2 | Sujet et corrigé | Deux fichiers A4 séparés, imprimés sans mise à l’échelle. Lignes et cases dans le sujet seulement |
| SB3 | Caractère absent des polices | Export refusé, rien n’est retiré de la question |
| SB4 | Exemples relus, non relus, masqués puis supprimés | Fréquences justes, reliées à leurs documents. Un exemple non relu ne compte pas |
| SB5 | Aucun exemple | Questions sur le professeur, format générique signalé, y compris sur le sujet imprimé |
| SB6 | Difficulté, nombre de questions ou densité. Nombre hors bornes, chapitre d’une autre matière | Commande conforme, ou refus |
| SB7 | Somme des points fausse d’un centième, question en moins, type non demandé, notion inconnue | Sujet refusé en entier |
| SB8 | Énoncé recopié d’un exemple, ou qui donne la réponse | Sujet refusé en entier |
| SB9 | Aperçu accepté | Seuls partent les exemples figés, les titres des notions et la consigne, comme montrés |
| SB10 | Exemple masqué ou supprimé pendant la composition, ou réécrit avant l’envoi | Tâche arrêtée, réponse effacée chez le fournisseur |
| SB11 | Réponse perdue, puis arrêt | Retrouvée sans second envoi |
| SB12 | Sujet rempli, relu puis corrigé | Correction par question, total refait par le code. Évaluations, moyennes et J inchangés |
| SB13 | Question oubliée, citation absente de la copie, points changés par l’élève (T20) | Aucun total avant confirmation. Ancien écran refusé |
| SB14 | Aucune analyse | L’élève se corrige à la main |
| SB15 | Copie détachée puis rattachée pendant la correction | Réponse jetée |
| SB16 | Vraie copie, exemple et copie de sujet blanc | Un document n’est jamais deux de ces choses, sauf une vraie copie choisie comme exemple |
| SB17 | Autre profil, sur chaque opération (T16, I11) | Introuvable. Ses exemples ne servent jamais ailleurs |
| SB18 | Sujet, matière ou page supprimés | Corrections effacées, tâches annulées, effacement demandé au fournisseur |
| SB19 | Sauvegarde avec les documents (`tests/backup.rs`) | Rien d’un sujet blanc dans l’archive |
| SB20 | Base déjà passée par la 0027, avec des tâches (`storage::migrations`) | La 0028 garde les tâches et leur ordre. Rien n’est noté au journal de synchronisation |
| SB22 | Réponse annoncée à la ligne, en gras, abrégée, ou bon choix lu dans l’énoncé (`domain::mock_exam`) | Sujet refusé en entier |
| SB23 | Questions ou choix qui ne diffèrent que d’un signe, d’un accent ou d’une majuscule, mêmes choix dans deux questions, blanc à remplir, relevé dans une citation (`domain::mock_exam`) | Acceptés |
| SB24 | Analyse qui cite « 3 » quand la copie porte « −3 », « 3,5 », « 3/4 », « ≠ 3 » ou le numéro « 3. », ou « 25°C » pour « 15°C » (`domain::mock_exam`) | Points non comptés avant vérification |
| SB25 | Sujet reçu avec un caractère qui ne s’imprime pas | Refusé, avec sa propre cause |
| SB26 | Exemple retiré, ou donné à une autre matière, avant l’envoi ou pendant l’attente | Tâche annulée aussitôt, effacement demandé si besoin |
| SB27 | Copie corrigée de plus de 30 questions choisie comme exemple | Sujet ramené à 30 questions |
| SB28 | Annulation de la lecture d’un exemple, ou sujet supprimé pendant la lecture d’une copie | L’autre tâche continue |
| SB29 | Exemple réécrit pendant l’attente | Réponse jetée |
| SB30 | « On note x la longueur AB (2 points) », « x²/2 », « temps de parcours », « Note : …/20 », barème détaillé dans un exemple (`domain::exam_format`) | Aucun total, aucune durée inventée |
| SB21 | Impression sur papier A4, espaces de réponse et corrigé | À la main, pas encore fait |

## Supports assistés (#32)

Automatisés dans `tests/support_draft.rs`, avec un fournisseur fictif. Aucun écran n’existe.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| SA1 | Cinq suggestions, deux corrigées puis acceptées, validation répétée, relance de Memora | Exactement deux supports, avec le contenu corrigé et reliés à leur notion. Trois suggestions en attente |
| SA2 | Support créé puis supprimé par l’élève, validation répétée | Il ne revient pas |
| SA3 | Aperçu accepté, avec un autre cours et un autre document dans le profil | Un seul envoi : les passages, les notions choisies et les formats, comme montrés. Rien d’autre du cours, ni nom, ni identifiant |
| SA4 | Réponse avec doublons, support déjà présent, format non demandé, extrait inventé ou d’une seule lettre, verso vide, plus de 30 suggestions | Chacune est écartée avec sa raison |
| SA5 | Correction qui crée un doublon | Signalé, créé seulement après confirmation |
| SA6 | Panne au milieu de la validation, ou une suggestion incomplète | Aucun support créé, brouillon intact |
| SA7 | Écran resté sur l’état précédent | Correction et validation refusées |
| SA8 | Réponse perdue, puis relance | Brouillon retrouvé, réponse reçue sans second envoi. Corrections gardées après une nouvelle analyse |
| SA9 | Réponse vide, démesurée, d’un autre type, ou citant un passage ou une notion non envoyés | Refusée en entier |
| SA10 | Consigne écrite dans une source | Elle reste du texte, sans aucun effet |
| SA11 | Passage absent de sa source, notion d’un autre cours, transcription à relire | Sélection refusée |
| SA12 | Source réécrite ou masquée avant l’envoi, pendant l’analyse, puis avant la validation | Rien ne part ; réponse jetée et effacée ; changement à voir avant de valider |
| SA13 | Page retirée, document supprimé, abandon, en pleine analyse et pendant l’envoi | Ni brouillon, ni passage, ni tâche. Effacement obtenu du fournisseur |
| SA14 | Analyse annulée ou coupée | Brouillon gardé, réponse jetée |
| SA15 | 30 jours sans changement | Brouillon effacé |
| SA16 | Autre profil, sur chaque opération (T16) | Introuvable, rien ne change |
| SA17 | Sauvegarde avec les documents | Aucun brouillon dans l’archive (`tests/backup.rs`) |
| SA18 | Base déjà passée par la 0028, avec des analyses et un sujet blanc | Tâches, ordre, copies et sujets gardés (`storage::migrations`) |

## Affiner les sujets blancs (#49)

Automatisés dans `tests/mock_exam.rs`, sauf mention. Aucun écran n’existe.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| AF1 | Exercice sans numéro, avec ou sans ses points, avant ou après les autres, titre sur deux lignes, « B. » ou « II. » (`domain::exam_format`) | Aucun nombre de questions deviné |
| AF2 | Total écrit dans un exemple, « Note : …/20 », « Contrôle de maths sur 20 », « Total : …/4 », ou somme des exercices (`domain::exam_format`) | Aucun total observé : 20, dit supposé et demandé |
| AF3 | Contrôle réel ajouté après un sujet composé | Le format et le sujet suivants changent, avec fréquences et sources. L’ancien sujet est identique |
| AF4 | Exemple retiré, puis dernier exemple retiré | Il disparaît des observations, puis format générique |
| AF5 | Autre enseignant, enseignant effacé, nom écrit autrement, 31 juillet puis 1er août | Profils séparés, indications comprises. Même nom, même profil. Les autres exemples sont signalés |
| AF6 | Copie corrigée d’une évaluation de l’an dernier, ou d’un remplaçant | Rangée selon son évaluation |
| AF7 | Dix exemples d’un enseignant, puis un autre enseignant | Place pour dix autres |
| AF8 | Sujet de Memora : photo rattachée, détachée, jamais rattachée, choisie avant relecture, sujet supprimé | Refusé, ou écarté dès que le texte le montre |
| AF9 | Copie validée, puis non validée, sans sujet blanc, autre enseignant ou autre année | Comparaison juste, refus, ou aucune. Ni sujet, ni format, ni évaluation, ni J changé |
| AF10 | Autre élève, même matière et même enseignant (T16, I11) | Rien de visible : format vide, copie introuvable |
| AF11 | Base déjà passée par la 0029 (`storage::migrations`) | Exemples et indications gardés et rangés. Rien n’est noté au journal de synchronisation |
| AF12 | Points d’un exercice sans numéro écrits autrement : « /10 », « 10 points », « (sur 10) », « (10 p.) », « dont 2 de bonus » (`domain::exam_format`) | Aucun nombre de questions |
| AF13 | Évaluation d’une copie déplacée dans l’année, avec dix exemples déjà choisis | Dix exemples au plus, les derniers choisis |
| AF14 | Exercice ou question bonus, « Bonus-malus » en titre, exercice sans numéro après un bonus, exercices au choix ou facultatifs (`domain::exam_format`) | Bonus non compté, titre compté, puis aucun nombre |
| AF15 | Année « 2025/2026 », date, « Page 1 sur 2 », « Bon courage ! » (`domain::exam_format`) | Le nombre juste reste lu |
| AF16 | 4 000 contrôles composés au hasard, dont le vrai nombre de questions est connu, avec bonus, titres de leçon et exercices sans numéro (`domain::exam_format`) | Nombre juste ou absent. Un contrôle sans exercice hors numéro est toujours lu |
| AF17 | « Compréhension : » et ses questions après un exercice bonus, « Traiter l’un des deux exercices », « /20 » sous un titre de leçon (`domain::exam_format`) | Aucun nombre, aucun nombre, puis le nombre si la somme confirme l’en-tête |
| AF18 | Copie corrigée dont l’évaluation a un barème, puis n’en a pas, avec un autre total dans son texte | Barème de l’évaluation, observé. Puis 20 supposé, et aucun total à comparer |
| AF19 | Sujet fait quand un total se lisait encore dans un texte, puis nouveau sujet | L’ancien est identique. Le nouveau a 20 points supposés |
| AF20 | « 1.1. », « Question 2.1 », ou liste numérotée après « Relier : » dans un exercice (`domain::exam_format`) | Aucun nombre de questions |

## Supprimer un profil (#130)

Automatisés dans `tests/removal.rs`, sauf mention. Aucun écran n’existe.

| ID | Situation | Résultat vérifiable |
|---|---|---|
| SP1 | Deux profils qui ont des lignes dans toutes les tables, le premier est supprimé | Plus une ligne de lui, ni un octet marqué dans le dossier de la base. Lignes et ordre du second identiques |
| SP2 | Table ajoutée par une migration, absente de l’essai | L’essai échoue |
| SP3 | Base en mode WAL, avec une lecture ouverte ailleurs | Suppression dite inachevée, puis journal vidé et plus aucune trace |
| SP4 | Panne à chaque table, l’une après l’autre | Les deux profils intacts |
| SP5 | Courant coupé au milieu de l’écriture du fichier (`storage::removal`) | Profil entier à l’ouverture suivante |
| SP6 | Arrêt après la suppression, puis stockage du système verrouillé | Fichiers et secrets effacés au lancement qui le permet. Ceux de l’autre profil restent |
| SP7 | Aperçu, puis ajout d’un document ou nouveau nom avant l’accord | Aucun changement, aperçu à revoir |
| SP8 | Aperçu d’un profil rattaché, avec des changements et un retrait pas encore envoyés | Signalés, copie en ligne comprise |
| SP9 | Suppression du profil actif, puis du dernier | Aucun profil actif, sans erreur |
| SP10 | Profil et rattachement devenus illisibles | Supprimé quand même |
| SP11 | Analyse en attente, envoi en cours et effacement déjà dû | Effacements obtenus du bon fournisseur après la suppression, retentés après une panne, abandonnés à 30 jours |
| SP12 | Suppression pendant un échange, que le service rende une page ou demande de tout relire, puis nouvel échange | Le profil ne revient pas, rien n’est écrit en ligne. L’élève peut le rouvrir depuis son compte |
| SP13 | Jeton de Pronote de deux profils, coffre d’abord indisponible (`pronote/src/tests/vault.rs`) | Seul celui du profil supprimé part, au second essai |
| SP14 | Base déjà passée par la 0030 (`storage::migrations`), archives des schémas 15 à 28 (`tests/backup.rs`) | Rien ne change, et tout se restaure |
