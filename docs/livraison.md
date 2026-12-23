# Livraison du client ordinateur

Ticket #56. Les paquets se fabriquent à la demande. **Rien n’est publié** : ni release, ni étiquette, ni mise à jour automatique, et aucun paquet n’a été installé sur une vraie machine. **Le paquet macOS (`.dmg`) n’a encore jamais été fabriqué, faute de machine attribuée par GitHub.**

## Fabriquer les paquets

GitHub, onglet Actions, workflow [Paquets](../.github/workflows/paquets.yml), « Run workflow ». Chaque plateforme donne un artefact, gardé 7 jours, avec le paquet et sa somme SHA-256.

Le dépôt est public : pendant ces 7 jours, toute personne connectée à GitHub peut télécharger les artefacts.

| Plateforme | Paquet | Installation | Application | Données de l’élève |
|---|---|---|---|---|
| macOS | `memora-<version>-macos-universel.dmg` | Glisser Memora dans Applications | `/Applications/Memora.app` | `~/Library/Application Support/Memora` |
| Windows | `memora-<version>-windows-x64.exe` (Inno Setup) | Compte courant, sans droits d’administrateur | `%LOCALAPPDATA%\Programs\Memora` | `%LOCALAPPDATA%\Memora` |
| Linux | `memora-<version>-linux-amd64.deb` (cargo-deb) | `sudo apt install ./memora-….deb` | `/usr/bin/memora-desktop` | `$XDG_DATA_HOME/memora`, sinon `~/.local/share/memora` |

Vérifier un fichier téléchargé, dans son dossier : `shasum -a 256 -c SHA256SUMS-macos.txt` sur macOS, `sha256sum -c SHA256SUMS-linux.txt` sous Linux, `Get-FileHash` sous Windows, à comparer au texte.

Les icônes viennent du logo Écho Indigo et se régénèrent avec `packaging/icones.sh`. L’identifiant de l’application est `io.github.phillipepoutou.memora` sur macOS, et un identifiant fixe dans [`memora.iss`](../packaging/windows/memora.iss) sous Windows. Les changer après diffusion casserait les mises à niveau.

## Plateformes essayées et non essayées

Le workflow essaie chaque paquet sur une machine jetable : installation d’un paquet marqué 0.0.9, création d’une base au schéma 9 avec un cours et une révision faite, mise à niveau, contenu et version, démarrage de l’application jusqu’à la migration, puis désinstallation. Les données doivent être intactes à chaque étape.

Le paquet « 0.0.9 » contient le même exécutable que le nouveau : aucune version antérieure n’a jamais été livrée. L’essai porte sur l’installateur et sur la migration d’une base ancienne.

État au 23 décembre 2026, avant la fusion de ce ticket :

