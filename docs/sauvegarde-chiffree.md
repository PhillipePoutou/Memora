# Sauvegarde chiffrée

Pour qui écrit l’écran, et pour ouvrir une sauvegarde sans Memora. Choix provisoires dans les [décisions](decisions.md#chiffrement-de-la-sauvegarde-42).

Une sauvegarde chiffrée est l’archive habituelle, entière, dans une enveloppe au format [`age`](https://age-encryption.org) protégée par une phrase secrète. Restaurer l’une ou l’autre donne le même profil.

## Écrire

| Étape | Appel |
|---|---|
| Juger la phrase saisie | `NewPassphrase::new(texte)` rend la phrase, ou `Weakness`, à afficher telle quelle |
| Avertir | Afficher `envelope::WARNING` : oubliée, la phrase rend la sauvegarde illisible, définitivement |
| Écrire | `backup::export_encrypted(…, &phrase)`. Sans phrase : `backup::export(…)`, en clair |

L’écran fait saisir la phrase deux fois et compare lui-même : le cœur ne reçoit que la seconde.

## Restaurer

| Étape | Appel |
|---|---|
| Ouvrir le fichier choisi | `backup::open(chemin)` |
| Le reconnaître | `backup::recognize(fichier)` rend `Plain(fichier)`, `Locked(archive)` ou une erreur. Le nom du fichier ne compte pas |
| Demander la phrase, si `Locked` | `archive.unlock(&Passphrase::new(texte))`. En cas d’échec, l’archive revient avec l’erreur, pour un nouvel essai |
| Montrer, puis restaurer | `backup::inspect` puis `backup::restore`, avec le fichier en clair ou l’archive ouverte. La phrase n’est pas redemandée |

Écrire, ouvrir, examiner et restaurer se font hors du fil d’affichage. La phrase demande environ une seconde et 256 Mio de mémoire, deux fois à l’écriture, qui relit le fichier.

`Passphrase::new` et `NewPassphrase::new` prennent la saisie et l’effacent. Les copies que garde le champ de saisie restent à la charge de l’écran, qui doit le vider aussitôt.

## Erreurs

Toutes arrivent dans `Error::Refused`. Rien n’est écrit dans la base.

| Refus | Sens |
|---|---|
| `NotAnArchive` | Ni archive en clair, ni fichier `age`. La variante texte de l’outil (`age --armor`) n’est pas reconnue |
| `WrongPassphrase` | Phrase fausse. Le format ne la distingue pas d’une clé abîmée dans l’en-tête, et le message le dit |
| `Corrupted` | Fichier tronqué ou modifié. Peut n’apparaître qu’à l’examen |
| `UnsupportedEncryption` | Fichier `age` d’une autre version, ou chiffré par clé et non par phrase. Plus rarement, début de fichier abîmé à cet endroit |
| `TooCostly` | Fichier dont la phrase demanderait trop de calcul : refusé sans essayer, mais seulement une fois la phrase saisie. Plus rarement, début de fichier abîmé à cet endroit |
| `Locked` | Archive chiffrée passée à `inspect` ou `restore` sans avoir été ouverte. Le client ordinateur actuel affiche ce message |

## Ouvrir sans Memora

Avec l’outil [`age`](https://github.com/FiloSottile/age), qui demande la phrase :

```
age --decrypt --output claire.memora memora-1797854400.memora
```

Le fichier obtenu est l’archive en clair, que Memora restaure aussi. Taper les accents normalement.
