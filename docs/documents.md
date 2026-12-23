# Documents privés et extraction (#28)

Cœur et services seulement : aucun écran, aucun fournisseur, aucun appel réseau. L’analyse est coupée au départ, et l’application livrée n’en propose aucune. Les bornes et les durées sont [à confirmer](decisions.md#choix-provisoires-des-documents-et-de-lextraction-28).

## Documents

`usecases::documents` : créer, lister, ouvrir, modifier, écrire le texte, supprimer.

- Une page est une image `Picture`, celle des fiches (#48) : mêmes formats, mêmes bornes, mêmes métadonnées retirées, même place en base64 dans la base. Aucun fichier, aucun chemin, aucun lien. Elle est en plus décodée à l’ajout, ce qui refuse un PNG abîmé. Le décodeur JPEG est tolérant : une photo tronquée peut s’ouvrir avec une partie grise, visible à l’aperçu.
- Les zones sont en pixels de la page redressée. Un masque se place sur la page entière, un recadrage ne le déplace pas.
- `redacted` rend la copie à envoyer : page redressée, masques peints en noir, recadrage, puis nouvel encodage. Ce qui est caché n’est plus dans le fichier. Cette copie se recalcule à l’identique et n’est jamais enregistrée.
- L’original garde tout, pour l’élève seul. Il n’est jamais envoyé.
- `delete` efface pages, zones, textes et tâches. SQLite écrase la place libérée (`secure_delete`).

## Deux textes

| Texte | Vient de | Valeur |
|---|---|---|
| `extracted` | L’analyse | Toujours « à vérifier ». Chaque passage est sûr, incertain ou illisible |
| `written` | L’élève, par `documents::write` | Vérifié, tant que les pages ne changent pas |

L’un ne remplace jamais l’autre. Une page dont rien n’est revenu est dite illisible. `Untrusted` rappelle qu’un texte lu est une donnée : rien ne l’interprète, et `Debug` ne le montre pas.

## Envoi

1. `extractions::enable` : 15 ans ou plus, déclarés, et un fournisseur présent.
2. `preview` rend les images exactes et le nom du fournisseur. Il n’écrit rien.
3. `Preview::accept` est la seule façon d’obtenir un `Consent`. Il porte l’empreinte SHA-256 de ce qui a été montré. Couper l’analyse le périme.
4. `request` recalcule les images, exige la même empreinte et met la tâche en file.
5. `advance`, appelé hors du fil d’affichage, fait un pas : vérifie encore l’empreinte, écrit « envoi commencé », envoie, puis écrit la suite et demande les effacements dus. `next_due` dit quand le rappeler : au prochain essai, ou à l’heure de l’abandon si le fournisseur concerné n’est pas là.

| État | Au prochain `advance` |
|---|---|
| `Queued` | Envoi |
| `Sending`, après un arrêt ou une coupure, une fois passé le délai de 5 minutes laissé à l’envoi | Le fournisseur est interrogé avec la clé. Reçue : on attend ou on lit la réponse. Jamais reçue : retour en file. Il ne sait pas : `Interrupted`, sans renvoi |
| `Waiting` | Le fournisseur est interrogé, sans renvoyer les pages |
| `Done`, `Failed`, `Cancelled` | Rien. Un nouvel envoi demande un nouvel aperçu |

Changer les pages, supprimer le document, annuler ou couper l’analyse arrête la tâche dans la même transaction. Une réponse arrivée ensuite est jetée. Un ordinateur mis en veille plus de 5 minutes en plein envoi peut, si deux fils courent, envoyer deux fois les mêmes pages avec la même clé : un client n’en lance qu’un, et le fournisseur ne traite une clé qu’une fois. Dès qu’une demande close a pu être reçue, son effacement est demandé au fournisseur, puis redemandé jusqu’à réussir, 30 jours au plus.

## Brouillon de cours (#29)

`usecases::course_drafts` tire un brouillon « Nouveau J » du texte d’un document. Aucun écran, aucun envoi : le découpage se fait sur l’appareil.

1. `propose` lit le texte à jour, celui de l’élève sinon celui de l’analyse. Il reconnaît, ligne par ligne : « Matière : » ou le nom d’une matière du profil dans les trois premières lignes, « Chapitre … » ou à défaut un premier titre court, les listes à puces ou numérotées pour les notions. Le reste forme le résumé. Une matière absente n’est pas créée. S’il y a déjà un brouillon, il le rend tel quel.
2. `edit` remplace les champs : correction, notion retirée, matière existante, chapitre.
3. `duplicates` liste les cours de la matière qui portent déjà ce titre.
4. `accept` crée le cours comme la saisie rapide, avec la clé gardée dans le brouillon. La version, les pages et les doublons sont revérifiés dans la transaction qui écrit. S’il existe un doublon, il faut le confirmer. Une seconde acceptation rend le même cours et le même J0, même après un arrêt brutal. Le brouillon accepté ne change plus.
5. `discard` efface un brouillon non accepté. Aucun cours ni J n’a été créé avant `accept`.

Les notions, le chapitre et le résumé tirés d’un passage incertain sont marqués, et les passages incertains ou illisibles sont joints. Un brouillon dont les pages ont changé est signalé (`outdated`) et ne s’accepte qu’après avoir été relu et enregistré. Retirer une page efface le brouillon, ou le texte d’un brouillon accepté. Un brouillon non accepté est effacé après 30 jours sans changement (au premier appel suivant de `open`, `propose`, `edit`, `duplicates` ou `accept`). Un brouillon accepté reste tant que le document existe : sa clé empêche un second cours. Aucun ne part dans une sauvegarde.

## Ajouter un fournisseur, ou une demande

- Fournisseur : implémenter `analysis::Analyst` dans une crate à part, comme `memora-pronote`. Le cœur reste sans réseau. Conditions préalables : I12 et les [contrôles avant mise en service](confidentialite.md#contrôles-avant-toute-mise-en-service).
- #29 lit le texte du cahier par `Purpose::Transcribe` et en tire son [brouillon](#brouillon-de-cours-29).
- Une version qui ne connaît pas un type de demande le laisse en base, sans retenir les tâches suivantes.
- #30 à #32 ajoutent une valeur à `Purpose` et leur propre résultat. Accord, empreinte, file, reprise et effacement ne changent pas. Une tâche se rattache aujourd’hui à un document : envoyer des passages sans document (#32) demandera une migration.
