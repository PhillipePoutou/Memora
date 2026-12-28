# Client ordinateur

Client GPUI pour Windows, macOS et Linux, dans le crate `desktop`. Il couvre le parcours d’un J : ouvrir un profil, ajouter une matière, saisir un cours avec son J0, voir les J en retard, du jour et à venir, faire une séance, puis retrouver la prochaine échéance. Il montre aussi le planning et l’emploi du temps, propose les cours du jour, en saisit plusieurs à la fois, saisit les contrôles, leurs notes et leurs préparations, ouvre les J finis et les réactive, montre la moyenne générale et l’historique par matière, déplace un J, règle les plafonds et propose d’alléger un jour trop chargé. Il saisit les flashcards, les textes à trous et les fiches en blocs, les rouvre depuis leur bibliothèque ou depuis une séance, et exporte, importe et imprime les fiches. Il enregistre le profil dans un fichier et en restaure un. Il choisit le pictogramme de chaque matière et règle les rappels, qui ne sont pas encore envoyés. Il règle enfin le thème, la taille des bulles, les animations, la mascotte et le zoom.

| Écran | Contenu |
|---|---|
| Aujourd’hui | « Commencer » ouvre le premier J prioritaire. Les J d’un même chapitre partagent une bulle et une séance avec un score par J. La progression sous le cerveau ouvre les validations du jour en lecture seule. La page affiche aussi les séances du jour, les J sans place, les préparations et les dix prochaines échéances. |
| Agenda | Cours maintenus et évaluations de la semaine du profil actif, en lecture seule |
| Planning | Semaine ou mois : graphique de charge, puis chaque jour en toutes lettres. Si aujourd’hui ou l’un des six jours suivants est trop chargé, répartition proposée, à accepter ou refuser en entier, et J sans place à trancher. Chaque J peut être déplacé, après l’aperçu des conflits, et le déplacement annulé |
| Évaluations | Contrôles à venir et passés : saisie, modification, annulation, enseignant, barème, coefficient, note, absence ou rendu sans note. Préparations proposées, acceptées en bloc, puis marquées faites |
| Emploi du temps | Cours du jour ou de la semaine, semaines A et B, à part des J. Créneaux, annulation, déplacement et retrait d’un cours. Contrôles du jour, avec leur détail |
| J finis | Dossier filtré par année, matière et chapitre, lecture seule des essais et des cases. Réactivation en entretien après un aperçu et un accord. Anciens cours proposés les jours légers, ou pendant des vacances déclarées à la demande |
| Statistiques | Moyenne générale et par matière sur 1 mois, 3 mois ou 1 an glissants, courbe et valeurs écrites, règles de calcul. À part, historique des J d’une matière ou d’un chapitre |
| Flashcards, Fiches mémo | Un écran pour chaque bibliothèque, filtrée par matière, chapitre, cours ou notion et paquet. Carte retournée à la demande, texte à trous, fiche mise en forme. Saisie et correction des cartes et des fiches, images, export, import et impression d’une fiche, liaisons aux cours |
| Nouveau J | Matière et chapitre suffisent. Date proposée, titre, description, notions et date « à savoir pour le ». Cours du jour proposés d’après l’emploi du temps. Plusieurs cours à la fois, confirmés ligne par ligne |
| Matières | Celles du profil, celles proposées pour le niveau, saisie libre avec couleur. Pictogramme de chacune, choisi avec un aperçu, repris dans Aujourd’hui, Planning et Statistiques |
| Plafonds | Nombre de J et de préparations au plus, du lundi au dimanche. Vide : sans limite. 0 : jour indisponible. L’effet s’affiche avant d’enregistrer |
| Rappels | Par type : activé ou non, et une heure. Les rappels partent quand Memora est ouverte ; l’écran le dit, avec ce que le système permet. Sur macOS la notification porte le nom « Éditeur de script » ; sur Windows « Memora » après installation, « Windows PowerShell » depuis les sources |
| Sons | Sons facultatifs, coupés au départ : activer, volume, aperçu de la validation d’un J et de la fin de journée |
| Sauvegarde | Enregistrer le profil dans un fichier, avec ou sans les images, après un avertissement. Restaurer : contenu et doublons montrés avant toute écriture. Seul écran, avec Profils, ouvert sans profil |
| Profils, Affichage | Profil ouvert, création, changement, thème, taille, animations, mascotte montrée ou masquée, zoom |

