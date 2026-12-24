# Registre des décisions

Les dernières réponses du brainstorming remplacent les variantes antérieures. Le nom choisi est **Memora**, même si le sondage simulé privilégiait Orbia. Aucun sondage réel ni vérification de marque ne sont revendiqués.

| Domaine | Choix retenu | Questions encore ouvertes |
|---|---|---|
| Calendrier | J0, 1, 3, 7, 15, 30, 60, 100. Rattrapage et intervalles depuis la réussite effective | Valider les seuils et coefficients. Jusqu’où poursuivre quotidiennement après 0 % ? |
| Personnalisation | Historique individuel par matière, ajustement selon les résultats, y compris au dernier palier | Nombre de mesures, limites et correction des scores saisis par erreur |
| Charge | Sept plafonds et redistribution acceptée par l’élève | Une bulle regroupée compte-t-elle pour un ou plusieurs J ? Proposition : compter les cycles. Définir priorité des déplacements manuels et conflits insolubles |
| Contenu | Matière et chapitre obligatoires, checklist libre et indépendante du score, aide sur difficulté | Les notions signalées ont-elles un cycle autonome ou une répétition ciblée dans le cours ? Saisie en masse à confirmer |
| Contrôles | Plusieurs chapitres, préparation adaptative, poursuite après contrôle | Combiner une préparation avec un J le même jour ? Définir la moyenne pondérée et le traitement des absences |
| Archives | Conserver et ressortir les J finis | Cycle d’entretien distinct depuis J1 (#45). Le J160 a été retiré |
| Interface | Orbite, quatre satellites en taille standard, rotation, anneau et thèmes | Logo Memora, animation finale par défaut, disponibilité des widgets natifs |
| Connexions | Mode autonome. Reprise de l’intégration Pronote du POC (décidé le 23 décembre 2026), saisie manuelle toujours complète. Voir l’[audit](audit-pronote.md) | Avis juridique (CGVU, mineurs), validation réelle champ par champ, licence de Memora, programme partenaire, prise en charge par établissement, fournisseur IA, coûts, conservation |
| Technique | Tests de référence et découpage proposés | Pile, hébergement, identité, déploiement et autorisations à confirmer |

## Choix provisoires de confidentialité (#54)

Options les plus prudentes, à confirmer. Détail et sources dans [Confidentialité](confidentialite.md).

| Sujet | Choix provisoire |
|---|---|
| Services externes | Désactivés au départ pour tous. Un accord et un retrait par usage |
| Âge | Demandé seulement à l’activation d’un service externe : moins de 15 ans, ou 15 ans et plus. Sans réponse, règle des moins de 15 ans. Jamais déduit du niveau. Question reposée une fois par an, sans date de naissance |
| Serveur et IA avant 15 ans | Fermés tant que le recueil de l’accord parental n’est pas validé par un juriste |
| Pronote avant 15 ans | Écran parent et accord déclaré avant la première connexion |
| Identifiants Pronote | Stockage sécurisé de l’appareil, jamais synchronisés. « Rester connecté » décoché au départ, jeton préféré au mot de passe |
| Établissement, noms d’enseignants et correspondances Pronote | Restent sur l’appareil |
| Conservation sur serveur | Sauvegardes 30 jours, journaux 6 mois, relais d’analyse 24 heures, fournisseur d’IA 30 jours au plus, session inactive 90 jours, compte inactif 12 mois puis préavis de 30 jours, appareil révoqué 12 mois sans son nom |
| Brouillon d’analyse abandonné | Effacé de l’appareil après 30 jours |
| Recherche d’établissement par position | Accord à part à chaque usage, position non conservée. Saisie de l’adresse ou code QR toujours possibles |
| Effacement d’une pièce | Tous les dérivés partent avec elle, en 24 heures au plus sur le serveur. Pour les supports déjà acceptés, l’élève choisit. Marque de suppression sans contenu gardée 12 mois |
| Appareil révoqué | Accès coupé en 15 minutes au plus. Secrets et pièces reçues par synchronisation effacés au prochain contact, J gardés |
| Archive exportée | Pièces décochées, chiffrement proposé, avertissement avant écriture |
| Hébergement | Union européenne |

## Choix provisoires du socle profil (#3)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Taille des bulles | Compacte 120 × 64, standard 160 × 88, grande 208 × 120 pixels logiques, espacées de 16. Au plus 6, 4 et 3 J visibles. Les 4 J en taille standard suivent la référence de #52. Les plafonds de 6 et 3 J restent provisoires. À valider sur maquette |
| Profils d’un même appareil | Séparation des données, sans mot de passe local. Quiconque utilise l’appareil peut changer de profil |
| Changement de niveau | Chaque programme s’ajoute à l’historique daté, y compris pour une simple correction. Aucun passage automatique à la classe supérieure |
| Lycée | Voie facultative tant qu’elle n’est pas connue. Spécialités en texte libre, sans nombre imposé |
| Médecine | PASS, LAS ou numéro d’année, à partir de 1 |
| Profil créé avant l’ajout du fuseau | Europe/Paris, modifiable. Le niveau reste à compléter |
| Préférence d’affichage illisible | Valeur par défaut, sans effacer la valeur enregistrée. Choisir ce même défaut n’est pas vu comme un changement : il faut passer par une autre valeur pour remplacer celle qui est illisible |
| Suppression d’un profil | Possible depuis #130, par une opération dédiée ([choix provisoires](#choix-provisoires-de-la-suppression-dun-profil-130)). Un simple effacement de la ligne reste refusé par la base |

## Choix provisoires des matières (#4)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Matières proposées | Listes indicatives par niveau, plus les spécialités et modules déclarés. Elles ne reprennent pas les programmes officiels. Rien n’est ajouté sans le choix de l’élève |
| Changement de niveau | Les matières déjà ajoutées restent. Seules les propositions changent |
| Nom en double | Refusé dans un même profil, sans tenir compte de la casse, des espaces ni du codage des accents |
| Suppression d’une matière | Non proposée tant que son effet sur les cours et les cycles n’est pas décidé |
| Couleur | Opaque, saisie HEX à six chiffres. Le choix est enregistré tel quel et peut se répéter d’une matière à l’autre |
| Lisibilité | Contraste d’au moins 4,5 (WCAG AA). Sur le fond d’un thème, la couleur est éclaircie ou assombrie à l’affichage seulement. Sur un aplat, texte noir ou blanc |
| Fonds des thèmes | Clair #F7F5FF, sombre #120F1F, en attendant l’interface (#38). Les surfaces des cartes restent à vérifier |
| Coefficient | De 0,01 à 100, au centième, 1 par défaut. Zéro refusé |
| Difficulté ressentie | De 1 à 5, facultative, sans lien avec le coefficient |
| Icône | Identifiant libre (minuscules, chiffres, traits d’union), `generic` par défaut. Le catalogue de #35 décide du dessin |

## Choix provisoires des icônes de matières (#35)

Options prudentes et réversibles, à confirmer. Le sélecteur, l’aperçu et l’affichage sont faits (#38).

| Sujet | Choix provisoire |
|---|---|
| Catalogue | 18 [pictogrammes](../assets/matieres/README.md), `generic` compris. Identifiants en anglais, comme `generic`, jamais renommés ni réutilisés après livraison. Une seule icône pour toutes les langues vivantes |
| Dessin | SVG au trait sur une grille de 24, en `currentColor`, sans image tierce. Les icônes de navigation restent à part (#51) |
| Couleurs | Le catalogue n’en porte aucune : un pictogramme prend celle de sa matière |
| Teinte | Celle de la règle de lisibilité : la couleur choisie, sinon sa nuance la plus proche à 4,5 sur le fond du thème. Les surfaces des cartes restent à vérifier |
| Identifiant inconnu | `generic` à l’affichage, l’identifiant enregistré est gardé. Un identifiant bien formé mais hors catalogue est accepté à l’écriture |
| Texte de remplacement | « Pictogramme de … », sans le nom de la matière, qui reste montré à côté |
| Matières proposées | Ajoutées avec `generic` : aucune icône n’est déduite du nom |
| Choix à l’écran | Dans Matières, après l’ajout : la saisie d’une matière ne propose pas d’icône. Rien n’est écrit avant « Enregistrer l’icône » |
| Taille | 16 px au zoom 100 %, comme le texte. Sur un bouton, posé sur le fond de la fenêtre pour que la couleur reste lisible |
| Écrans | Aujourd’hui, Planning, Statistiques et Matières. La séance, Évaluations, Emploi du temps, Nouveau J et Cartes gardent la pastille. J finis ne montre que le nom |

## Choix provisoires des plafonds (#13)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Jour jamais réglé | Aucun plafond : rien n’est signalé ni proposé au déplacement. Aucune valeur n’est inventée |
| Exception datée | Indisponibilité seulement (capacité zéro), sans plafond particulier. Elle l’emporte sur le jour de la semaine. Saisie par période de 366 jours au plus |
| Valeur d’un plafond | Entier de 0 à 4 294 967 295, sans maximum métier. « 3.0 » et « 3,5 » sont refusés dans un champ de saisie |
| Bulle regroupée | Chaque cycle compte pour une révision |
| Tâche en retard | Comptée et signalée le jour même, sa date prévue étant conservée |
| Ordre des tâches d’un jour | Celui reçu. Lesquelles dépassent le plafond relève de la redistribution (#17) |

## Choix provisoires de la structure des connaissances (#5)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Chapitre en double | Titre refusé dans une même matière, sans tenir compte de la casse, des espaces, du codage des accents ni de la forme de l’apostrophe. Vaut aussi pour les cours, les notions et les noms de matières |
| Cours en double | Refusé dans un chapitre si le titre affiché et la date sont les mêmes. Un cours sans titre porte celui du chapitre. Renommer un chapitre est refusé s'il crée un tel doublon. Deux cours du même jour se distinguent par leur titre |
| Notion en double | Titre refusé dans un même cours |
| Ordre | Notions réordonnables. Cours classés par date, chapitres par ordre de saisie |
| Cible d'un cycle | Un chapitre, un cours ou une notion, choisi explicitement. Suivre l'un n'ouvre ni ne ferme le cycle des autres, et rien n'empêche de suivre à la fois un chapitre et ses cours |
| Date d'un cycle | Jour J0 donné à l'ouverture. Corriger ensuite la date du cours ne le recale que tant qu'aucune séance n'est validée ([détail](#date-dun-cours-corrigée-131)) |
| Suppression et déplacement | Ni suppression de chapitre, de cours ou de notion, ni changement de parent, tant que l'effet sur les cycles et l'historique n'est pas décidé |

## Choix provisoires de la saisie rapide (#6)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Échéance | Date facultative à laquelle le cours doit être su (un contrôle, par exemple), jamais avant la date du cours. Elle ne planifie rien. Les évaluations gardent leur propre ticket |
| Cycle prérempli | Un seul J0, sur le cours, à sa date. Suivre aussi le chapitre ou une notion reste un choix à part. Le moteur (#7) calcule les paliers suivants |
| Date proposée | Le jour courant dans le fuseau du profil, modifiable, passé ou futur |
| Chapitre saisi | S'il porte le titre d'un chapitre de la matière, le cours y est rattaché sans le modifier. Sinon le chapitre est créé avec le cours |
| Brouillon | En mémoire seulement : fermer le formulaire ou l'application l'abandonne |
| Double soumission | Une clé déjà aboutie rend le premier cours, dans son état actuel, même si le contenu renvoyé, valide, diffère. Un contenu invalide reste refusé, sans rien changer au cours déjà créé. Une soumission refusée ou en échec ne consomme pas la clé |
| Évaluation et supports | Absents du formulaire tant que leurs objets n'existent pas (évaluations, flashcards, fiches) |

## Choix provisoires des évaluations (#14)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Rattachement | Une matière et au moins un de ses chapitres. Une évaluation sur plusieurs matières se saisit matière par matière |
| Type | Contrôle, interrogation, oral, devoir maison, examen blanc, examen ou autre. Pas de titre libre |
| Date | Un jour, passé ou à venir, sans heure |
| État | Prévue ou annulée. « Passée » se déduit de la date et n'est pas enregistré |
| Note reçue | Absente tant que rien n'est reçu. Sinon des points, « absent » ou « non noté », sans motif. Une mention n'est jamais un zéro. Une évaluation annulée n'en a pas |
| Barème | De 0,01 à 1 000, au centième, facultatif tant qu'il n'y a pas de points. Des points exigent un barème : aucun « sur 20 » n'est supposé |
| Points | De 0 au barème. Un bonus qui dépasse le barème est refusé. La date prévue n'est pas contrôlée : le cœur n'a pas d'horloge |
| Coefficient | De 0,01 à 100, facultatif. Absent ne vaut pas 1 : le calcul de la moyenne relève de #21 |
| Enseignant | Facultatif, saisi à part de celui de la matière, gardé sur l'appareil |
| Source | Seule la saisie manuelle existe. La valeur « vie scolaire » est réservée à #27 |
| Retrait | Définitif, avec la note et les liaisons. Chapitres, cours et cycles restent |
| Double soumission | Non détectée : deux envois créent deux évaluations, qu'on peut retirer |

## Choix provisoires du moteur (#7)

Options prudentes et réversibles, à confirmer. Les seuils et intervalles restent expérimentaux.

| Sujet | Choix provisoire |
|---|---|
| Version des règles | Fixée à l'ouverture d'un cycle et gardée jusqu'à sa fin. Les cycles déjà ouverts suivent la version 1 et attendent leur J0 à leur date initiale |
| Séance en avance | Refusée avant la date prévue (que l'élève peut avancer, #18), pour ne pas enchaîner plusieurs paliers le même jour. La révision supplémentaire, sans effet sur le cycle, relève de #8. Un cours daté par erreur dans le futur se débloque en [corrigeant sa date](#date-dun-cours-corrigée-131) |
| Date de la séance | Jour courant dans le fuseau du profil. Saisir après coup une séance de la veille n'est pas prévu |
| J0 fait en retard | J1 le lendemain de la séance. Le jour initial du cycle ne change pas |
| Zéro au J1 | Traité comme les autres : J1 devient le palier à reconquérir, puis le J3 vient à son intervalle normal |
| Reprise après zéro | Quotidienne jusqu'au palier perdu inclus. Le valider rétablit l'intervalle normal. Un nouveau zéro garde le premier palier perdu |
| Résultats | Un par séance (date, palier, seuil, version des règles, score), gardé après l'archivage. La séance et sa checklist (#8) s'y rattacheront, les statistiques (#11) le liront |
| Double validation | Sans séance, la seconde est un conflit de version et n'écrit rien. La séance (#8) rend le premier résultat à qui rejoue la même clé |
| Profil et charge | Sans effet dans les règles version 1. L'adaptation (#12) arrive avec la version 2, l'arbitrage selon les plafonds et les indisponibilités relève de #17 |

## Choix provisoires de la séance (#8)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Séance ouverte | Enregistrée dès l'ouverture : une par cycle et par version. La rouvrir, même un autre jour, rend son score et ses cases. Ni expiration ni abandon explicite |
| Score | Confirmé une seule fois : il ne se refait pas après la révélation du cours, même s'il a été mal saisi |
| Date de la séance | Jour où elle est terminée, même si le score a été confirmé plus tôt. Les intervalles partent de ce jour |
| Fiche avant le score | Matière (nom, icône, couleur), numéro du J (palier visé), prévu ce jour ou en retard, reprise après zéro, titre du chapitre et description du cours, à défaut celle du chapitre. Ni titre de cours ni notion : pour un cycle sur une notion, son nom n'apparaît qu'après le score |
| Checklist | Instantané pris à la confirmation du score : une notion ajoutée ou renommée ensuite n'y change rien. Un cycle de chapitre réunit les notions de ses cours, par date |
| Avancement | Pourcentage entier arrondi par défaut, absent sans notion |
| Reprise ciblée | Proposition des notions signalées difficiles, à la séance et aux suivantes. Ni cycle ni échéance ne sont créés |
| Clé de requête | Donnée à chaque ouverture, à joindre à la validation. La rejouer rend la première séance. Un autre onglet, avec sa propre clé, reçoit un conflit |
| Écran périmé | La validation porte la version de la séance affichée : une case changée ailleurs donne un conflit |
| Cycle avancé sans la séance | La séance ouverte ne peut plus rien écrire. Elle est effacée si une suivante s'ouvre, sinon elle reste (cycle archivé entre-temps) |
| Révision supplémentaire | Non livrée : une séance avant l'échéance reste refusée |

## Choix provisoires de la moyenne générale (#21)

Options prudentes et réversibles, à confirmer. La formule est à confronter à la source scolaire.

| Sujet | Choix provisoire |
|---|---|
| Moyenne d'une matière | Notes ramenées sur 20, pondérées par leur coefficient |
| Moyenne générale | Moyennes des matières notées sur la durée, pondérées par le coefficient actuel de la matière : le corriger change aussi le passé |
| Note sans coefficient | Laissée de côté et signalée, pour que le client demande le coefficient. La compter comme 1 contredirait #14. Limite : sans aucun coefficient saisi, il n'y a pas de moyenne |
| Absence, évaluation non notée | Exclues, jamais comptées zéro. Une matière sans note comptée ne pèse rien |
| Arrondi | Au centième, demi vers le haut, sur le résultat seulement |
| Durées | Glissantes, terminées au jour choisi (aujourd'hui par défaut) : un, trois ou douze mois, bornes incluses. Ni mois civil, ni trimestre ou année scolaire |
| Courbe | Un point par jour noté : la moyenne générale des notes de la durée jusqu'à ce jour. La valeur d'un même jour change donc avec la durée affichée, et aussi pendant un glissement dès qu'une note plus ancienne sort de la durée. Autre option à trancher : une valeur par jour indépendante de l'affichage, qui ne serait plus la moyenne de la durée. Rien n'est ajouté entre deux points |
| Moyenne de la source scolaire | Distincte de la moyenne calculée, qui ne la remplace ni ne la complète. Son import et son affichage relèvent de #27 |
| Emplacement | « Statistiques » seulement, comme le dit le ticket, et non « Aujourd'hui » comme l'indiquent encore les [parcours](produit.md) |

## Choix provisoires de l’emploi du temps (#22)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Cours scolaire | Créneau hebdomadaire distinct des cours à réviser. Rien ne passe de l’un à l’autre, et annuler ne touche ni cours, ni cycle, ni évaluation |
| Matière | Obligatoire, pour le nom et la couleur. Une heure sans matière (vie de classe, pause) ne se saisit pas |
| Cours ponctuel | Créneau dont le premier et le dernier jour sont identiques |
| Heures | Horloge du profil, à la minute, début et fin le même jour. Aucune conversion : un changement d’heure ou de fuseau ne déplace rien |
| Semaines A et B | L’élève déclare la lettre d’une semaine, du lundi au dimanche. On alterne ensuite à chaque semaine civile, vacances comprises, sans les numéros de semaine (l’alternance casserait après une année à 53 semaines). Le premier repère vaut aussi pour les semaines qui le précèdent. Un repère postérieur recale à partir de sa semaine sans réécrire les précédentes. Poser un repère avant le premier, remplacer celui-ci ou retirer un repère peut changer la lettre de semaines passées. Sans repère, aucune lettre et aucun créneau A ou B |
| Vacances et jours fériés | Inconnus : le cours reste affiché. L’élève annule la date, ou donne une fin au créneau et en crée un autre |
| Modification d’un créneau | Vaut pour toutes ses semaines, passées comprises. Refusée, comme un changement de repère, si une annulation ou un déplacement ne tombait plus sur une date de la récurrence |
| Déplacement | Une seule date, vers un autre jour, d’autres heures ou un autre lieu. Le jour quitté garde la mention du report. Annuler ensuite ce cours remplace le déplacement : l’annulation s’affiche à la date prévue, et le jour d’arrivée ne montre plus rien |
| Chevauchements et doublons | Acceptés sans avertissement |
| Pictogramme | Calculé à l’affichage sur le jour prévu de l’évaluation, pour tous les types : rien n’est recopié. Une évaluation annulée n’en a pas. Il est porté par le jour avec sa matière, pas par un créneau. [Produit](produit.md) le prévoit « sur le cours concerné » : ce rapprochement reste à l’écran (#38) |
| Source | Seule la saisie manuelle existe. La valeur « vie scolaire » est réservée à #27 |
| Synchronisation | L’emploi du temps reste sur l’appareil, et #44 ne le synchronise pas |

## Choix provisoires du client ordinateur (#38)

Options réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Version de GPUI | 0.3.0, depuis crates.io, sans correctif Git. Version antérieure à 1.0 : chaque mise à jour peut casser l’interface de programmation |
| Couleurs | Fonds définis par le cœur (#4). Les autres teintes sont propres au client, contrastes contrôlés par un test (#51) |
| Cerveau | 55 % du plus petit côté de la zone, 420 pixels au plus. Resserré jusqu’à 160 pixels si d’autres bulles y gagnent une place. Un simple disque en attendant #52 |
| Zoom | De 80 à 200 %, commun à tous les profils et oublié à la fermeture |
| Petite fenêtre | Menu placé au-dessus de l’écran sous 736 × 736 pixels logiques, zoom compris |
| Écran d’ouverture | Aujourd’hui, ou Profils sans profil ouvert |
| Aujourd’hui | Accueil décrit [plus bas](#choix-provisoires-de-laccueil-20). J à faire dans l’ordre des priorités (#15) |
| Échéances d’un même chapitre | Une seule bulle et une seule présentation (#16, T10). Les scores se donnent l’un après l’autre, puis chaque J a sa liste et son bouton « Terminer ». Si l’un est en retard, la bulle entière est marquée en retard. Les nombres affichés comptent les J |
| J ajouté pendant la séance | Dans un chapitre ouvert, il masque de nouveau les listes à la prochaine action ou au retour dans la fenêtre, et demande son score. Les cases déjà cochées sont gardées |
| Aide après trois échecs (#46) | Au-dessus de la liste du J concerné. Un texte à trous (#47) y montre « [trou] » à la place de chaque trou, sans révélation pour l’instant. Fermée, elle ne revient pas avant le prochain lancement de l’application |
| Score non choisi | Le curseur ne vaut rien au départ et la confirmation est refusée : un appui trop rapide n’enregistre pas un zéro, puisque le score ne se corrige plus |
| Icône de matière | Le pictogramme du catalogue (#35) dans Aujourd’hui, Planning, Statistiques et Matières. Une pastille de couleur ailleurs. Toujours avec le nom |
| Matières | Ajout seulement : nom et couleur parmi les huit de départ. Corriger, enseignant, coefficient et difficulté viendront ensuite |
| Dates | Saisies en JJ/MM/AAAA, année à quatre chiffres. Pas de calendrier à ouvrir |
| Notions d’un nouveau cours | Dans un seul champ, séparées par des points-virgules |
| Après la saisie d’un cours | Retour à Aujourd’hui avec la date du J0 |
| Quitter une séance | À tout moment, sans confirmation, y compris en changeant d’écran : rien n’est validé, le score confirmé et les cases sont gardés. Un score non confirmé est perdu |
| Fermeture | Fermer la fenêtre quitte l’application, y compris sur macOS |
| Planning (#9) | S’ouvre sur la semaine en cours, et y revient à chaque passage. Vues semaine et mois. Dans le mois, choisir un jour ouvre sa semaine. La vue jour, la courbe et la simulation d’un J n’ont pas encore d’écran |
| Graphique de charge | Une barre par jour : à faire, au-delà du plafond, terminés. Un trait marque le plafond, un fond grisé un jour indisponible. Un plafond de plus du double de la plus haute barre n’est pas tracé, mais reste écrit. Le texte de chaque jour en est l’équivalent |
| Plafond d’un jour passé | Pas affiché : seul le réglage actuel est connu, pas celui d’alors |
| Plafonds (#13) | Un champ par jour. Vide : « sans limite ». 0 : « indisponible ». Les congés datés sont pris en compte et conservés, mais ne se saisissent pas encore à l’écran |
| Plafonds changés dans une autre fenêtre | Un jour modifié ici garde sa saisie, avec la valeur enregistrée à côté et un message, et le clavier quitte le champ. Les autres jours suivent. Rien n’est écrit sans un nouvel appui |
| Effet d’un plafond | Affiché pendant la saisie pour les jours déjà prévus qui deviendraient trop chargés, dix au plus. Enregistrer ne déplace rien |
| Contrôles (#14) | Écran à part, « Évaluations » depuis #51. Prochains contrôles, annulés compris, puis les passés, le plus récent en tête, pour corriger une date mal saisie. On y saisit matière, chapitres, type et date ; enseignant, barème, coefficient et note ne se saisissent pas encore, et une modification les garde. Pas de retrait définitif : annuler, puis rétablir au besoin |
| Effets d’une modification de contrôle | Si elle retire des préparations, faites ou non, elles sont listées et rien n’est écrit sans un second accord. Vaut aussi pour l’annulation. La liste vient du cœur, qui joue la modification puis l’annule. Limite connue : aperçu et écriture ne sont pas atomiques, une préparation acceptée dans une autre fenêtre entre les deux serait retirée sans avoir été montrée |
| Préparations (#19) | La proposition s’ouvre après l’enregistrement d’un contrôle si elle n’est pas vide, et reste accessible par « Préparations ». S’ouvre aussi quand la place manque, pour le dire. Acceptée ou refusée en entier. « Marquer faite » depuis Aujourd’hui ou Évaluations, sans confirmation ni retour en arrière |
| Déplacement d’un J (#18) | Bouton « Déplacer » sur chaque J du planning et sur chaque J sans place. Date saisie, sans glisser-déposer. Conflits affichés, puis « Déplacer quand même ». Après le déplacement ou son annulation, le planning montre la semaine du jour choisi. L’annulation se trouve sur le même écran que le déplacement |
| Redistribution (#17) | Signalée en haut du planning, jamais ouverte d’elle-même. Refuser ferme la proposition, qui reste disponible. Si elle ne vaut plus, à l’acceptation ou au retour dans la fenêtre, la nouvelle la remplace avec un message, et le clavier quitte le bouton d’accord |
| J sans place | Tous affichés avec ce qui les retient et le premier jour libre. L’élève peut les garder ainsi, les déplacer ou modifier ses plafonds. Un jour rempli par des préparations seules n’a aucun J à lister, et l’écran le dit |
| J d’entretien | « J3 d’entretien » en toutes lettres partout où le J s’affiche, « J3 · entretien » sur une bulle |
| J finis, nom d’une ligne | Matière, chapitre, date du cours, palier et fin. Ni titre de cours ni notion avant l’ouverture, le J pouvant être ressorti |
| J finis, lecture | Essais et cases des séances. Fiches et cartes restent hors de cet écran |
| Vacances | Case « Je suis en vacances », oubliée en quittant l’écran |
| Reprise en apprentissage | Proposée à l’ouverture de la séance d’un entretien en difficulté et après son résultat, pas dans J finis. « Continuer l’entretien » l’écarte jusqu’à la prochaine ouverture de la séance. Acceptée pendant une séance, elle la perd, score et cases compris, et le dit avant l’accord |
| Statistiques | La moyenne et l’historique des J sont deux vues séparées du même écran |
| Courbe | Un trait ne relie que deux jours notés distants de 14 jours au plus. Au-delà, la lacune reste vide |
| Glissement | Par durée entière, avec des boutons, jamais après aujourd’hui ni avant la première note. Changer de durée revient à aujourd’hui |
| Note saisie | Chiffres avec virgule ou point, deux décimales au plus. Aucun barème ni coefficient supposé |
| Noms des boutons répétés | Palier et date du cours, ou date du contrôle, puis un rang si deux restent identiques |
| Menu | Remplacé par les [rubriques de #51](#choix-provisoires-de-la-navigation-et-des-thèmes-51). Auparavant : J finis et Statistiques avant Profils. Affichage perd son raccourci à chiffre. Le menu passe au-dessus de l’écran sous 36 rem de haut (26 auparavant), pour que ses dix entrées restent visibles |
| Score d’un J terminé | À confirmer : il reste visible dans Aujourd’hui et le Planning. Seule la moyenne générale est réservée à Statistiques (#21) |
| Emploi du temps (#22) | Écran à part. S’ouvre sur la semaine en cours et y revient à chaque passage, sauf saisie en cours. Les chiffres des raccourcis suivants avancent d’un rang : Profils perd le sien, et le menu passe au-dessus de l’écran sous 39 rem de haut, portés depuis à 46 rem avec l’écran Rappels |
| Semaines A et B à l’écran | « Semaine A » ou « Semaine B » pose un repère sur la semaine affichée. « Retirer ce repère » n’apparaît que sur une semaine qui en porte un. Sans confirmation : un refus du cœur est expliqué |
| Actions sur un cours | Annuler, déplacer et rétablir une date ; modifier ou retirer le créneau. Annuler et rétablir sans confirmation. Annuler un cours déplacé l’annule à sa date prévue, et le message la nomme. Retirer un créneau demande un accord, et le refuser rend la saisie |
| Saisie des heures | « 08:30 », « 8:30 » ou « 8h30 » |
| Pictogramme de contrôle | Un losange en tête du jour, avec le type et la matière. Il ouvre le détail sur place : chapitres, date, enseignant et note. Pas sur le créneau lui-même (#22) |
| Suggestions du jour (#23) | Dans « Nouveau J », avec un accès depuis le jour courant de l’emploi du temps. Rien sur Aujourd’hui. « Préparer ces cours » ajoute une ligne non confirmée par matière, sans doubler une ligne en attente. Fermées, elles le restent pour le jour même, jusqu’au prochain lancement ou changement de profil, et « Revoir les suggestions » les rouvre |
| Saisie groupée (#24) | « Plusieurs cours », dans « Nouveau J ». Par ligne : matière, chapitre, date, titre et notions, sans description ni « à savoir pour le ». Vérification à la confirmation d’une ligne, à la demande et par Entrée, qui ne crée jamais rien. Une ligne créée reste affichée, sans champs ; la liste ne se vide que lorsque toutes le sont. Une ligne ajoutée vide suit le jour courant tant que sa date n’est pas corrigée, une ligne suggérée garde celle de son cours. Une ligne reste confirmée quand on la corrige |
| Saisie en cours | Un contrôle, un créneau, un déplacement de cours, un cours et une saisie groupée sont retrouvés en revenant sur leur écran, sans confirmation à le quitter. Un accord en attente est abandonné. Changer de profil ou quitter l’application perd la saisie |

## Choix provisoires de l’accueil (#20)

Options réversibles, à confirmer. Sur ordinateur seulement.

| Sujet | Choix provisoire |
|---|---|
| Boutons absents | « Orbite », « Cerveau » et « Cristaux », les boutons de comparaison de la maquette, d’après l’historique du ticket |
| Place des bulles | Écran moins le titre et la date, 912 × 720 pixels logiques au plus. Même calcul dans l’aperçu d’Affichage. Bulles fixes, sans rotation |
| Sans place pour une bulle | Petite fenêtre ou fort zoom : progression et « Commencer » en haut, puis tous les J en liste |
| J au-delà des places | En liste sous les bulles, « Ensuite », ouvrables directement |
| Place libérée | Le J suivant la prend, les autres bulles ne bougent pas. Passer par un autre écran sans séance ouverte les range de nouveau par priorité. Tab suit les priorités, pas les places |
| Bulle | Matière, étape et retard. Le chapitre s’ajoute au survol et au focus. Son nom accessible dit tout |
| Progression | En J et non en bulles : terminés sur terminés plus restants. Un J déplacé à un autre jour quitte le total. Les préparations (#19) n’y comptent pas |
| Préparations (#19) | Celles du jour ont leur liste sur l’accueil, sans bulle. Le planning et les plafonds les comptent à part des J, « 1 J et 1 préparation ». Un jour à venir sans J ne figure pas dans les prochaines échéances |
| Enchaînement | Après une séance, retour à l’accueil, le clavier sur « Commencer ». La séance suivante ne s’ouvre pas d’elle-même |
| Animation | 1,65 s au retour à l’accueil, après lecture du résultat, y compris par le menu. Le nombre est à jour dès le départ, l’anneau à l’arrivée. Une seule pour plusieurs J du même chapitre. Aucune pour un J ouvert depuis la liste |
| Interruption | Ouvrir une séance ou changer d’écran arrête l’animation, sans reprise, comme un changement du nombre de places. Le J est déjà enregistré |
| Mouvement réduit | Réglage système lu au lancement (macOS, Windows). Choix dans Affichage, oublié à la fermeture comme le zoom |
| Fin de journée | « Bravo ! » après l’arrivée du dernier J, une seule fois. La célébration (#53) partira de là. Retrouvée plus tard, la journée est seulement dite terminée |

## Choix provisoires du planning et de la courbe (#9)

Options prudentes et réversibles, à confirmer. L'écran relève de #38.

| Sujet | Choix provisoire |
|---|---|
| Prochaines échéances | Prochaine révision de chaque cycle après aujourd'hui, sans limite de durée. Les retards n'y figurent pas |
| Vues | Jour, semaine du lundi au dimanche, mois civil. Elles montrent les séances faites et la prochaine révision de chaque cycle. Ni projections, ni contrôles |
| Retard | Montré aujourd'hui seulement, avec sa date prévue |
| Identité d'un J | Matière, chapitre et date du cours. Ni titre de cours ni notion, comme la fiche de séance (#8) |
| Courbe | Celle du cycle du J choisi, pas des cycles précédents de la même cible |
| Motif | Recalculé par le moteur à partir des résultats, sans donnée nouvelle, sauf l'ajustement de l'intervalle, enregistré avec le résultat (#12) |
| Projection | Chaque révision faite à sa date (aujourd'hui si elle est en retard) avec juste le score du seuil, jusqu'au dernier palier. Sans score |
| Simulation | Sans date : aujourd'hui, ou l'échéance si elle est à venir. Une date passée, ou que la validation refuserait, est refusée |

## Choix provisoires de l'historique (#11)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| J0 | Compté à part : ni score moyen, ni réussite, ni retard |
| Réussite initiale | Premier essai de chaque palier de chaque cycle, avec le seuil appliqué. Après un zéro, les paliers repassés ne sont plus des premiers essais |
| Rattrapage | Tout essai d'un palier déjà tenté dans le cycle : reprise le lendemain ou remontée après un zéro |
| Retard | Jours entre la date prévue et la séance. Résultats antérieurs au schéma 11 : J0 reprend la date initiale, les autres la date décidée par la séance précédente. Sans cette séance, date inconnue, hors du compte |
| Avancement des listes | Dernière checklist de chaque cycle, à part des scores. Les notes scolaires restent dans les évaluations (#14), la moyenne relève de #21 |
| Préparations hors cycle | Enregistrées à part (#19) : aucune n'écrit dans les résultats de cycle |
| Arrondis | Pourcentages entiers arrondis par défaut, absents sans mesure |

## Choix provisoires du tri des priorités (#15)

Options prudentes et réversibles, à confirmer. Normalisations dans [Moteur des J](moteur.md#priorités-et-charge).

| Sujet | Choix provisoire |
|---|---|
| Poids | Calculables et testés, inactifs. Le tri actif est le tri de repli, jusqu’à arbitrage |
| Donnée manquante avec les poids | Si un seul J dû n’a pas ses quatre composantes, toute la liste est triée en repli. À revoir avant activation : un J sans notion suffirait à écarter les poids |
| Contrôle | Évaluations saisies (#14) seulement. L’échéance facultative d’un cours (#6) n’est pas lue. Imminent : moins de 14 jours, dans le tri de repli comme dans E |
| Rattrapage | Au sens de l’historique (#11) : palier déjà tenté dans le cycle, ou remontée après un zéro. Un simple retard se classe par sa date prévue |
| Échéance initiale | Date prévue par le moteur pour la révision attendue, pas le J0 du cycle. Un déplacement (#17) ne la change pas : le J garde son tour |
| Difficulté du cours | Notions signalées difficiles seulement. La difficulté ressentie de la matière (#4) n’est pas lue |
| Liste triée | Cycles actifs prévus aujourd’hui ou avant, sans plafond (#17). Le regroupement par chapitre vient ensuite (#16) |

## Choix provisoires des suggestions du jour (#23)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Jour | Le jour courant du profil seulement. La date d’un brouillon reste modifiable |
| Cours retenus | Tous ceux qui ont lieu ce jour, y compris plus tard dans la journée et ceux déplacés vers ce jour. Ni les annulés, ni ceux reportés à un autre jour |
| Regroupement | Un brouillon par matière, dans l’ordre de son premier cours |
| Préremplissage | Matière et date seulement. Ni chapitre, ni titre, ni échéance, même si une évaluation est prévue |
| Cours déjà saisi | La matière reste proposée, sans rien masquer : une autre partie peut avoir été vue. Revalider le même cours est refusé comme doublon |
| Fermeture | Rien n’est enregistré, pas même le fait d’avoir fermé : les suggestions reviennent à la prochaine ouverture |

## Choix provisoires des J finis (#10)

Options prudentes et réversibles, à confirmer.

| Sujet | Choix provisoire |
|---|---|
| Année du filtre | Année civile de la séance qui a validé le dernier palier, et non l'année scolaire, dont la date de bascule reste à choisir |
| Filtre par chapitre | Réunit les cycles du chapitre, de ses cours et de leurs notions |
| Titres et rattachement | Ceux d'aujourd'hui : une archive suit les renommages de sa matière, de son chapitre et de son cours |
| Consultation | Lecture seule : ni échéance, ni séance, ni modification du cycle |
| Réactivation | Préparée d'abord : la demande est vérifiée et rendue au client, sans rien écrire. Refusée tant que la cible a un cycle en cours. L'exécution est décrite dans les [choix de l'entretien](#choix-provisoires-de-lentretien-45) |
| Nouveau J sur la même cible | Ouvrir un cycle reste possible après l'archivage (#5), et laisse l'archive au dossier |
| Fiches et cartes | L'archivage n'efface rien : elles restent dans leurs bibliothèques (#25) |

## Choix provisoires des flashcards et fiches (#25)

Options prudentes et réversibles, à confirmer. L'écran relève de #38, la création assistée de #28 et suivants.

| Sujet | Choix provisoire |
|---|---|
| Matière | Obligatoire et non modifiable, une seule par support. Les liaisons vers chapitres, cours et notions restent dans cette matière : un support commun à deux matières se saisit deux fois |
| Liaisons | Aucune n'est obligatoire. Détacher un cours ne retire que cette liaison, pas celles de ses notions ni de son chapitre. Sans liaison, le support reste dans sa bibliothèque |
| Textes | Texte simple : recto et verso, ou titre et texte de la fiche, tous obligatoires. Doublons et double soumission ne sont pas détectés |
| Paquets | Cartes seulement, un paquet au plus par carte, dans la même matière. Nom unique par matière. Le paquet n'a pas de liaison propre : ses cartes les portent. Le retirer garde les cartes. Ranger n’a pas de contrôle de version : le dernier rangement l’emporte. Les paquets liés aux erreurs attendent l'analyse de copie |
| Versions | Chaque modification d'un texte ajoute une rédaction, gardée et lisible, sans retour arrière automatique. Lier ou ranger n'en ajoute pas |
| Verso | Jamais dans une liste, un détail, un historique ou une séance : seulement sur demande de révélation. Une fiche se lit en entier |
| Bibliothèques | Cartes d'un côté, fiches de l'autre, filtrées par matière, paquet, et chapitre, cours ou notion avec ce qu'il contient |
| Dans un J | Après le score seulement : les supports de la cible, de ce qu'elle contient et de ce qui la contient (une notion montre aussi ceux de son cours et de son chapitre). Les cours voisins restent à part. La bibliothèque reste ouverte à tout moment, avant le score compris. Le filtre par cours ne descend que vers ses notions : une fiche liée au chapitre est proposée dans le J sans y figurer. Pour plusieurs J d’un chapitre dus ensemble, aucun support n’est proposé avant le dernier score (#16), même ceux propres au J noté |
| Suppression | Proposée à l'unité, définitive, avec toutes les rédactions, comme le prévoit la [confidentialité](confidentialite.md) |

## Choix provisoires des textes à trous (#47)

Options prudentes et réversibles, à confirmer. L'écran, l'animation, le clavier et le lecteur d'écran relèvent de #38.

| Sujet | Choix provisoire |
|---|---|
| Forme | Un texte à trous est une carte : même bibliothèque, mêmes paquets, liaisons, versions et aide après trois échecs. Il n'a ni titre ni consigne à part : la question, s'il en faut une, s'écrit dans le texte |
| Saisie | Une suite de morceaux, affichés ou masqués, à partir de la sélection dans le texte. Aucune syntaxe de balises : accolades et crochets restent du texte ordinaire. Les morceaux affichés voisins sont réunis |
| Mise en page | Le texte est gardé tel que saisi : ni retrait des espaces autour, ni recomposition des accents, contrairement au recto et au verso |
| Trous | Au moins un. Chacun montre au moins un caractère, et ne coupe pas un caractère composé (accent, emoji, drapeau, `\r\n`). Deux trous peuvent se toucher, et le texte peut être masqué en entier. Aucune limite de nombre ni de longueur |
| Avant la révélation | Un trou ne dit ni le texte caché ni sa longueur. Un mot masqué écrit aussi ailleurs en clair reste lisible : le cœur ne le cherche pas |
| Révélation | Toute la carte d'un coup, pas trou par trou. Elle n'est pas enregistrée : revenir à la carte la montre de nouveau masquée |
| Changer de forme | Corriger une carte peut la faire passer de recto/verso à texte à trous, et l'inverse. Les rédactions passées gardent leur forme |
| Historique | Chaque rédaction passée se montre masquée selon ses propres trous et sa propre forme. Elle peut donc laisser lire un mot masqué depuis, ou un ancien recto : l’écran (#38) ne doit pas rendre l’historique, lecteur d’écran compris, avec la carte masquée |

## Choix provisoires des fiches en blocs (#48)

Options prudentes et réversibles, à confirmer. L’éditeur et la feuille d’impression relèvent de #38. Format : [format-fiche.md](format-fiche.md).

| Sujet | Choix provisoire |
|---|---|
| Blocs | Titre (3 niveaux), texte, définition (terme facultatif), exemple, illustration, schéma, pictogramme. Pas de liste ni de tableau |
| Schéma | Une image importée, avec description et légende. Aucun outil de dessin |
| Pictogramme | Un nom et un libellé obligatoire. Six dessins connus du cœur, les autres noms s’impriment sans dessin |
| Mise en forme | Gras, une seule couleur de surlignage, trois polices génériques (sans, serif, chasse fixe), par passage. Ni italique ni couleur de texte |
| Images | PNG ou JPEG, 700 Kio et 4 096 pixels de côté au plus, 12 par fiche : le client réduit les photos. Description obligatoire. Métadonnées retirées, orientation JPEG gardée |
| Fiches déjà saisies | S’ouvrent en un seul bloc de texte et ne sont réécrites qu’à la première modification |
| Anciennes fiches très longues | Au-delà des bornes des blocs (titre de 200 caractères, 200 Kio), elles restent lisibles et modifiables en texte simple, mais ne passent pas en blocs ni en fichier tant qu’elles n’ont pas été raccourcies |
| Libellés | Description, légende et libellé de pictogramme : 300 caractères, pour tenir avec leur image sur une page |
| Texte simple | La saisie de #25 reste possible pour une fiche sans blocs. Une fiche en blocs la refuse, pour ne pas perdre sa structure |
| Enregistrement | La fiche entière à chaque fois, avec sa version ; chaque changement ajoute une rédaction. Pas de brouillon ni d’enregistrement automatique |
| Images retirées | Gardées avec les anciennes rédactions, jusqu’à la suppression de la fiche |
| Transfert | Un fichier par fiche. L’importer crée une nouvelle fiche, sans liaison, dans la matière choisie ; les doublons ne sont pas détectés |
| Impression | Document HTML autonome en A4, sans script. Images jamais coupées, réduites à 220 mm de haut |
| Sauvegarde (#42) | L’archive emporte les fiches, leurs rédactions et blocs inconnus, et les images de la rédaction courante au choix de l’élève ([sauvegarde](#choix-provisoires-de-la-sauvegarde-42)) |

## Choix provisoires de l'adaptation (#12)

Options prudentes et réversibles, à confirmer. La formule est celle du ticket, ses coefficients restent expérimentaux.

| Sujet | Choix provisoire |
|---|---|
| Cycles déjà ouverts | Ils finissent avec les règles version 1, sans adaptation. Seuls les cycles ouverts ensuite suivent la version 2. Leurs essais comptent dans le profil quelle que soit leur version |
| Essais retenus | Tous ceux du palier dans la matière, reprises et remontées après un zéro comprises, tous chapitres et cycles confondus, y compris ceux déjà enregistrés le même jour. La séance en cours n'en fait pas partie |
| Échecs à J100 | Ajoutés aux essais de J60 pour l'intervalle de J60 à J100, les cinq plus récents en tout. Les réussites à J100 n'y entrent pas |
| Arrondi | Une moitié compte pour un jour : 16,5 donne 17 |
| Fenêtre et coefficient | Cumulés : la fenêtre, calculée sur le délai nominal, s'ajoute après l'intervalle raccourci ou allongé |
| Charge d'un jour | Nombre de révisions prévues des autres cycles et de préparations à faire (#19) du profil, toutes matières. Ni plafonds, ni indisponibilités, ni contrôles : un jour indisponible ou plein peut être choisi. La redistribution (#17) le signale ensuite et propose une autre date |
| Projection | Suit le profil et la charge du moment. Les séances supposées n'entrent pas dans le profil |
| Motif enregistré | Essais retenus, coefficient, fenêtre et délai, à côté du résultat. Absent des règles version 1 |

## Choix provisoires de l’aide après trois échecs (#46)

Options prudentes et réversibles, à confirmer. L'écran relève de #38.

| Sujet | Choix provisoire |
|---|---|
| Échec | Score sous le seuil du palier, zéro compris. J0 ne compte pas. Un retard n'est pas un échec |
| Série | Propre à un cycle, reprise après un zéro comprise. Seule une réussite la remet à zéro. Un nouveau cycle repart de zéro |
| Moment | Dès le score confirmé, ou après le dernier score du chapitre si plusieurs J y sont dus (#16), avant de terminer la séance, pour que l'élève s'en serve en révisant. La proposition reste due à la même séance, reprise ou terminée ; les notions et les cartes sont lues à leur état actuel |
| Une seule fois | Une proposition par série, portée par la séance du troisième échec : aucune autre séance ne la reçoit, ni au quatrième échec ni aux suivants, jusqu’à une réussite. Ce n’est pas un nombre d’affichages |
| Refus | Rien n’est enregistré, ni proposition ni refus. L’écran ferme l’aide pour la séance. **Après un redémarrage, l’aide peut réapparaître pour la même séance, même refusée** ; de même si l’écran la redemande à la reprise ou après la validation. L’éviter demanderait une donnée de plus et une migration |
| Validation sans séance | Un résultat écrit par `engine::complete_step` compte dans la série, mais aucune aide ne s’y propose : si c’est le troisième échec, la série n’en a pas. Aucun écran n’appelle encore `complete_step` ; l’écran (#38) devra passer par les séances |
| Notions fragiles | Notions de la séance signalées difficiles. Les cases non cochées des séances passées ne sont pas lues. La liste peut être vide |
| Cartes | Celles proposées dans le J (#25), recto ou texte troué seuls. La piste n'apparaît que s'il y en a |
| Découpage | Un conseil seulement : rien n'est découpé ni créé |

## Choix provisoires du groupement par chapitre (#16)

Options prudentes et réversibles, à confirmer. L'écran relève de #38.

| Sujet | Choix provisoire |
|---|---|
| Date du groupe | Le jour où les J sont à faire : un J en retard rejoint ceux du jour, sa date prévue restant affichable |
| Section | Une par cycle dû. Un cycle sur un chapitre ou une notion a sa propre section, même si la liste d'un cours la recoupe |
| Contenu commun | La bulle ne rend aucune checklist tant qu'un de ses J n'a pas de score. Un J qui devient dû ensuite dans le chapitre les masque de nouveau. La fiche d'avant score (#8), description comprise, reste visible. Les supports d'un J (#25) et l'aide après trois échecs (#46) attendent eux aussi. Une séance terminée les garde quand son propre J redevient dû, et les perd tant qu'un autre J du chapitre attend son score. Pour les listes, le masquage ne vaut que pour l'ouverture et la notation de la bulle : ouvrir une séance seule, relire, cocher, signaler ou terminer rend sa liste, et l'écran doit alors vérifier que tous les scores sont là |
| Validation | Séance par séance. Un J terminé quitte la bulle, les autres gardent score et cases. Le cœur ne vérifie pas que la liste a été affichée avant « J terminé » |
| Ordre | Une bulle prend la place de son J le plus prioritaire (#15), ses sections suivant le même tri |
| Adaptation (#12) | Chaque section garde sa suite. Comme hors groupe, ses essais comptent dans le profil de la matière et sa date dans la charge des autres cycles : l'ordre de validation peut donc changer une date |
| Enregistrement | Aucun : le groupe est recalculé à partir des J dus |

## Choix provisoires de la sauvegarde (#42)

Options prudentes et réversibles, à confirmer. L'écran est fait (#38), ses choix à la [suite](#écran-de-sauvegarde-38).

| Sujet | Choix provisoire |
|---|---|
| Format | Un seul fichier `.memora`, version 1 : manifeste, puis un enregistrement JSON par ligne, sommes SHA-256. Ni compression ni conteneur : aucun chemin ni lien à l'intérieur, rien à décompresser. Il s'écrit et se lit ligne à ligne |
| Chiffrement | Facultatif, par phrase secrète, au format `age` : [détail](#chiffrement-de-la-sauvegarde-42). Sans phrase, l'archive se lit avec un éditeur de texte. L'écran ne le propose pas encore |
| Sommes de contrôle | Elles repèrent un fichier abîmé, pas une modification volontaire. Le contenu est donc toujours revalidé |
| Contenu | Tout le profil choisi : programmes, préférences connues, réglages des rappels, matières avec le nom d'enseignant, plafonds, chapitres, cours, notions, cycles, déplacements de J, séances, résultats, évaluations et leurs préparations, emploi du temps, cartes (textes à trous compris), fiches, paquets et clés de saisie. L'établissement est compris. Les statistiques se recalculent à la lecture. Ni les autres profils, ni le profil actif |
| Images des fiches | Au choix à l'export : avec ou sans. Leur nombre et leur poids dans l'archive sont donnés avant d'écrire. L'écran propose la case décochée, comme pour les pièces (S2), et dit ce que l'élève perd ainsi |
| Image non emportée | Remplacée dans l'archive par une vignette « IMAGE ABSENTE », signalée par le cœur. Description, légende, texte et blocs restent, la fiche se modifie et l'élève peut reprendre la photo. Le format ne change pas |
| Images retirées | L'archive n'emporte que les images de la rédaction courante de chaque fiche. Les anciennes rédactions y gardent leur texte, avec la vignette à la place d'une image retirée. Rien n'est effacé sur l'appareil. **Après une restauration, une image retirée par erreur ne se retrouve plus** |
| Images d'un bloc inconnu | Le cœur ne sait pas les lire : le bloc part entier, même sans les images ou retiré de la fiche, et elles ne sont pas comptées |
| Documents (#28) | Laissés de côté par défaut, emportés avec `WithDocuments`, qui prend aussi les images des fiches. Même version du format : ce sont des tables de plus. Aucun écran ne le propose encore |
| Fusion | Aucune. Restaurer ajoute toujours un profil. Un profil de même nom ou possédant des objets de l'archive est signalé, et il faut confirmer pour garder les deux |
| Identifiants | Ceux des objets sont conservés. Si l'un existe déjà sur l'appareil, tous sont renouvelés pour la copie. Celui du profil est toujours nouveau, et le profil actif ne change pas |
| Limites | Aucune sur la taille du fichier : les images n'empêchent jamais d'exporter. 500 000 enregistrements, 1 Mio par image ou bloc gardé à part, 16 Mio par autre enregistrement et 256 Mio pour leur ensemble. La saisie ne borne pas tous les textes et n'est pas changée : un texte au-delà de 16 Mio, qu'aucune saisie à la main n'approche, est refusé à l'export avec un message qui nomme l'élément à raccourcir, sans rien modifier. Pour une carte ou une fiche, les anciennes rédactions comptent : il faut la recopier en plus court puis la supprimer. Un profil qui dépasse les autres bornes n'est pas exporté |
| Place libre | Écrire ou restaurer demande en plus, le temps de la vérification, à peu près la taille de l'archive dans le dossier temporaire du système. Sans place, l'opération échoue sans rien laisser, même si la destination, une clé par exemple, en a assez : l'export sans images reste alors possible |
| Archive fabriquée | Les images et blocs gardés à part n'ont pas de borne d'ensemble, et un élément qu'aucune rédaction ne cite est conservé. Une fois restaurée, la base peut peser plusieurs fois le fichier choisi par l'élève, à cause de ses index. La lecture d'une archive et d'une fiche est bornée |
| Export | L'archive est écrite dans le fichier choisi puis relue comme à l'import : un profil aux données incohérentes n'est pas exporté, et le fichier entamé est retiré. Une application fermée en plein export peut laisser un fichier incomplet, que la restauration refuse |
| Fichier | Créé neuf, sans jamais remplacer un fichier, lisible par le seul compte système quand le système le permet |
| Versions | Le premier schéma archivé est le 15. Les archives plus anciennes que la base sont mises à niveau par les migrations, les plus récentes refusées. Chaque migration doit déclarer la forme de ses archives, sinon un test échoue |

### Chiffrement de la sauvegarde (#42)

Options prudentes et réversibles, **à confirmer**. Emploi par un écran : [sauvegarde chiffrée](sauvegarde-chiffree.md).

| Sujet | Choix provisoire |
|---|---|
| Format | [`age`](https://age-encryption.org), mode phrase secrète, autour de l'archive inchangée. Le fichier s'ouvre aussi sans Memora, avec l'outil `age` |
| Bibliothèque | `age` 0.13.0 (projet `rage`), publiée le 1er décembre 2026, dépôt actif, licence MIT ou Apache 2.0. Encore en version 0 : ses auteurs la disent bêta. Elle ajoute 65 paquets à `Cargo.lock`, tous sous licence permissive, sans faille connue dans la base OSV au 23 décembre 2026 |
| Phrase | 12 caractères au moins, espaces non comptés, sur une ligne. Exigé pour écrire seulement : un fichier préparé avec l'outil `age` et une phrase plus courte s'ouvre |
| Accents | Ramenés à leur forme composée (NFC), pour qu'une même phrase marche d'un système à l'autre. Une phrase créée hors de Memora avec des accents décomposés, cas rare, ne s'ouvrirait pas |
| Oubli | Aucune récupération, et l'élève doit en être averti avant d'écrire |
| Coût de la phrase | 2^18 à l'écriture, comme l'outil `age` : environ une seconde et 256 Mio. Fixe, pour qu'un ordinateur rapide n'écrive pas un fichier qu'un téléphone n'ouvrirait pas. À essayer sur de vrais téléphones |
| Coût accepté | 2^19 au plus, soit 512 Mio et deux fois plus de temps. Au-delà, refus immédiat, y compris d'un fichier légitime écrit avec un coût plus élevé par un autre outil. La bibliothèque réserve cette mémoire d'un bloc, et en manquer arrêterait Memora : à essayer sur de vrais téléphones. Relever ce plafond plus tard ne casse rien |
| Phrase fausse | Même message qu'une clé abîmée dans l'en-tête : le format ne permet pas de les distinguer. Les autres dégâts sont annoncés comme un fichier abîmé, sauf dans la signature du fichier (« pas une archive ») et dans sa version ou son genre de clé (« chiffré d'une façon que Memora ne sait pas lire »), ou s'il gonfle le coût inscrit (« demanderait trop de calcul ») |
| Nom du fichier | `.memora`, chiffré ou non : Memora reconnaît le contenu, pas le nom |
| Force de la phrase | Seule la longueur est jugée. Une phrase longue mais facile à deviner est acceptée |

### Écran de sauvegarde (#38)

| Sujet | Choix provisoire |
|---|---|
| Accès | Écran « Sauvegarde » au menu. Sans profil, on l’atteint depuis Profils, pour restaurer sur un appareil neuf |
| Images | Case décochée. Le nombre et le poids sont donnés avant |
| Pendant l’opération | Lecture permise, tout enregistrement refusé avec un message : la base n’admet pas d’écrire pendant qu’elle est lue en entier, et la fenêtre se figerait. Ni arrêt, ni durée limite, ni seconde opération |
| Après restauration | Le profil actif ne change pas. Un bouton propose d’ouvrir le profil ajouté |
| Résultat | Gardé en mémoire jusqu’au changement de profil ou à la fermeture, jamais enregistré |
| Date affichée | Dans le fuseau du profil ouvert, sinon celui de Paris |

## Choix provisoires de la saisie groupée (#24)

Options prudentes et réversibles, à confirmer. L'écran relève de #38.

| Sujet | Choix provisoire |
|---|---|
| Confirmation | Ligne par ligne, aucune cochée au départ. Seules les lignes confirmées sont créées |
| Échec partiel | Pas de tout ou rien : chaque ligne a sa transaction et sa clé. Les réussites restent, les autres lignes gardent leur saisie |
| Doublon | Même règle qu'à l'unité (matière, chapitre, titre affiché, date), signalée avant l'envoi puis revérifiée à la création. De deux lignes identiques confirmées, une seule est créée. Le signalement avant envoi avertit sans bloquer |
| Brouillon | En mémoire seulement, comme la saisie unitaire : fermer abandonne les lignes non créées |
| Nombre de lignes | Sans limite |

## Choix provisoires de la redistribution (#17)

Options prudentes et réversibles, à confirmer. L'écran relève de #38.

| Sujet | Choix provisoire |
|---|---|
| Jours examinés | Aujourd'hui et les six suivants. Une surcharge plus lointaine sera proposée à son approche |
| Charge d'aujourd'hui | Les J qui restent à faire. Ceux déjà terminés ce jour ne prennent plus de place, comme pour les plafonds (#13) |
| Destination | Un des sept jours qui suivent le jour surchargé, jamais plus tôt. Les plus proches qui suffisent, puis à chaque fois le moins chargé, le plus tardif à égalité : 10/3/4 donne 6/5/6 |
| J déplacés | Les moins prioritaires selon le tri actif (#15), qui ont une place. Les jours sont traités du plus proche au plus lointain, sans chercher la meilleure répartition de toute la semaine |
| J protégés | Jamais déplacés par une proposition : séance dont le score est confirmé, date choisie par l'élève (#18), contrôle du chapitre à moins de 14 jours du jour examiné, rattrapage en cours. Un simple retard ne protège pas, mais passe devant par sa date |
| Échéance à ne pas franchir | Prochain contrôle du chapitre, et échéance facultative d'un cours (#6), que le tri des priorités ne lit pas : la révision reste avant ce jour. Une échéance de cours ne protège pas pour autant le J |
| Sans place | Le jour reste en conflit : tous ses J sont rendus avec ce qui les retient et le premier jour libre pour chacun, s'il existe. L'élève tranche par un déplacement volontaire (#18). Une proposition peut contenir à la fois des déplacements et des conflits |
| Accord | En bloc. Pas d'acceptation J par J |
| Proposition | Jamais enregistrée. L'acceptation la recalcule sous verrou et l'exige identique : charge, versions, plafonds, contrôles, jour. Sinon rien n'est écrit et la nouvelle est rendue |
| Refus | Rien n'est écrit, pas même le refus : la même proposition revient à la prochaine demande |
| J déplacé | Sa nouvelle date devient la date prévue : planning, bulles, retard et charge la suivent. La suite du cycle part toujours du jour où la séance est faite. La date quittée est gardée. Un report accepté n'est donc pas compté comme un retard, même si le J était déjà en retard |
| Bulles | Chaque J est déplacé seul : une bulle peut se partager entre deux jours, ou en rejoindre une autre du même chapitre |
| Séance ouverte sans score | Ne retient pas le J. Déplacé, il en ouvrira une nouvelle à sa date |
| J0 | Déplaçable comme les autres. Le jour initial du cycle ne change pas |

## Choix provisoires des rappels (#33)

Options prudentes et réversibles, à confirmer. L'écran est fait (#38). L'envoi est fait sur ordinateur, tant que Memora est ouverte ; restent l'application fermée et le mobile.

| Sujet | Choix provisoire |
|---|---|
| Réglage | Par profil et par type : activé ou non, et une heure. Désactivé au départ, 17 h proposée |
| Écran (#38) | Un écran « Rappels ». « Activé » s’enregistre aussitôt, l’heure avec « Enregistrer l’heure » ou Entrée, écrite `HH:MM`. Il dit quand les rappels partent et ce que le système permet |
| Fuseau | Celui du profil. Pas de fuseau propre aux rappels : un changement de fuseau passe par celui du profil |
| J dus | Un rappel par jour où au moins un J est à faire, retards et J d'entretien compris. Aussi un jour indisponible (plafond à zéro) |
| Contrôles | La veille de chaque contrôle prévu sans résultat, et chaque jour où une préparation acceptée reste à faire. Jamais le jour du contrôle ni après. Un seul rappel par jour |
| Réorganisation | Seulement la redistribution (#17) avec au moins un déplacement à accepter. Un jour en conflit sans déplacement possible, et les préparations à reproposer, ne rappellent rien. Un seul rappel à venir par profil, à la prochaine heure choisie : ni répétition programmée, ni insistance tant que l'application reste fermée |
| Refus d'une proposition | Comme pour #17, rien n'est écrit : tant que la surcharge dure, le prochain recalcul reprogramme un rappel. Couper ce type l'arrête |
| Avance | 14 jours, aujourd'hui compris, et 60 rappels au plus (iOS en garde 64). Application fermée plus longtemps : plus aucun rappel |
| Plusieurs profils | Une seule file pour l'appareil, tous les profils. Même type à la même heure : un seul rappel, qui ne nomme personne |
| Changement d'heure | Une heure qui n'existe pas part une heure plus tard, une heure répétée à sa première occurrence |
| File de l'appareil | Jamais enregistrée par le cœur. L'identifiant dit le type et l'instant : le client donne ceux en attente, le cœur rend ceux à annuler et à programmer. Seuls les identifiants `memora.rappel.` sont annulés |
| Autorisation | État donné par le client à chaque calcul, jamais enregistré. Demandée quand un rappel est activé et qu'elle ne l'a jamais été. Refusée : tout est annulé, les réglages restent |
| Texte | Fixe, un par type, sans détail scolaire : « Tes J t’attendent. », « Un contrôle se prépare. », « Une réorganisation attend ta réponse. » |
| Heure ou fuseau changé après l'envoi | Pas de second rappel du même type ce jour, si le client redonne les identifiants partis depuis la veille. Entre profils réglés à des heures différentes, celui qui n'était pas encore programmé est aussi retenu |
| Heure passée, pas encore délivré | Gardé tant qu'il reste utile, annulé sinon |
| Horloge reculée | Sur ordinateur, un identifiant déjà parti ne repart jamais, même si son heure redevient future. Le cœur, lui, permettrait de le reprogrammer |
| Envoi sur ordinateur | Seulement tant que Memora est ouverte. Ni démarrage automatique, ni rappels programmés auprès du système (#56) |
| Système | Linux et Windows : `notify-rust` (MIT ou Apache-2.0). macOS : `osascript`, car `notify-rust` sans paquet d'application se fait passer pour le Finder par une API abandonnée, ou exige un `.app` |
| Nom affiché | « Memora » avec l'[installateur](livraison.md) Windows (#56), « Windows PowerShell » depuis les sources. Sur macOS, « Éditeur de script » même avec le paquet |
| Autorisation sur ordinateur | Memora n'en demande aucune. Windows dit si les notifications sont coupées ; macOS et Linux ne le disent pas, et l'écran ne prétend pas le savoir. Sans rappel activé, le système n'est pas interrogé |
| Heure passée sur ordinateur | Ne part que ce qui a été vu à venir pendant ce lancement : ni au démarrage après l'heure, ni en choisissant une heure passée. Après une veille, seulement le même jour, une fois par type |
| Envoi unique | Identifiant noté dans `rappels-envoyes.txt`, à côté de la base, avant l'envoi : au pire un rappel manque, jamais deux. Un envoi raté n'est pas retenté. Fichier absent des sauvegardes, sans migration |
| Attente | Jusqu'au prochain rappel, et 60 secondes au plus : une veille ou un changement d'heure est vu en principe après une minute d'éveil ; macOS peut ralentir une application masquée |
| Système muet ou données illisibles | Un envoi est abandonné après 10 secondes. L'écran le dit dans les deux cas, et les données sont relues chaque minute |
| Fuseau sur ordinateur | Le client ne corrige pas encore le fuseau d'un profil : il reste celui choisi à la création. Un élève qui change de fuseau est rappelé à l'heure de l'ancien |
| Fuseau changé, jour voisin | Le jour d'un envoi passé se relit dans le fuseau actuel du profil : après un grand décalage, le rappel du lendemain peut manquer |

## Choix provisoires des préparations ciblées (#19)

Options prudentes et réversibles, à confirmer. L'écran relève de #38, les rappels de #33.

| Sujet | Choix provisoire |
|---|---|
| Unité | Une préparation porte sur un chapitre d'un contrôle, un jour donné. Elle n'a ni score, ni palier, ni checklist : faite ou non |
| Nombre | Une par chapitre, plus une si au moins une notion y est signalée difficile, plus une si la dernière restitution d'un chapitre, cours ou notion suivi est sous le seuil (tous cycles confondus : un entretien arrêté pèse jusqu'à la restitution suivante, #45). Sans mesure, rien n'est supposé. La difficulté ressentie de la matière n'est pas lue |
| Jours possibles | Les sept jours avant le contrôle, aujourd'hui compris, jamais le jour même. Une seule par jour pour un même chapitre, tous contrôles confondus |
| Jour choisi | Le chapitre le moins pourvu d'abord. Un jour sans J du chapitre, puis le moins chargé, puis le plus proche du contrôle. Si les places manquent, les chapitres échangent les jours nouvellement proposés pour en remplir le plus possible. Une préparation déjà acceptée ne participe pas à cet échange. Tant qu'il reste des places, aucun échange n'est fait pour éviter un J du chapitre : ce chevauchement est seulement signalé |
| J préservés | Aucun J n'est déplacé et aucun plafond n'est dépassé : une préparation ne prend qu'une place libre, et laisse celles où la redistribution (#17) proposerait de déplacer les J d'un jour surchargé. Seule la prochaine révision de chaque cycle est connue, pas les suivantes |
| Sans place | Signalé par chapitre, sans rien écrire |
| Accord | En bloc, par contrôle. La proposition n'est jamais enregistrée : l'acceptation la recalcule sous verrou et l'exige identique, comme pour #17. Refuser n'écrit rien |
| Préparation déjà acceptée | Garde son jour tant qu'il convient. Elle est reproposée ailleurs si son jour dépasse son plafond ou si un J en surcharge a besoin de la place, et retirée si elle n'est plus utile |
| Date du contrôle modifiée | Les préparations à faire de ce contrôle qui ne sont plus dans les sept jours qui le précèdent partent aussitôt, y compris une préparation manquée d'un contrôle reporté. De nouveaux jours sont proposés, les autres restent. Rien n'est replacé sans accord. Les autres contrôles ne changent pas |
| Contrôle annulé ou retiré | Toutes ses préparations partent, même faites. Rétablir le contrôle demande une nouvelle proposition |
| Résultat reçu, chapitre retiré | Les préparations restant à faire partent, celles déjà faites restent |
| Préparation manquée | Montrée et comptée aujourd'hui jusqu'à la veille du contrôle, puis plus jamais. Si le contrôle passé est reporté de quelques jours, elle revient, tant qu'elle est dans les sept jours qui le précèdent. Elle ne peut plus être marquée faite le jour du contrôle |
| Faite en avance | Autorisé : aucun intervalle n'en dépend. Le jour réel est gardé |
| Même jour qu'un J du chapitre | Les deux restent et prennent chacun une place. Le J seul fait avancer son cycle, et il est nommé. Faire la préparation ne valide pas le J, ni l'inverse |
| Charge | Une place par préparation à faire, dans la redistribution (#17), dans l'aperçu d'un déplacement (#18) et dans la charge lue par l'adaptation (#12). Faite, elle n'en prend plus, comme un J terminé |
| Redistribution | Elle ne déplace que des J, jamais une préparation : un J ordinaire arrivé plus tard sur un jour plein est donc celui qu'elle propose de déplacer. Reproposer les préparations du contrôle est l'autre solution. Un jour surchargé par des préparations seules est un conflit sans J à trancher |
| Retrait d'une seule préparation | Non proposé |

## Choix provisoires du déplacement volontaire (#18)

Options prudentes et réversibles, à confirmer. L'écran et le glisser-déposer relèvent de #38.

| Sujet | Choix provisoire |
|---|---|
| Date choisie | Aujourd'hui ou plus tard, plus tôt ou plus tard que la date prévue. Passée ou inchangée : refusée. Un J ne s'avance pas au jour de sa dernière séance, pour ne pas enchaîner deux paliers (#7) |
| Avancer un J | Permis : le J se fait alors à la date choisie, et la suite part de cette séance, avec l'intervalle habituel. Limite connue : en avançant chaque jour le J suivant, l'élève peut enchaîner les paliers sur des jours consécutifs |
| Conflits signalés | Plafond atteint ou jour indisponible, contrôle du chapitre et échéance du cours (#6), à partir de la date prévue (d'aujourd'hui en retard), quand la date choisie tombe ce jour-là ou après. Les contrôles antérieurs à la date prévue sont ignorés. Seuls le premier contrôle et la première échéance sont cités. Un jour jamais réglé n'a pas de limite |
| Accord | Un seul, pour tous les conflits de l'aperçu. La confirmation recalcule l'aperçu et l'exige identique, sinon rien n'est écrit |
| Premier jour libre | Proposé quand la date choisie n'a pas de place, jamais la date actuelle du J : parmi les sept jours suivants, avant le contrôle et l'échéance |
| Motif | L'origine du déplacement : choix de l'élève ou redistribution. Ni texte libre, ni trace des conflits acceptés |
| Séance commencée | Score confirmé : ni déplacement ni annulation, la séance se termine d'abord. Sans score, elle devient périmée et une nouvelle s'ouvrira |
| Annulation | Le dernier déplacement de la révision attendue, un à la fois, proposition acceptée comprise. Elle rend la date quittée, même passée, et la ligne du déplacement est effacée : une date choisie puis annulée ne protège plus le J et ne laisse pas de trace. Sans avertissement, même si le jour retrouvé s'est rempli : la redistribution le signalera. Après la séance, plus d'annulation |
| Bulles | Comme la redistribution : chaque J se déplace seul. Parti du jour, il n'est plus attendu par les autres scores du chapitre. Limite connue : déplacer un J non noté, lire la liste des autres puis annuler permet de le noter après avoir vu le contenu commun |

## Choix provisoires de l’entretien (#45)

Options prudentes et réversibles, à confirmer. L'écran relève de #38.

| Sujet | Choix provisoire |
|---|---|
| Première révision | Le J1 d'entretien est à faire le jour même de la réactivation, sans J0 |
| Adaptation | Coefficients, fenêtre et marge de la règle 2. Les essais d'entretien et d'apprentissage ne se mêlent pas dans le profil, leurs seuils différant |
| Jour léger | Au plus un J ou une préparation (#19) restant à faire aujourd'hui, retards compris, et une place sous le plafond du jour. Ce qui est déjà fait ne compte pas, comme pour les plafonds (#13) |
| Vacances | Memora ne les connaît pas : l'élève les déclare à la demande, sans que ce soit enregistré. Les congés des plafonds restent des jours indisponibles, pas des vacances |
| Années passées | Dernier palier validé avant le 1er janvier de l'année en cours (année civile, comme le filtre des J finis) |
| Cours proposés | Un par cible, pour sa fin la plus récente, sans cycle en cours, du plus ancien au plus récent, sans limite de nombre |
| Refus | Rien n'est écrit, pas même le refus : la proposition revient à la prochaine demande |
| Demande répétée | Refusée tant que la cible a un cycle en cours. Une demande gardée au-delà de la fin de ce cycle reste valable |
| Difficultés répétées | Trois échecs de suite sur le cycle d'entretien, comme l'aide (#46). La reprise reste proposée tant qu'aucune séance n'est réussie |
| Reprise en apprentissage | L'entretien s'arrête, avec son historique mais hors des J finis, et un cycle d'apprentissage s'ouvre avec son J0 le jour même. Une séance restée ouverte est perdue, score confirmé compris |
| Fin d'un entretien | Le J100 validé, il rejoint les J finis à côté du J d'origine et peut être réactivé à son tour |
| Version | L'entretien est la version 3 des règles : ni table, ni colonne, ni migration. Une version de Memora antérieure refuse une archive qui en contient, et ne sait plus lire une partie des données d'un profil de la base qui contient un entretien, en cours, fini ou arrêté (planning, J finis, historique et séances de la matière). À revoir avant une première diffusion |
| Historique par palier | Un même palier réunit apprentissage et entretien ; chaque réussite reste jugée à son propre seuil |

Ne pas confondre l’état d’un prototype avec une fonctionnalité livrée. Les identifiants MJ historiques restent stables pour éviter de perdre les références. Les tickets liés aux dépendances externes peuvent être préparés avec un adaptateur fictif.

## Choix provisoires de la liaison Swift et Kotlin (#39)

Options prudentes et réversibles, à confirmer. Détail dans [Liaison Swift et Kotlin](liaison-mobile.md).

| Sujet | Choix provisoire |
|---|---|
| Outil | UniFFI 0.33.0, version exacte, licence MPL-2.0. Kotlin passe par JNA : le générateur JNI est encore expérimental |
| Étendue | Premiers écrans mobiles seulement : profil, matière, nouveau J, bulles du jour, séance, planning, simulation. Le reste est listé dans la documentation |
| Séance | Ouverte par sa bulle, même pour un seul J, pour ne pas révéler une checklist avant le dernier score |
| Fil de la base | Un fil Rust par base ouverte, opérations une à une. Une longue opération retarde les suivantes, sans bloquer l’écran |
| Annulation | Une opération commencée va à son terme. Une coroutine Kotlin annulée retire celle qui attendait, une tâche Swift annulée ne change rien |
| Fermeture | L’opération en cours se termine, celles qui attendent sont refusées |
| Version | Version de la crate et empreinte du contrat, exigées à l’ouverture. Toute modification de `mobile/src`, même d’un commentaire, change l’empreinte |
| Interfaces générées | Non versionnées dans Git, régénérées avec la bibliothèque |
| Refus sans nom | Une erreur du cœur absente du contrat arrive en `Other`, avec son texte : ajouter une erreur au cœur n’oblige pas à changer la liaison |
| Contrôles | Rust et Kotlin en CI sous Linux, Swift à la main sur un Mac |

## Choix provisoires des cartes et fiches dans le client ordinateur (#38)

Options prudentes et réversibles, à confirmer. La première tranche saisit les cartes et lit les fiches, la seconde ajoute l’éditeur de fiches en blocs, les images, l’export, l’import et l’impression.

| Sujet | Choix provisoire |
|---|---|
| Place | Deux écrans depuis #51, « Flashcards » et « Fiches mémo » : deux bibliothèques filtrées par matière, par chapitre, cours ou notion, et par paquet. « Depuis le cours » veut dire ce filtre, puis, dans la séance, les boutons de chaque J après le dernier score |
| Lecture | Une carte ou une fiche à la fois, « Précédente » et « Suivante » en boucle. Dans la séance, elle remplace la liste à cocher, retrouvée telle quelle au retour |
| Retournement | Toute la carte d’un coup. La carte se déplie en largeur, sans rotation, que le moteur graphique n’offre pas. Rien ne bouge quand les animations sont réduites. Quittée, elle revient masquée |
| Masqué | Le verso et les solutions ne sont demandés au cœur qu’à l’activation : ils ne sont ni à l’écran ni dans l’arbre d’accessibilité avant. « Modifier la carte » les montre, et le dit aux lecteurs d’écran |
| Saisie | Champs de plusieurs lignes : Entrée passe à la ligne, Tab en sort, « Enregistrer » valide. Début et Fin vont aux bouts de la ligne saisie, même repliée à l’écran |
| Trous | Sélectionner un passage, puis « Masquer la sélection » : il absorbe les trous qu’il chevauche. Écrire dans un trou le complète, écrire à son bord reste visible, un trou vidé disparaît. Un bouton par trou le démasque |
| Liaisons | Chapitres, cours et notions, à la création puis sous la carte, enregistrées à chaque coche |
| Paquets | Choisir un paquet de la matière ou en nommer un nouveau à l’enregistrement. Pas encore de renommage ni de retrait à l’écran |
| Saisie en cours | Gardée en changeant d’écran, jusqu’à « Annuler », « Enregistrer » ou un changement de profil. Jamais écrite avant « Enregistrer » |
| Modifiée ailleurs | L’enregistrement est refusé et la saisie gardée. Un second « Enregistrer » remplace l’autre version, qui reste dans l’historique |
| Suppression | Pas encore à l’écran |
| Éditeur de fiche | Une suite de blocs : titre, texte, définition, exemple, pictogramme, illustration, schéma. « Monter », « Descendre » et « Retirer » sur chacun, sans glisser-déposer. Une fiche en texte simple s’ouvre comme un bloc de texte et devient une fiche en blocs au premier enregistrement qui y change quelque chose |
| Mise en forme | Sélectionner, puis « Gras », « Surligné » ou « Police » (sans empattement, avec, chasse fixe). Pas de raccourci clavier propre |
| Ajout en fin | Un bloc s’ajoute à la fin, puis se monte |
| Images | Une image trop lourde ou trop grande est réduite à 2048 pixels de côté, en PNG si elle l’était et tient, sinon en JPEG de qualité 85. Une description est exigée par le cœur, la légende est facultative |
| Bloc inconnu | Montré « non pris en charge », déplaçable et retirable, jamais modifié |
| Liaisons d’une fiche | Choisies à la création, puis sous la fiche. Une fiche importée n’en a aucune |
| Import | Dans la matière du filtre, ou la seule matière. Sinon, message qui demande d’en choisir une |
| Impression | Page ouverte par l’application par défaut, souvent le navigateur. Fichier temporaire dans le dossier des données, pas dans celui du système, pour rester privé |
| Attente | Pendant un dialogue, une lecture, une réduction ou une écriture, l’écran est gardé. Une lecture ou une réduction est abandonnée après 90 secondes |
| Retour et retournement | « Revenir » et « Retourner » sont au-dessus de la carte ou de la fiche : une longue lecture s’ouvre à son début, avec le clavier en vue |

## Choix provisoires de la navigation et des thèmes (#51)

Options réversibles, à confirmer, surtout les dessins : la galerie de référence n’a pas été consultée.

| Sujet | Choix provisoire |
|---|---|
| Icônes | Douze dessins propres à Memora dans l’esprit « Relief », un fichier par rubrique, à remplacer par ceux de la maquette |
| Rubriques | Quatre groupes : Réviser, Cours, Mémoriser, puis Réglages en bas. Agenda et Écho, sans écran, ne s’affichent pas |
| Écrans hors de la liste du produit | Matières et Nouveau J dans « Mes cours ». Affichage, Profils, Plafonds, Rappels et Sauvegarde dans « Réglages ». Toujours à deux gestes au plus |
| Noms | L’écran « Contrôles » s’appelle « Évaluations ». Ce qu’on y saisit reste un contrôle, un devoir ou un oral |
| Raccourcis | Cmd ou Ctrl + 1 à 9 ouvrent les mêmes écrans qu’avant, donc pas dans l’ordre du menu |
| Thème | Sombre au départ, comme avant. La bascule soleil et lune écrit la préférence déjà présente dans le profil : aucune donnée nouvelle, aucune migration. Pas de suivi du thème du système |
| Couleurs | Quatre fonds par thème, du blanc lavande au noir violet. Textes à 4,5:1 au moins sur chacun, pictogrammes de matières, contours et focus à 3:1. Icônes de rubriques : 3:1 sur 60 % au moins de leur surface pleine, toujours avec un nom écrit |
| Filet des cartes | Décoratif, sous 3:1 : la carte se lit sans lui. Champs et options gardent un contour à 3:1 |
| Filtre des bibliothèques | Matière, chapitre, cours ou notion gardés en passant des Flashcards aux Fiches mémo et retour. Oublié sur tout autre écran, comme avant |
| Bouton indisponible | Grisé, toujours atteint au clavier et annoncé « Indisponible ». Seulement pour les périodes des Statistiques, pour l’instant |
| Logo | Écho Indigo dans le menu. Variantes monochromes dessinées, pas encore utilisées. Ni icône de lancement ni export |
| Textes | Police du système. Corps de 15 pixels, titres de 27 et 17, précisions de 13, le tout suivant le zoom |

## Choix provisoires des sons (#37)

Options prudentes et réversibles, à confirmer. Les sons n’ont pas encore été écoutés par l’élève.

| Sujet | Choix provisoire |
|---|---|
| Au départ | Coupés, volume 40 %. Un son ne surprend personne en classe ou en bibliothèque |
| Réglage | Un seul interrupteur pour tous les sons, et cinq volumes : 20, 40, 60, 80 et 100 %. Par profil, dans deux préférences (ADR-001) : aucune migration, et la sauvegarde les emporte |
| Catalogue | Validation d’un J : deux notes montantes. Fin de journée : quatre notes. Calculés par `desktop/src/audio/synth.rs`, sans fichier audio |
| Fin de journée | Plus aucun J à faire, retards compris. Son son remplace celui de la validation. Les préparations de contrôle, qui ne sont pas des J, ne comptent pas et ne sonnent pas |
| Événement redit | Un J ne sonne qu’une fois, et la fin de journée une fois par jour et par profil, tant que Memora reste ouvert. Après un redémarrage, une reprise en apprentissage terminée peut l’annoncer de nouveau |
| Aperçu | Joue même sons coupés, au volume choisi. N’écrit rien |
| Mode silencieux | Le volume et la coupure du système s’appliquent. « Ne pas déranger » et « Concentration » ne sont pas consultés, et l’écran le dit |
| Échec | Sans périphérique ou sortie refusée, silence sans message. La sortie s’ouvre sur un fil à part, le temps d’un son |

## Choix provisoires de la mascotte (#34)

Options réversibles, à confirmer, surtout les dessins : aucun modèle de référence n’a été consulté.

| Sujet | Choix provisoire |
|---|---|
| Dessin | Une petite planète au visage du logo Écho, avec un anneau, deux lunes pour mains et une huppe de comète. Sans nom. Un fichier par état, par thème et par pose, à remplacer sans toucher au code |
| Contrariété douce | Réservée aux soucis de Memora, quand Aujourd’hui ne se lit pas. Jamais à l’élève : ni score, ni échec, ni retard ne la provoquent |
| Échecs | Un échec isolé, ou deux de suite, ne montrent rien de particulier. Au troisième, elle accompagne l’aide existante (#46) et disparaît si l’élève la ferme. Aucun texte ajouté |
| Victoire | Tous les J du jour terminés et aucune préparation en attente. Jour vide, ou préparation restante : état neutre |
| Où elle paraît | Dans Aujourd’hui seulement : accueil sans J, jour sans J, fin de journée, données illisibles, restitution avant le score, aide. Jamais à côté des J à faire |
| Mouvement | Un seul, de 1,1 seconde, à l’arrivée d’un état. Aucun avec les animations réduites. Fenêtre inactive, il attend s’il n’a pas commencé, sinon il s’arrête et ne reprend pas. Une journée finie ne se fête qu’une fois |
| Fenêtre moyenne | Au centre d’Aujourd’hui, elle rapetisse, puis s’efface quand le texte prend toute la place. Plus tôt s’il reste une préparation, car le texte est plus long |
| Masquer | Réglages, Affichage. Montrée au départ. Par profil, dans une préférence (ADR-001) comme les sons : aucune migration, et la sauvegarde l’emporte |
| Mobile | Le réglage n’est pas dans le contrat Swift et Kotlin. Les règles et les descriptions sont dans le cœur, prêtes à être exposées |

## Choix provisoires de la lecture de Pronote (#27)

Options prudentes et réversibles, à confirmer. Détail dans [Lecture de Pronote](pronote.md).

| Sujet | Choix provisoire |
|---|---|
| Accord parental | Déclaré par l’élève avant toute première connexion, quel que soit son âge. Plus strict que la règle des moins de 15 ans ci-dessus, et sans demander l’âge |
| Rester connecté | Seulement avec le code QR, qui donne un jeton. Après une connexion par mot de passe, il faudra le saisir de nouveau |
| Établissements | Hébergés par Index Éducation (`*.index-education.net`) seulement |
| Comptes | Espace élève seulement. Espace parent, ENT et ÉduConnect refusés avec une explication |
| Identifiants des objets lus | Calculés à partir du contenu, car ceux de Pronote changent à chaque session |
| Notes | Période scolaire courante. Mentions réduites à « absent » ou « non noté », sans motif |
| Devoirs et moyennes publiées | Non lus : rien dans Memora ne les reçoit |
| Certificat ajouté au système | Refusé. Pronote est alors injoignable derrière un filtre qui déchiffre le trafic, mais le compte n’est pas exposé |
| Nouvelles dépendances | `ureq`, `rustls` et `aws-lc` pour HTTPS, licences permissives. Autorités de Mozilla sous CDLA-Permissive-2.0 |

## Choix provisoires de l’import de Pronote (#27)

Options prudentes et réversibles, à confirmer. Détail dans [Import dans Memora](pronote.md#import-dans-memora). Aucun essai contre un vrai serveur Pronote.

| Sujet | Choix provisoire |
|---|---|
| Note sans chapitre | Pronote n’en donne pas. L’évaluation importée n’en a aucun, par exception à la règle de #14, plutôt qu’un chapitre inventé. Elle compte dans les moyennes, pas dans les priorités d’un chapitre. La corriger demande d’en choisir un |
| Type d’une évaluation importée | « Autre » : Pronote ne le dit pas |
| Emploi du temps | Un créneau par cours daté, sans deviner de récurrence ni de semaines A et B. L’écran des créneaux aura donc beaucoup de lignes importées, à regrouper ou à masquer |
| Créneau saisi par l’élève | Il fait foi : seules les annulations y sont reportées |
| Matières | Reliées d’office si le nom est le même à la casse, aux accents et à la ponctuation près, et montrées dans le bilan. Sinon l’élève choisit, sauf si toutes ses matières sont reliées à d’autres encore lues : la nouvelle est alors créée. Le lien est définitif |
| Note proche d’une évaluation saisie | Demander le même jour, ou à sept jours près sans résultat différent. De même pour une note importée qui n’est plus lue, car sa date a pu changer |
| Bonus et notes facultatives | Importés sans coefficient, donc hors des moyennes. Une note au-dessus de son barème n’est pas importée |
| Correction de l’élève | Elle l’emporte pour toujours, champ par champ. La nouveauté laissée de côté est comptée |
| Deux établissements qui se contredisent sur un créneau saisi | Le cours reste affiché comme prévu, et l’import le signale à vérifier. Mieux vaut venir pour rien que manquer un cours |
| Cours disparu de Pronote | Reste affiché : une absence ne prouve pas une annulation |
| Période lue | Cours de deux semaines avant à quatre semaines après |
| Actualisation | À la demande seulement, sans tâche de fond |
| Établissement | L’élève dit s’il s’agit du même : l’adresse n’est pas gardée en base. Un seul est connecté à la fois par profil |
| Déconnexion | Garder ou effacer les données importées. L’accord parental est à déclarer de nouveau |
| Sauvegarde | Correspondances comprises, accord et connexion exclus. Archives au schéma 21 |

## Choix provisoires du service et du compte (#43)

À confirmer. Contrat et exploitation dans [Service facultatif](serveur.md). Aucun service n’est ouvert.

| Sujet | Choix provisoire |
|---|---|
| Bibliothèques | `axum`, `tokio`, `sqlx` et `argon2`, sous licences permissives. Hébergeur et exploitant non choisis |
| Confirmation d’inscription | Par message, avec le mot de passe redemandé. Aucun envoi réel n’est branché : sans messagerie, l’inscription répond 503 |
| Adresse déjà inscrite | Même réponse qu’une adresse neuve. Le titulaire l’apprend par message |
| Adresses acceptées | Caractères ASCII seulement |
| Mot de passe | 12 à 128 caractères, sans signes imposés. Argon2id. Ni changement, ni oubli pour l’instant : **manque à combler avant ouverture** |
| Moins de 15 ans | Compte fermé. Aucun réglage ne permet de l’ouvrir tant que l’accord parental n’existe pas. Sans réponse, même règle |
| Session | Jeton d’accès de 15 minutes, renouvellement à usage unique, 90 jours sans usage. Une réponse perdue se redemande pendant 60 secondes |
| Jeton de renouvellement réutilisé | Session fermée : il en existe peut-être une copie |
| Essais de connexion | 10 par quart d’heure pour une adresse depuis un réseau, 50 par réseau, 100 par adresse. Un tiers obstiné peut donc retarder une nouvelle connexion, pas une session ouverte |
| Inscriptions | 5 par heure et par adresse, 20 par réseau. **Un collège entier derrière un seul réseau peut atteindre cette limite**. Un tiers obstiné peut retarder l’inscription d’une adresse |
| Six mois, douze mois | 180 et 365 jours |
| Preuve de l’accord après suppression du compte | 12 mois, sans adresse. Durée à fixer par un juriste |
| Journal technique | Dans la base, compté par heure et par route, avec l’identifiant aléatoire du compte. Effacé avec le compte |
| Restauration d’une sauvegarde | Toutes les sessions sont fermées, chacun se reconnecte |
| Rattachement d’un profil | N’envoie que son nom. Le reste attend la synchronisation (#44) et son propre accord. 20 profils par compte au plus |
| Détacher un profil | Efface sa copie du service, l’appareil garde la sienne |
| Suppression du compte | Immédiate, mot de passe redemandé, sans délai de remords |
| Accord de rattachement (cœur) | Un accord par profil et par compte. Profil modifié depuis l’aperçu : aperçu montré de nouveau. Un profil a un seul compte à la fois |
| Rattachement et sauvegarde | Absent de l’archive (schéma 19) : une copie restaurée n’est rattachée à aucun compte |

## Choix provisoires de la synchronisation, côté service (#44)

À confirmer. Contrat dans [Service facultatif](serveur.md#synchroniser-un-profil).

| Sujet | Choix provisoire |
|---|---|
| Accord | Un par profil et par usage, distinct du compte. Le retirer arrête tous les appareils du profil |
| Arrêt de la synchronisation des J | L’élève choisit de garder ou d’effacer la copie du service. Garder est réversible |
| Arrêt de la synchronisation des copies | Efface toujours les pièces du service, jamais celles des appareils |
| Chiffrement | Le service peut lire ce qu’il garde. Pas de chiffrement de bout en bout : à trancher avant une ouverture |
| Clés des envois | Gardées 90 jours, sans contenu |
| Tailles | 2 Mio par objet, 256 Mio par profil, 512 Mio par compte |
| Débit par compte | 300 demandes de synchronisation en cinq minutes et 512 Mio envoyés par heure, tous appareils confondus. Elles ne retardent pas le retrait d’un accord |
| Demandes simultanées | Deux à la fois par compte, huit en attente, cinq secondes au plus. Une file d’une place chacun pour le renouvellement, les retraits et les gestes à mot de passe. La synchronisation prend au plus la moitié des connexions à la base |
| Valeurs de ces limites | Provisoires et réglables par l’exploitant. À revoir avec des mesures réelles avant une ouverture |
| Export du compte | Les objets se lisent page par page, hors du fichier d’export |

## Choix provisoires de la synchronisation, sur l’appareil (#44)

À confirmer. Fonctionnement dans [Synchronisation](synchronisation.md).

| Sujet | Choix provisoire |
|---|---|
| Ce qui reste sur l’appareil | Établissement, enseignants, emploi du temps, rappels, documents de #28, brouillons de cours de #29 et de supports de #32, connexion à Pronote et correspondances de l’import |
| Matières et notes importées de Pronote | Elles partent comme celles que l’élève saisit, avec l’accord sur les J |
| Pronote connecté sur deux appareils | Une note déjà arrivée par la synchronisation est reconnue : même jour, même résultat et même coefficient. Changée depuis, à sept jours près dans la même matière : question. Plus loin, elle est ajoutée. **Importée des deux côtés avant tout échange, elle est en double** jusqu’à ce que l’élève en retire une |
| Matière créée par l’import sur deux appareils avant tout échange | Gardée deux fois, sous le même nom. Une note lue ensuite n’est comptée qu’une fois |
| Note importée retirée ou écartée sur un appareil | Elle ne revient pas si l’autre l’avait déjà reliée. Sinon le premier import de l’autre appareil l’ajoute : ces choix ne partent pas |
| Déconnexion de Pronote avec effacement | Les notes importées partent aussi des autres appareils, même encore connectés à Pronote, et leurs imports suivants ne les recréent pas |
| Accord sur les copies | Enregistré, mais aucun document ne part encore, même avec lui |
| Résultats différents | Le premier reçu par le service reste en vigueur jusqu’au choix. Les révisions continuent |
| Suites différentes | Choisir un résultat écarte aussi les séances faites après l’autre, dont le nombre est montré |
| Résultats identiques | Même jour, même palier et même score. Le même score un autre jour est un autre résultat |
| Choix opposés sur deux appareils | La question est posée de nouveau, même si chacun a fait d’autres séances. Un choix fait hors ligne sur un troisième appareil peut y répondre. À deux appareils, un cas rarissime reste possible après au moins quatre choix croisés, faits sans connaître ceux de l’autre : le dernier appareil à synchroniser l’emporte sans question, même si son choix est plus ancien |
| Date après le choix | Recalculée avec les révisions connues au moment du choix, sauf déplacement fait ensuite par l’élève |
| Question reposée sans nécessité | Un appareil très en retard peut faire reposer une question déjà tranchée. Aucun résultat n’est perdu |
| Même préparation acceptée hors ligne sur deux appareils | Gardée deux fois : l’élève en retire une |
| Profil ouvert depuis le compte | Il ne part que si l’élève l’a changé sur cet appareil. Un niveau vide n’en efface jamais un autre. S’il part avant celui de l’appareil d’origine, son nom et son fuseau l’emportent |
| Même champ changé des deux côtés | Le dernier appareil qui synchronise l’emporte |
| Même carte ou fiche réécrite des deux côtés | Les deux textes sont gardés, l’un dans une copie |
| Suppression contre modification | La suppression l’emporte |
| Matière ou cours créés deux fois hors ligne | Gardés tous les deux |
| J repris avant le choix | Le résultat choisi est gardé, l’ancien cycle reste fini, la date vient du cycle repris |
| Service vidé, puis rempli d’abord par un appareil en retard | Aucun résultat ni texte perdu. Un titre, une note ou une date de contrôle peut revenir à la valeur de cet appareil |
| Service plein | L’échange s’arrête sur un refus, après avoir lu et envoyé les suppressions. L’application peut le distinguer des autres refus |
| Limite d’usage atteinte | Aucune demande de synchronisation avant le délai donné par le service, une heure au plus, hors veille de l’appareil. Une nouvelle connexion l’oublie. Le délai n’est pas gardé après la fermeture de l’application : le service le redonne |
| Plus d’un an d’absence, et service vidé ou restauré entre-temps | Les objets disparus sont renvoyés sans question : rien ne dit plus qu’ils avaient été supprimés |
| Plus d’un an d’absence | L’élève garde ou retire les objets disparus du service |
| Copie restaurée à côté du profil synchronisé | Reste à part, sans compte. Un appareil qui a déjà une copie du profil venue d’une archive refuse de recevoir ce profil |
| Objet de plus de 2 Mio | Reste sur l’appareil, compté dans l’attente. Une fiche trop longue part sans ses plus anciennes rédactions, gardées sur l’appareil qui les a |
| Sauvegarde | Les résultats à départager et les liens entre les cycles d’une même cible y sont (schéma 23), pas le journal ni les accords |

## Choix provisoires des documents et de l’extraction (#28)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Documents privés](documents.md). Aucun fournisseur n’est choisi, aucun écran n’existe.

| Sujet | Choix provisoire |
|---|---|
| Fournisseur | **À confirmer.** Aucun : ni nom, ni clé, ni appel réseau. Seul un faux sert aux tests |
| Coûts | **À confirmer.** Inconnus sans fournisseur. Aucun plafond d’envois n’existe encore : à fixer avant d’en brancher un |
| Limites d’un document | **À confirmer.** 10 pages, 50 masques par page, titre de 200 caractères. Une page suit les bornes des images de fiche : 700 Kio, 4 096 pixels de côté. Nombre de documents non borné |
| Limites d’un texte | **À confirmer.** 200 Kio et 2 000 passages lus, plus un passage illisible par page restée muette : 2 010 au plus. Une réponse plus longue est refusée en entier |
| Conservation locale | **À confirmer.** Documents, textes et traces de l’accord jusqu’à la suppression du document. Aucune purge automatique |
| Conservation chez le fournisseur | **À confirmer** par contrat. Effacement demandé dès la réponse enregistrée, redemandé chaque heure tant que Memora tourne, abandonné après 30 jours |
| Durée d’une tâche | **À confirmer.** 24 heures après l’accord, puis abandon. Attente entre deux essais de 15 secondes à une heure |
| Formats | PNG et JPEG. Pas de PDF ni de HEIC : le client convertit |
| Copie envoyée | JPEG, masques noirs. Réduite si elle dépasse 700 Kio. L’original n’est jamais envoyé, et n’est pas masqué sur l’appareil |
| Âge | 15 ans ou plus, déclarés. Sinon, ou sans réponse, l’analyse reste fermée |
| Accord | Un par envoi, valable pour les seules images et le seul fournisseur montrés. Changer une page, l’ordre ou une zone l’annule. Changer le titre, non : il ne part pas |
| Envoi interrompu | Le fournisseur est interrogé d’abord. S’il ne sait pas, aucun renvoi sans l’élève |
| Horloge corrigée après un envoi interrompu | Une tâche envoyée avec une horloge en avance reste en cours jusqu’à cette date. L’élève peut l’annuler |
| Zones d’une page abîmées | La page ne part plus. Une sauvegarde avec les documents est refusée tant que l’élève n’a pas refait ces zones ou supprimé la page. Le message ne nomme pas encore le document |
| Texte lu et texte de l’élève | Gardés séparément. Rien ne vérifie un texte à la place de l’élève |
| Masque ajouté après une lecture | Le texte déjà lu reste, signalé comme dépassé. Il peut donc contenir ce que le masque cache |
| Rattachement | Au profil. Une copie corrigée se rattache aussi à une évaluation (#30) |
| Nouvelle dépendance du cœur | `image`, licence MIT ou Apache 2.0, déjà utilisée par le client dans la même version |

## Choix provisoires de la livraison ordinateur (#56)

Tous **à confirmer**. Voir [livraison](livraison.md).

| Sujet | Choix |
|---|---|
| Identifiant | `io.github.phillipepoutou.memora`, difficile à changer après diffusion |
| Éditeur affiché | « Projet Memora », avec une adresse fictive dans le `.deb` |
| Formats | `.dmg` universel, installateur Inno Setup pour le compte courant, `.deb`. Ni AppImage, ni paquet Windows ou Linux ARM |
| Données | La désinstallation les garde |
| Signature | Aucune tant qu’aucun certificat n’existe. Rien n’est diffusé aux élèves dans cet état |
| Licence de Memora | Toujours ouverte, à trancher avant diffusion |

## Choix provisoires de la photo du cahier (#29)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Documents privés](documents.md#brouillon-de-cours-29). Aucun écran n’existe.

| Sujet | Choix provisoire |
|---|---|
| Découpage du texte | **À confirmer.** Règles fixes sur l’appareil, à partir de la transcription. Aucune demande de résumé à un fournisseur. Un texte sans titre ni puces donne un brouillon à compléter |
| Résumé | **À confirmer.** Description du cours, 500 caractères au plus |
| Bornes proposées | **À confirmer.** 30 notions, titres de 200 caractères. Elles ne limitent pas les corrections de l’élève |
| Date du J0 | **À confirmer.** Le jour où le brouillon est proposé, modifiable |
| Matière | Jamais créée par le brouillon : l’élève choisit ou en crée une |
| Doublon | **À confirmer.** Même titre affiché dans la matière, quelle que soit la date : à confirmer. Une deuxième leçon sans titre propre dans un même chapitre le demande donc aussi |
| Brouillons | Un par document. Non accepté, effacé après 30 jours sans changement. **À confirmer** : accepté, gardé avec le document et non abandonnable, pour qu’il ne crée pas un second cours. Une photo ne donne donc qu’un cours |
| Pages ou texte changés | Le brouillon se relit et s’enregistre avant d’être accepté. Une page retirée l’efface, corrections comprises |
| Texte coupé | **À confirmer.** Ce qui dépasse les bornes proposées est laissé de côté sans le signaler |
| Sauvegarde | Les brouillons restent sur l’appareil, hors des archives |

## Choix provisoires de l’analyse de copie (#30)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Documents privés](documents.md#copie-corrigée-30). Aucun écran ni fournisseur n’existe.

| Sujet | Choix provisoire |
|---|---|
| Ce qui part à l’analyse | **À confirmer.** Le texte relu par l’élève et les titres des notions de l’évaluation. Ni image, ni barème, ni note reçue, ni auto-évaluation |
| Relecture | L’analyse d’une copie exige le texte relu par l’élève. Le brouillon de cours (#29), non |
| Note d’une question | **À confirmer.** Certaine si l’élève la confirme, ou si la lecture est sûre et que la copie porte « points/barème » (ou « points sur barème »), autant de fois que de questions qui s’en réclament. Sinon « à vérifier ». Limite : si l’analyse prête la note d’une question à une autre et oublie la première, ou si elle prend pour une note une fraction (« 3/4 ») ou une date courte (« 5/10 ») de la copie, rien ne le montre |
| Note de l’évaluation | Jamais écrite ni proposée à partir de la copie : l’élève la saisit |
| Écart | **À confirmer.** 30 points de pourcentage, seuil compris, sur au moins 2 questions comparables |
| Auto-évaluation comparée | **À confirmer.** La dernière avant le jour du contrôle, 30 jours au plus, J0 exclu |
| Questions comparées | Justes, ou perdues par défaut de mémoire. Méthode, étourderie et cause inconnue sont laissées de côté. Une question à cheval sur un autre cours aussi |
| Adaptation proposée | **À confirmer.** Avancer le prochain J au premier jour libre dès demain. Ni palier, ni seuil, ni notion difficile changés. Rien pour un J fini |
| Réponse | **À confirmer.** Définitive pour un cycle, dès qu’elle vient de cette copie **ou** d’une autre copie de la même évaluation. Une réponse donnée sur une évaluation rattachée par erreur vaut donc aussi après correction. Un cycle supprimé emporte la réponse. Réuni à un autre par la synchronisation, il la laisse à celui qui reste, une avance l’emportant sur un refus. Limites : la réunion peut garder l’ancienne date, sans que l’avance soit reproposée ; et si le service, plein, n’a reçu que la suppression, la réponse est perdue et la proposition peut revenir. Un J avancé s’annule comme un déplacement, sans être reproposé |
| Limites | **À confirmer.** 60 questions, 200 Kio de texte |
| Conservation | Jusqu’au détachement, ou à la suppression du document ou de l’évaluation. Les réponses partent avec le document : la même photo importée de nouveau peut donc refaire une proposition déjà tranchée. Les garder laisserait une trace d’un document supprimé. Aucune purge automatique |
| Sauvegarde et synchronisation | **À confirmer.** Rien n’en part, ni dans l’archive (schéma 24, sans table de plus que le 23) ni vers le service, même si l’élève active les copies : rattachement, texte relu, analyse, questions et réponses restent sur l’appareil. Seul un J avancé se synchronise, comme tout déplacement. Deux appareils peuvent donc proposer chacun une avance pour la même évaluation. Dans l’archive, le texte relu suit le document, seulement si l’élève choisit d’emporter ses documents. Un profil restauré doit rattacher ses copies de nouveau, et une proposition déjà acceptée peut y revenir |
| Information avant envoi | Version 2, le contenu envoyé ayant changé : une activation plus ancienne est à redonner |

## Choix provisoires des sujets blancs (#31)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Documents privés](documents.md#sujet-blanc-31). Aucun écran ni fournisseur n’existe.

| Sujet | Choix provisoire |
|---|---|
| Lecture du format | **À confirmer.** Règles fixes sur l’appareil, sans rien envoyer. Un type, un nombre ou une durée qui ne se reconnaît pas manque, sans être deviné. Une durée ne se lit qu’avant la première question. Le nombre de questions manque si la numérotation a un trou ou deux niveaux (« 1.1. »), si une liste numérotée suit une ligne finie par « : » dans un exercice, si une ligne a l’air d’un titre sans numéro, si un exercice n’est peut-être pas compté, ou si les exercices sont au choix ou facultatifs. Un bonus annoncé comme tel n’est pas compté. Les points écrits servent à repérer un exercice sans numéro, jamais à donner un total |
| Total d’un exemple (#49) | **Règle provisoire, à confirmer.** Aucun total n’est lu dans le texte d’un exemple, même « Note : …/20 ». Il vient du barème de l’évaluation, si l’exemple est une copie corrigée. Sinon, de ce que dit l’élève. Sinon, 20 points, dits supposés et signalés sur le sujet imprimé. Raison : plusieurs relectures de suite ont trouvé des totaux faux dits observés (points de présentation en lettres, « 2 exercices sur 3 », en-tête d’une seule partie). **Prix** : un total écrit en clair n’est plus repris. Avec des sujets sans copie corrigée, l’élève doit le donner, sinon un contrôle sur 10 ou sur 40 est préparé sur 20 |
| Totaux lus avant cette règle | Un format se recalcule à chaque lecture : aucun ancien total n’y reste. Un sujet blanc déjà préparé ou composé ne change pas : il garde son total et l’origine notée ce jour-là, même observée dans un texte. Il ne sert à aucun nouveau format. Les archives, 25 et 26 comprises, ne contiennent ni format ni sujet blanc |
| Limites connues de la lecture | Nombre absent à tort : rubriques sans numéro (« Vocabulaire », « Géographie »), titre ou ligne courte sans point final au milieu d’un exercice, énoncé sans numéro qui parle de points, « Répondre aux questions : » avant « 1. » dans un exercice. Nombre peut-être faux : liste numérotée dans un exercice, un protocole par exemple, sans « : » juste avant ; premier exercice sans numéro ni points, pris pour le titre du contrôle ; exercice sans numéro ni points dont le titre est une phrase ; choix entre exercices écrit d’une façon non reconnue, « Traiter 2 exercices sur 3 » par exemple |
| Origine d’une valeur | Observée, dite par l’élève ou supposée. L’observation l’emporte, puis ce que dit l’élève |
| Exemples en désaccord | **À confirmer.** La valeur la plus fréquente. À égalité, celle de l’exemple choisi en dernier. Tous les types vus sont gardés |
| Format générique | **À confirmer.** Questions de cours et exercices, 6 questions, 20 points, durée inconnue. Signalé sur le sujet imprimé |
| Questions sur le professeur | Types, nombre de questions, total et durée. Aucun texte libre, pour qu’aucun nom n’y entre |
| Exemples | **À confirmer.** 10 par matière, enseignant et année (#49). Un document sert à une seule matière |
| Réglages | Difficulté (plus facile, pareille, plus difficile), et nombre de questions (1 à 30) ou densité (un quart de moins, pareil, un quart de plus) |
| Ce qui part pour composer | **À confirmer.** Le texte relu des exemples choisis, en entier, les noms de la matière et des chapitres, les titres des notions et la consigne. La classe de l’élève ne part pas : sans exemple, le fournisseur ne la connaît donc pas. Une copie corrigée choisie comme exemple part donc avec les réponses et notes qu’elle porte |
| Sujet qui ne passe pas les contrôles | **À confirmer.** Refusé en entier, sans correction automatique du barème. Recommencer demande un nouvel accord |
| Originalité | **À confirmer.** Refus si la moitié des suites de 6 mots d’un énoncé vient d’un exemple. Un énoncé reformulé, ou de moins de 6 mots, passe. Deux questions identiques à la lettre sont refusées |
| Solution dans l’énoncé | Réponse ou explication de 4 mots ou plus, « Réponse : … », « (correct) », coche, choix seul en gras. Une fuite reformulée, plus courte et sans annonce, ou entre guillemets, n’est pas vue : à garantir aussi par le fournisseur |
| Sujet composé | Ne se modifie pas. L’élève peut le supprimer et en préparer un autre |
| PDF | Écrit par le cœur, sans nouvelle dépendance. Polices Helvetica et Symbol, non jointes : l’appareil ou l’imprimante fournit les siennes. **À confirmer** : un sujet avec du russe, du grec accentué, de l’arabe, « ∥ » ou une flèche de vecteur est refusé dès sa réception |
| Espaces de réponse | **À confirmer.** Lignes de 8 mm, selon le type et les points. Essai sur papier à faire |
| Note indicative | Aucun total tant qu’une question reste à vérifier. Jamais dans les évaluations, les moyennes ni les J |
| Exemple retiré ou supprimé | Il ne part plus, même d’un sujet préparé avant : en préparer un autre. Le sujet déjà composé reste, avec la fréquence observée ce jour-là |
| Sauvegarde et synchronisation | **À confirmer.** Rien n’en part, comme pour les copies (#30) : ni dans l’archive (schéma 25, sans table de plus que le 23), ni vers le service (#44). Un sujet blanc se perd avec l’appareil. Raison : il cite ses exemples, qui n’ont pas de transfert non plus |
| Information avant envoi | Version 3, le contenu envoyé ayant changé : une activation plus ancienne est à redonner |

## Choix provisoires des supports assistés (#32)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Documents privés](documents.md#supports-assistés-32). Aucun écran ni fournisseur n’existe.

| Sujet | Choix provisoire |
|---|---|
| Sources | **À confirmer.** Un brouillon porte sur un seul cours : son résumé, et les documents que l’élève désigne. Un document n’est pas relié à un cours, donc rien ne vérifie qu’il en parle |
| Texte d’un document | Relu par l’élève, comme pour une copie. Une transcription à vérifier est refusée |
| Ce qui part à l’analyse | **À confirmer.** Les passages choisis, les titres des notions choisies et les formats. Ni matière, ni chapitre, ni titre du cours |
| Information avant envoi | Version 4, le contenu envoyé ayant changé : une activation plus ancienne est à redonner |
| Extrait | **À confirmer.** Chaque suggestion cite son passage mot pour mot, aux espaces près, sur 12 caractères au moins ou en entier. Sinon elle est écartée. Rien ne vérifie que la réponse d’une carte est juste : l’élève relit |
| Doublon | **À confirmer.** Dans la même matière : même recto, même texte avec les mêmes trous, ou même titre de fiche, sans tenir compte de la casse ni des espaces. Deux cartes au même recto et au verso différent sont donc des doublons. Une carte et un texte à trous ne se comparent pas |
| Limites | **À confirmer.** 50 passages et 200 Kio par sélection, 30 suggestions par brouillon. Le surplus est écarté et signalé |
| Suggestions écartées | Gardées avec leur raison et un titre court, jusqu’à la réponse suivante. Leur contenu ne l’est pas |
| Suggestion corrigée ou retirée | **À confirmer.** Une nouvelle analyse du même brouillon peut reproposer l’original |
| Images | Aucune dans une suggestion de fiche. L’élève en ajoute une fois la fiche créée |
| Source réécrite | **À confirmer.** Les suggestions déjà reçues restent valables, une fois le changement montré à l’élève |
| Lien avec l’extrait | **À confirmer.** Il vit dans le brouillon. Le support créé est relié à sa notion, ou au cours, mais ne garde pas l’extrait |
| Conservation | 30 jours après le dernier changement, validé ou non. Les supports créés restent |
| Sauvegarde et synchronisation | **À confirmer.** Les brouillons restent sur l’appareil : ni dans l’archive (schéma 26, sans table de plus que le 23), ni vers le service (#44). Les supports validés partent, comme ceux saisis à la main. Un brouillon commencé sur un appareil ne se retrouve donc pas sur un autre |

## Choix provisoires de l’affinage des sujets blancs (#49)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Documents privés](documents.md#affiner-le-format-49). Aucun écran n’existe.

| Sujet | Choix provisoire |
|---|---|
| Profil de format | Un par élève, matière, enseignant et année. Recalculé des exemples à chaque lecture, jamais enregistré : un exemple retiré n’y laisse rien |
| Année scolaire | **À confirmer.** Du 1er août au 31 juillet, dans le fuseau du profil |
| Rangement d’un exemple | **À confirmer.** L’enseignant de la matière et l’année au moment du choix. Une copie corrigée suit l’enseignant et la date de son évaluation, même modifiés ensuite |
| Changement d’enseignant | **À confirmer.** Même nom sans tenir compte des accents, majuscules et signes. Tout autre nom, y compris renseigné pour la première fois ou corrigé d’une faute, ouvre un profil vide. Les anciens exemples restent, signalés à part. Les choisir de nouveau les range sous le nom actuel. Les indications sur le professeur sont à redonner |
| Nouvelle copie réelle | **À confirmer.** Elle n’entre dans le profil que si l’élève la choisit, car son texte partirait ensuite à la composition. Le nombre de questions vient de sa correction une fois validée, sinon de son texte |
| Copie validée | **À confirmer.** L’élève a enregistré les questions, à jour, et aucune lecture n’y reste douteuse |
| Comparaison | **À confirmer.** Avec le dernier sujet blanc composé pour la même matière, le même enseignant et la même année, même postérieur au contrôle. Calculée à la demande, jamais enregistrée. Elle ne change aucun réglage |
| Difficulté observée | **À confirmer.** Part des points obtenus par l’élève, sur la copie et sur le sujet blanc rempli. Absente tant qu’un total reste à vérifier. C’est la réussite d’un seul élève, pas la difficulté pour la classe |
| Sujets de Memora | Jamais dans le profil. Reconnus à leur rattachement, même défait, à la phrase imprimée, ou à la moitié de leurs énoncés. **À confirmer** : une vraie copie rattachée par erreur à un sujet blanc doit être importée de nouveau pour servir d’exemple. Limite : une photo jamais rattachée, sans cette phrase et dont les énoncés sont courts, réécrits ou mal lus, ne se reconnaît pas |
| Données d’avant | Rangées sous l’enseignant de la matière et l’année en cours. Un sujet blanc plus ancien n’a pas ce rangement : il ne sert pas aux comparaisons |
| Sauvegarde et synchronisation (#44) | **À confirmer.** N’y entrent pas : exemples, enseignant et année de leur rangement, indications, sujets de Memora reconnus, comparaisons. L’archive passe au schéma 27 sans table ni colonne de plus. Y entrent, comme avant : les matières et les évaluations, avec le nom de l’enseignant, et les documents dans une sauvegarde qui les demande. Un profil restauré repart donc du format générique, et ne sait plus qu’une photo venait d’un sujet blanc, sauf à la phrase imprimée |

## Choix provisoires de la suppression d’un profil (#130)

**À confirmer.** Options prudentes et réversibles. Fonctionnement dans [Supprimer un profil](suppression-profil.md). Aucun écran n’existe.

| Sujet | Choix provisoire |
|---|---|
| Portée | L’appareil seulement. Aucune corbeille ni annulation : la sauvegarde proposée avant est le seul retour |
| Accord | Donné sur un aperçu. Si le nom, les quantités ou le rattachement ont changé depuis, rien n’est supprimé. Un texte modifié sans changer les quantités ne se voit pas |
| Copie en ligne | **À confirmer.** Elle reste, et l’aperçu le dit. L’effacer est une demande à part. Aucune trace du profil en ligne n’est gardée sur l’appareil |
| Retrait d’accord pas encore reçu par le service | **À confirmer.** Signalé dans l’aperçu, puis abandonné si l’élève supprime quand même. Le garder demanderait de conserver le rattachement d’un profil supprimé |
| Effacements dus à un fournisseur d’analyse | Gardés sans le profil, 30 jours au plus comme les autres |
| Profil actif supprimé | Aucun autre ne s’ouvre seul |
| Attente demandée par Pronote | **À confirmer.** Elle part avec le profil qui l’a reçue |
| Fichier de la base | Réécrit en entier après chaque suppression. Disque plein ou base occupée : repris au lancement suivant |
| Coffre du système indisponible | **À confirmer.** Le profil est supprimé quand même, et son secret effacé dès que possible |
| Sauvegarde | L’archive passe au schéma 28, sans table ni colonne de plus. Les restes à effacer n’y entrent pas |

## Date d’un cours corrigée (#131)

Demandé : tant qu’aucune séance n’est validée, corriger la date d’un cours recale son J0 ; ensuite, ni le cycle ni l’historique ne changent. Le reste est **à confirmer**.

| Sujet | Choix provisoire |
|---|---|
| Cycles recalés | Ceux du cours et de ses notions, encore ouverts, dont le J0 était l’ancienne date du cours. Un J0 donné à un autre jour reste |
| Chapitre | Son cycle ne bouge pas : il n’est pas rattaché à un seul cours |
| Séance validée | Jugée par cible : un cycle de notion sans séance suit, même si celui du cours en a. Un cycle repris après un cycle qui en a ne bouge pas |
| J0 déplacé par l’élève (#18) | La date choisie est gardée si elle ne précède pas le nouveau J0, sinon retirée |
| J0 déplacé par une redistribution (#17) | Retiré : il partait de la date erronée. Une nouvelle proposition reste possible |
| Séance commencée | Gardée avec son score et ses cases. Elle ne se valide pas avant le nouveau J0 |
| Remettre l’ancienne date | Recale de la même façon. Ne sont pas rendus : un J0 de notion donné exprès à la date saisie entre-temps (il suit alors le cours), une date choisie qui précédait cette date, et une redistribution retirée, qui peut être proposée de nouveau |
| Deux appareils (#44) | Comme sur un seul : la date choisie ailleurs reste si elle ne précède pas le nouveau J0, une annulation faite ailleurs vaut, la séance ouverte suit (la plus avancée des deux). Un résultat validé ailleurs l’emporte : son J0 reste, même si la date du cours a changé. Date corrigée sur les deux appareils : celui qui synchronise garde sa suite, et perd le choix ou la séance ouverte de l’autre |
| Cycle ouvert ailleurs, pas encore synchronisé | Il garde son J0. Ouvert pour la même cible qu’un cycle corrigé, il peut le remplacer à leur réunion, et avec lui l’ancien J0 |
| Cours corrigés avant ce changement | Pas réparés d’office : avancer le J (#18) reste possible |