| Plateforme | Essayé par le workflow | Pas essayé |
|---|---|---|
| Windows x64 | Installateur silencieux sur Windows Server 2025, raccourci, licences, démarrage, migration, désinstallation | Windows 10 et 11, assistant à l’écran, SmartScreen, antivirus, notification |
| Linux x86-64 | `.deb` dans un conteneur Ubuntu 24.04 neuf : `--version` avec les seules dépendances déclarées, puis mise à niveau, démarrage sur un serveur X virtuel avec rendu logiciel, désinstallation | Vraie carte graphique, Wayland, texte à l’écran, Debian, Ubuntu 22.04, menu des applications |
| macOS Apple Silicon et Intel | **Rien.** GitHub n’a attribué aucun runner macOS à ce dépôt. Les scripts d’assemblage n’ont tourné qu’avec un faux exécutable | Compilation universelle, `.dmg`, installation, démarrage, mise à niveau, Gatekeeper, signature |
| Linux hors Debian et Ubuntu | Aucun paquet | Tout |
| Windows et Linux ARM | Aucun paquet | Tout |
| iPhone, Android | Aucun paquet (#40, #41) | Tout |

« Démarrage » signifie que la base est ouverte et que le processus tient dix secondes de plus. Personne n’a regardé la fenêtre. Le parcours à l’écran de la [recette](recette.md) reste à faire sur chaque système.

Versions minimales : macOS 11 annoncé, non vérifié (GPUI n’en établit pas) ; Windows 10 avec Direct3D 11 ; glibc d’Ubuntu 22.04 au moins, avec un pilote Vulkan ou OpenGL.

## Nom des notifications

| Système | Nom affiché avec le paquet |
|---|---|
| Windows | « Memora » : l’installateur pose sur le raccourci l’identifiant que l’application utilise. L’essai vérifie le raccourci, **aucune notification n’a été vue** |
| Linux | « Memora », avec l’icône, selon le bureau. Non vérifié à l’écran |
| macOS | **Toujours « Éditeur de script »** |

Reste à faire pour macOS : remplacer `osascript` par l’interface de notification d’Apple (`UserNotifications`), qui exige l’application empaquetée, demande une autorisation à l’élève et se vérifie sur une vraie machine, de préférence avec une application signée.

## Signature

Elle est préparée et **désactivée** : sans secrets, les paquets sortent non signés (sur macOS, signature « ad hoc », sans identité). Les secrets ne sont transmis qu’à un lancement à la demande depuis `main`. Aucun compte n’a été ouvert et aucun secret créé.

Avant d’en ajouter : séparer la compilation et la signature en deux tâches (un script de compilation d’une dépendance peut aujourd’hui modifier l’environnement de l’étape qui reçoit les certificats), puis les placer dans un environnement GitHub limité à `main`, et déclarer cet environnement dans les tâches. Un secret de dépôt reste lisible par un workflow modifié sur une branche du dépôt.

### macOS

Il faut une adhésion à l’Apple Developer Program (payante, annuelle), un certificat « Developer ID Application », qui signe l’application et le `.dmg`, et la notarisation, par laquelle Apple analyse le paquet.

| Secret | Contenu |
|---|---|
| `MACOS_CERT_P12` | Certificat et clé privée exportés en `.p12`, en base64 |
| `MACOS_CERT_PASSWORD` | Mot de passe de ce fichier |
| `APPLE_ID`, `APPLE_TEAM_ID` | Compte et équipe, pour la notarisation |
| `APPLE_APP_PASSWORD` | Mot de passe propre à l’application, pas celui du compte |

**Sans signature**, l’élève voit qu’Apple ne peut pas vérifier l’application, et elle ne s’ouvre pas. Sur macOS récent, il faut essayer de l’ouvrir, aller dans Réglages Système, Confidentialité et sécurité, puis « Ouvrir quand même » avec le mot de passe d’un administrateur ([aide Apple](https://support.apple.com/guide/mac-help/mh40617)). Un Mac géré par un parent ou un établissement peut l’interdire.

### Windows

Il faut un certificat de signature de code, qui signe l’exécutable et l’installateur. Depuis 2023, les nouveaux certificats gardent leur clé dans un matériel ou un service de l’émetteur : ils ne s’exportent plus en fichier.

| Secret | Contenu |
|---|---|
| `WINDOWS_CERT_PFX` | Certificat exportable en `.pfx`, en base64 |
| `WINDOWS_CERT_PASSWORD` | Son mot de passe |

Cette préparation ne sert donc qu’avec un certificat exportable déjà détenu. Sinon, [`signer.ps1`](../packaging/windows/signer.ps1) est à remplacer par l’outil du service choisi. [Azure Artifact Signing](https://learn.microsoft.com/azure/artifact-signing/quickstart) accepte des organisations de l’Union européenne sous conditions, mais les particuliers seulement aux États-Unis et au Canada. Le désinstallateur reste non signé dans les deux cas.

**Sans signature**, le navigateur peut retenir le fichier, puis SmartScreen affiche « Windows a protégé votre ordinateur » : « Informations complémentaires », puis « Exécuter quand même ». Le contrôle intelligent des applications de Windows 11, ou un ordinateur géré, peut bloquer sans recours. Une signature ne supprime pas à coup sûr l’avertissement d’un nouvel éditeur.

### Linux

Le `.deb` n’est pas signé et ne vient d’aucun dépôt. `apt` l’installe sans avertissement particulier : seule la somme SHA-256, obtenue par un autre chemin, permet de le vérifier.

## Licences

Chaque paquet contient `LICENCES.txt` : dans `Memora.app/Contents/Resources`, dans le dossier d’installation Windows, ou dans `/usr/share/doc/memora`. L’application ne l’affiche pas.

[`licences.py`](../packaging/licences.py) le génère depuis `Cargo.lock` pour la plateforme, avec cargo-about. La fabrication s’arrête sur une licence hors de la [liste admise](../packaging/licences/about.toml), ou si un composant compilé dans l’exécutable manque au fichier. Aucune licence incompatible trouvée le 23 décembre 2026. `self_cell`, proposé sous Apache-2.0 ou GPL-2.0, est pris sous Apache-2.0.

- **MPL-2.0** : `option-ext` (macOS et Linux), sans modification, avec l’adresse de ses sources.
- **FreeType**, sous Linux : compilé dans l’exécutable, sous sa licence FTL (et non la GPL, son autre choix), avec la mention et les textes qu’elle demande. Ubuntu 22.04 en fournit une version trop ancienne.
- **libasound** (LGPL-2.1 ou ultérieure), sous Linux : bibliothèque du système, non livrée, citée avec sa source.
- Quelques composants ne joignent pas leur texte de licence à leur archive (24 sous Linux) : le fichier donne alors le texte type, sans ligne de droits d’auteur.
- **Memora n’a pas de licence.** Ce n’est pas une incompatibilité, mais à trancher avant toute diffusion.

## Versions et migrations

La version vient de [`desktop/Cargo.toml`](../desktop/Cargo.toml) et se retrouve dans le nom du paquet, les propriétés de l’application et `memora-desktop --version`. **L’augmenter avant toute diffusion** : deux paquets de même version ne se distinguent que par leur somme.

La base porte un numéro de schéma, distinct de la version. Au premier lancement, les migrations manquantes s’appliquent seules, chacune en entier ou pas du tout. Une migration livrée ne change jamais. Aucune copie de la base n’est faite avant.

## Retour arrière

Une version plus ancienne **refuse** une base ou une sauvegarde d’un schéma plus récent. Réinstaller l’ancien paquet ne suffit donc pas après une migration.

**Garder chaque installateur diffusé, avec sa somme** : les artefacts expirent au bout de 7 jours et rien n’est publié. Sans lui, pas de retour arrière.

Avant toute mise à niveau :

1. Dans Sauvegarde, enregistrer chaque profil, avec les images.
2. Quitter Memora, puis copier tout le dossier des données ailleurs.

Pour revenir en arrière :

1. Quitter Memora. Renommer le dossier des données, sans le supprimer.
2. Installer l’ancien paquet (sous Linux : `sudo apt install --allow-downgrades ./….deb`).
3. Remettre la copie du dossier faite avant la mise à niveau.

Ce qui a été saisi après la mise à niveau n’est pas repris par l’ancienne version. Le garder dans le dossier renommé.

Désinstaller ne supprime **pas** les données : la base, non chiffrée, reste dans le dossier du tableau ci-dessus. Pour les effacer, supprimer ce dossier à la main.

## Restaurer une sauvegarde avant de diffuser

Les tests du cœur vérifient l’export et la restauration ([`tests/backup.rs`](../tests/backup.rs)). Cela ne remplace pas l’essai du paquet, à faire une fois par système publié, avec un profil fictif. **Pas encore fait.**

1. Installer le paquet, créer un profil, deux matières, un cours, faire une séance, ajouter une fiche avec une image.
2. Sauvegarde, « Enregistrer », avec les images. Noter les prochaines dates et l’historique.
3. Quitter, renommer le dossier des données, relancer : Memora est vide.
4. Sauvegarde, « Restaurer », puis ouvrir le profil restauré.
5. Comparer cours, prochaines dates, historique, fiche et image.
6. Refaire avec une sauvegarde de la version précédente, dès qu’il y en a une.

| Système et version | Paquet (somme) | Date | Résultat | Par |
|---|---|---|---|---|
| — | — | — | — | — |

## Mise en service progressive

Chaque étape s’active à part, après la précédente. Aucune n’est nécessaire pour voir et faire ses J.

| Étape | Contenu | Préalables |
|---|---|---|
| 1 | Révision manuelle hors ligne et sauvegarde | Signature ou accord explicite pour un essai non signé, licence de Memora, recette à l’écran, restauration ci-dessus, information de l’élève sur la base non chiffrée ([confidentialité](confidentialite.md)) |
| 2 | Comptes et serveur (#43) | Hébergeur choisi, secrets hors du dépôt, sauvegardes du serveur et leur restauration avec suppressions rejouées, exigences de la [confidentialité](confidentialite.md) |
| 3 | Pronote (#26, #27) | Avis juridique, essai champ par champ, secrets dans le stockage du système ([audit](audit-pronote.md)) |
| 4 | Analyse par IA (#28) | Fournisseur sous contrat, consentement, coûts et conservation arrêtés |

Le paquet de l’étape 1 ne contient ni serveur, ni connecteur, ni fournisseur d’IA. L’hébergement et la gestion des secrets du serveur se documentent avec #43, avant l’étape 2.

La recette mobile suit les clients SwiftUI (#40) et Compose (#41).