Pas encore là : cerveau 3D (#52) et célébration du jour (#53), courbe et simulation d’un J, déplacement par glisser-déposer, congés datés, moyenne fournie par Pronote, rappels application fermée, suppression des cartes et des fiches, renommage des paquets. D’une matière enregistrée, seul le pictogramme se change à l’écran ; un cours ne s’y corrige pas encore.

## Navigation

Un menu vertical, avec le logo, la bascule du thème et une icône en couleur par rubrique. Une rubrique à plusieurs écrans les montre en onglets, en haut de la page.

| Groupe | Rubrique | Écrans |
|---|---|---|
| Réviser | Aujourd’hui, Planning, J finis, Statistiques | Un chacune |
| Cours | Mes cours | Matières, Nouveau J |
| Cours | Emploi du temps, Agenda, Évaluations | Un chacune |
| Mémoriser | Flashcards, Fiches mémo | Un chacune |
| En bas | Réglages | Affichage, Profils, Plafonds, Rappels, Sons, Sauvegarde |

Écho ouvre une aide clavier en bas à droite. Dans une petite fenêtre, le menu passe au-dessus de la page, icônes et noms gardés, et Écho suit le contenu.

Sur l’accueil, le dessin neuronal statique laisse sa place à la future scène interactive (#52). « À retenir aujourd’hui » affiche les séances maintenues, même sans révision. La saisie des indications reste à intégrer (#136), tout comme l’annulation d’une validation (#8).

Rendu GPUI Windows avec le profil fictif de la galerie en [thème sombre](captures/accueil-sombre.png) et en [thème clair](captures/accueil-clair.png).

## Lancer

```sh
cargo run -p memora-desktop
```

Pour un essai, choisir un dossier à part avec `MEMORA_DATA_DIR=/chemin/du/dossier`. Sans cette variable, la base `memora.sqlite3` se trouve ici :

| OS | Dossier |
|---|---|
| macOS | `~/Library/Application Support/Memora` |
| Windows | `%LOCALAPPDATA%\Memora` |
| Linux | `$XDG_DATA_HOME/memora`, sinon `~/.local/share/memora` |

Sur macOS et Linux, le dossier est créé en 0700 et la base reste en 0600. Un dossier existant garde ses droits. Sous Windows, la protection est celle du dossier de l’utilisateur : un autre emplacement choisi avec `MEMORA_DATA_DIR` n’est pas protégé. La base n’est pas chiffrée, et les sauvegardes du système comme Time Machine la copient. L’élève n’en est pas encore informé dans l’application.

Au clavier : Tab et Maj+Tab pour se déplacer, Espace ou Entrée pour choisir, Entrée pour valider le formulaire. Sur le score, flèches pour changer de 1 %, Maj + flèche ou Page haut et bas pour 10 %, Début et Fin pour 0 et 100 %. Page haut et bas font défiler l’écran, sauf sur le score. Après un changement d’écran, Tab part du contenu, en commençant par les onglets de la rubrique s’il y en a, Maj+Tab revient au menu. Avec Cmd sur macOS et Ctrl ailleurs : 1 à 9 pour changer d’écran (les écrans au-delà du neuvième, dont Sauvegarde, n’ont pas de chiffre). Leur ordre est celui des écrans, pas celui du menu : Aujourd’hui, Planning, Évaluations, Emploi du temps, Nouveau J, Matières, Plafonds, J finis, Statistiques. Même touche avec `+`, `-` et 0 pour le zoom, Q ou W pour quitter.

## Organisation

| Fichier | Rôle |
|---|---|
| `paths.rs`, `session.rs`, `session/` | Dossier de données et appels aux cas d’usage, sans dépendance à GPUI |
| `state/desk.rs` | Sauvegarde ou restauration en cours et son résultat, gardés quel que soit l’écran affiché |
| `files.rs`, `pictures.rs` | Fichiers choisis par l’élève, page à imprimer et réduction des images. Appelés hors du fil d’affichage, sans dépendance à GPUI. Avec les deux précédents, seuls à toucher le disque |
| `state.rs` | État partagé par les écrans : session, dernier message, écran demandé, zoom. Sa `revision` augmente quand les données ont pu changer, et chaque écran relit alors les siennes |
| `window.rs` | Fenêtre, menus, raccourcis, navigation |
| `screens/` | Un fichier par écran. `review.rs`, la séance, s’affiche dans Aujourd’hui, `history.rs`, l’historique, dans Statistiques, `redistribution.rs`, la proposition, et `reschedule.rs`, le déplacement d’un J, dans Planning, et `preparations.rs`, la proposition de préparations, dans Évaluations |
| `screens/batch.rs`, `screens/timetable_forms.rs` | La saisie groupée, dans Nouveau J, et les formulaires de l’emploi du temps |
| `screens/card.rs` | Lecture d’une carte ou d’une fiche, dans les deux bibliothèques et dans la séance |
| `screens/sheet_view.rs`, `screens/sheet_form.rs` | Affichage des blocs d’une fiche, et son éditeur |
| `screens/scene.rs` | Dessin d’Aujourd’hui : liaisons, disque, anneau, bulles et arrivée d’un J terminé |
| `motion.rs` | Réglage système de réduction des animations |
| `audio.rs`, `audio/synth.rs` | Sons facultatifs : sortie derrière l’interface `Output`, clés d’événement, et sons calculés sans fichier audio. Les tests ne posent aucune sortie, ou une qui note sans jouer |
| `ui/` | Couleurs et contrôles accessibles communs, dont le champ de texte, d’une ou plusieurs lignes, et le curseur |
| `ui/drawing.rs` | Icônes de rubriques et logo, calculés à la taille exacte de l’écran |
| `ui/mascot.rs` | La mascotte : dessins d’`assets/mascotte`, mouvement et description. Un écran la demande à `AppState::mascot`, qui rend `None` si elle est masquée. L’état à montrer vient de `domain::mascot`, dans le cœur |
| `ui/palette.rs` | Couleurs des deux thèmes. Un texte ou une icône se pose sur l’un des quatre fonds, et les tests calculent chaque contraste |
| `tests/gallery.rs` | Écrans rendus en images, à la demande, sur macOS |
| `tests.rs` | Parcours au clavier sur une vraie base, l’écran étant lu par son arbre d’accessibilité |
| `orbit.rs` | Emplacements des bulles. Leur nombre vient de `visible_capacity`, dans le cœur. `stage` est commun à Aujourd’hui et à l’aperçu |

Ajouter un écran : créer son fichier dans `screens/` avec une constante `SECTION`, une ligne dans chacune des deux listes de `screens/mod.rs`, puis son identifiant dans une rubrique de `TOPICS`, qui fixe sa place dans le menu. Le champ `order` ne sert qu’aux raccourcis à chiffre. Le premier écran s’ouvre au lancement, ou Profils si aucun profil n’est ouvert. Les écrans sont reconstruits à chaque changement de profil : rien de ce qu’affichait l’un ne passe à l’autre.

Pour voir les écrans sans ouvrir de fenêtre, avec un profil fictif, sur macOS. `MEMORA_ECRANS` ne garde que les noms qui contiennent l’un de ces mots, séparés par des virgules :

```sh
MEMORA_IMAGES=/un/dossier MEMORA_ECRANS=grand,petit cargo test -p memora-desktop galerie -- --ignored
```

Le jour courant est relu à chaque changement d’écran, à chaque action et au retour dans la fenêtre. Une fenêtre laissée active à minuit garde la liste de la veille jusque-là. Dans une petite fenêtre, un long message défile à la souris.

Les accès à la base se font dans le fil de l’interface, sauf la sauvegarde et la restauration, qui ont leur propre connexion. Ils sont brefs, mais une base verrouillée par une autre instance peut figer la fenêtre jusqu’à cinq secondes.

## Dépendances

`gpui` et `gpui_platform` 0.3.0, licence Apache-2.0, depuis crates.io. Aucune dépendance n’impose la GPL. Des composants sous MPL-2.0, sans modification de notre part, un seul est compilé dans l’exécutable : `option-ext` (macOS et Linux). Les sons (#37) passent par `rodio` 0.23 (MIT ou Apache-2.0), avec la seule fonction `playback` : aucun décodeur ni enregistrement. Il s’appuie sur `cpal` (Apache-2.0), qui parle à CoreAudio, WASAPI ou ALSA. Le champ de texte adapte un exemple de GPUI : sa licence est dans `desktop/licenses`. Les [paquets](livraison.md) joignent les licences des dépendances.

| OS | Pour compiler |
|---|---|
| macOS | Xcode complet, avec la chaîne Metal |
| Windows | Outils C++ MSVC et SDK Windows, dont `fxc.exe` en mode `release` |
| Linux | `pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libasound2-dev` sous Debian et Ubuntu, et un pilote Vulkan ou OpenGL à l’exécution |

## Limites par OS

| OS | Limites connues | Vérifié |
|---|---|---|
| macOS | [Paquet](livraison.md) préparé, jamais fabriqué faute de runner. Version minimale de macOS non établie par GPUI | Tests et lancement sur Apple Silicon |
| Windows | Direct3D 11 obligatoire. Le manifeste Common Controls v6, fourni par GPUI, est indispensable : sans lui l’exécutable échoue sur `TaskDialogIndirect`. [Installateur](livraison.md) non signé. Un échec au démarrage, par exemple sans Direct3D 11, reste muet en mode `release` | Tests et démarrage de l’exécutable en CI, sans ouvrir de fenêtre. Mode `release` non essayé |
| Linux | Wayland choisi dès que `WAYLAND_DISPLAY` est défini, sinon X11, sans repli de l’un vers l’autre. Sélecteur de fichiers dépendant de `xdg-desktop-portal`. Sur un support aux droits figés, comme une clé FAT ou certains partages réseau, la base peut être refusée | Tests et démarrage de l’exécutable en CI, sans ouvrir de fenêtre |

Le menu de l’application n’existe que sur macOS. Ailleurs, les raccourcis et les écrans suffisent.

### Sons et mode silencieux

Memora joue sur la sortie audio par défaut, et sur elle seule, comme un lecteur de musique. Le volume et la coupure du système s’appliquent donc. Les modes « Ne pas déranger » ou « Concentration » ne sont pas consultés : ils concernent les notifications, et Memora n’a pas de moyen portable de les lire. L’écran Sons le dit, et les sons sont coupés au départ. Sans périphérique, ou si la sortie refuse de s’ouvrir, Memora reste muet, sans message.

Les sons se réécoutent hors de l’application, en fichiers WAV :

```sh
MEMORA_SONS=/un/dossier cargo test -p memora-desktop ecrire_les_sons -- --ignored
```

Communs aux trois : les raccourcis à chiffre ou à signe dépendent de la disposition du clavier et peuvent demander Maj en AZERTY. L’écran Affichage et la touche Tab donnent accès aux mêmes réglages. Le réglage système de réduction des animations est lu au lancement sur macOS et Windows, pas sous Linux. L’écran Affichage le remplace jusqu’à la fermeture. Les lecteurs d’écran reçoivent rôles, noms et états, sans essai réel à ce jour.

La compilation et les tests simulés ne valent pas recette. Restent à faire sur chaque OS : le parcours à l’écran, la haute densité et le clavier réels, puis « créer un J, valider, redémarrer ». Le sélecteur de fichiers et l’impression des fiches sont simulés dans les tests : aucun dialogue réel n’a été ouvert.

## Sauvegarde et restauration

| Geste | Ce qui se passe |
|---|---|
| Enregistrer | Nombre et poids des images affichés, case décochée. Fichier `memora-<instant>.memora` proposé, sans le nom de l’élève. Un fichier existant n’est jamais remplacé, même si le dialogue du système propose de le faire |
| Restaurer | Le fichier est lu et vérifié, puis son contenu et les profils ressemblants s’affichent. Rien n’est écrit avant « Restaurer ce profil », ou « Garder les deux… » puis sa confirmation. Le profil restauré ne s’ouvre pas seul |
| Pendant l’opération | Elle tourne hors du fil d’affichage et ne se lance pas deux fois. On peut changer d’écran et lire. Tout enregistrement est refusé avec un message, la saisie restant en place, et une séance ne s’ouvre pas. Une séance déjà affichée n’est pas relue avant la fin. Une fiche importée dont la lecture finit pendant ce temps est à importer de nouveau. Pendant une restauration, surtout à la fin ou avec beaucoup d’images, une lecture peut attendre jusqu’à cinq secondes puis échouer |

Il n’y a ni bouton d’arrêt ni durée limite. Quitter Memora pendant un export peut laisser un fichier incomplet, que la restauration refusera ; pendant une restauration, rien n’est ajouté. Le résultat reste affiché jusqu’au changement de profil ou à la fermeture. Changer de profil avant d’avoir choisi le nom du fichier abandonne l’enregistrement, avec un message.

## Fichiers des fiches

| Geste | Ce qui se passe |
|---|---|
| Ajouter une image | Fichier PNG ou JPEG de 40 Mio au plus, et 12 000 pixels de côté. Gardé tel quel s’il tient dans les bornes de la fiche (700 Kio, 4096 pixels), sinon redressé, réduit à 2048 pixels de côté au plus et réencodé, sur fond blanc s’il passe en JPEG |
| Importer | Fichier d’une fiche, 12 Mio au plus. Il crée une fiche dans la matière choisie, sans liaison |
| Exporter | Fichier `titre.memora.json`, à l’endroit choisi. Sur macOS et Linux, lisible par ce seul compte |
| Imprimer | Page HTML A4 écrite dans le sous-dossier `impression` des données, puis ouverte par l’application par défaut, d’où l’élève imprime. Supprimée à l’impression suivante, à la fermeture de Memora ou à son prochain lancement |

Une lecture ou une réduction qui dépasse 90 secondes est abandonnée avec un message. Les dialogues et les écritures n’ont pas de limite de temps.

Sous Linux, un navigateur installé en paquet isolé (Snap, Flatpak) peut ne pas lire le dossier des données, qui est caché : la page à imprimer ne s’ouvre alors pas. Non essayé.
