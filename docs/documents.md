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

Les notions, le chapitre et le résumé tirés d’un passage incertain sont marqués, et les passages incertains ou illisibles sont joints. Un brouillon dont les pages ou le texte ont changé est signalé (`outdated`) et ne s’accepte qu’après avoir été relu et enregistré, depuis un écran qui montre ce changement (`seen`). Retirer une page efface le brouillon, ou le texte d’un brouillon accepté. Un brouillon non accepté est effacé après 30 jours sans changement (au premier appel suivant de `open`, `propose`, `edit`, `duplicates` ou `accept`). Un brouillon accepté reste tant que le document existe : sa clé empêche un second cours. Aucun ne part dans une sauvegarde.

## Copie corrigée (#30)

`usecases::marked_copies` relie un document à une évaluation, donc à ses chapitres. Aucun écran, aucun fournisseur : l’analyse se teste avec le faux.

1. `attach` rattache le document à une évaluation du profil, une seule à la fois. En changer efface les questions.
2. L’élève relit la transcription et l’enregistre par `documents::write`. Sans ce texte à jour, aucune analyse de copie ne part.
3. L’analyse, facultative, suit le même chemin que les autres avec `Purpose::Assess` : aperçu, accord, tâche. Seuls partent le texte relu et les titres des notions de l’évaluation. Aucune image. Si le texte est enregistré de nouveau, ou si les pages ou le rattachement changent, rien ne part ; après l’envoi, la réponse est jetée.
4. `correct` enregistre les questions de l’élève, saisies ou corrigées. Elles sont gardées à part de celles de l’analyse, et l’emportent. `MarkedCopy::hidden` donne l’autre liste, et `new_analysis` dit si une analyse est arrivée depuis.
5. `suggestions` compare la copie à l’auto-évaluation. `accept` avance le prochain J, `refuse` n’y touche pas.

Une question porte la réponse, l’annotation, les points, le barème, les notions, une explication et la cause des points perdus : mémoire, méthode ou autre. `Question::doubts` liste ce qui reste à vérifier. Ses points ne sont certains (`Question::mark`) que s’ils ont leur barème, et si l’élève les a confirmés ou si la lecture est sûre **et** que la copie porte cette note, « points/barème », autant de fois que de questions qui s’en réclament. `MarkedCopy::total` n’est certain que si toutes les questions le sont, que leurs barèmes font celui de l’évaluation et que rien ne contredit la note déjà reçue. Aucun de ces nombres n’est écrit dans l’évaluation ni dans un J.

**Écart.** Pour chaque cours, chapitre ou notion suivi par un J, la dernière auto-évaluation avant le contrôle est comparée aux questions qui ne portent que sur ses notions. Une question compte si elle est juste, ou perdue faute de savoir. Une erreur de méthode, ou sans cause connue, est laissée de côté et comptée à part. Dès deux questions et 30 points d’écart, le message « Essaie de mieux t’évaluer lors de ta prochaine révision » s’affiche avec son explication.

**Proposition.** Avancer le prochain J au premier jour libre à partir de demain. C’est un déplacement ordinaire (#18) : palier, scores et règles restent, et il s’annule de la même façon. Rien n’est proposé si le J est déjà proche, commencé ou fini, ou sans place libre. La réponse recalcule tout dans la transaction qui écrit : si la copie, le texte, le J, les plafonds ou le jour ont changé, elle est refusée et la proposition est à relire. Une réponse vaut pour le cycle, avec cette copie ou une autre de la même évaluation : une seconde validation, un arrêt brutal ou une autre copie de la même évaluation n’avancent rien de plus.

Retirer une page efface les questions. Supprimer le document ou l’évaluation aussi.

## Supports assistés (#32)

`usecases::support_drafts` propose des cartes recto-verso, des textes à trous et des fiches à partir de passages choisis. Aucun écran, aucun fournisseur : tout se teste avec le faux.

1. `start` enregistre la sélection : un cours, des passages, les notions du cours auxquelles relier les suggestions, et les formats voulus. Un passage est une partie du résumé de ce cours, ou du texte **relu par l’élève** d’un de ses documents. Rien ne part.
2. L’analyse suit le même chemin que les autres avec `Purpose::Propose` : aperçu, accord, tâche. Elle porte sur le brouillon (`About::Supports`) et non sur un document. Seuls partent les passages choisis, les titres des notions choisies et les formats. Si un passage n’est plus dans sa source, ou si une notion choisie a disparu, rien ne part ; après l’envoi, la réponse est jetée.
3. Chaque suggestion cite son passage et un extrait exact de ce passage, de 12 caractères au moins s’il n’est pas le passage entier. Celles à écarter le sont une par une, et `SupportDraft::dropped` dit lesquelles et pourquoi : brouillon plein (`Limit`), semblable à une autre suggestion (`Duplicate`) ou à un support de la matière (`Existing`, avec ce support), extrait introuvable (`Unsourced`), format non demandé (`Format`), incomplète (`Incomplete`). Une réponse vide, démesurée, ou qui cite un passage ou une notion non envoyés est refusée en entier.
4. `edit` corrige une suggestion, même encore incomplète, et `remove` la retire. `Suggestion::twin` montre un doublon apparu depuis. Une nouvelle analyse du même brouillon ajoute ses suggestions sans toucher aux corrections. Elle peut reproposer l’original d’une suggestion corrigée ou retirée.
5. `accept` crée les supports des seules suggestions choisies, comme la saisie manuelle, reliés à leur notion ou à défaut au cours. Tout ou rien, dans une transaction. Un doublon demande une confirmation. Chaque suggestion garde l’identifiant de son support : répéter la validation, même après un arrêt brutal, rend les mêmes supports et ne recrée pas celui que l’élève a supprimé.
6. `list` retrouve les brouillons après une panne, `discard` en abandonne un. Les supports déjà créés restent.

Un passage réécrit ou une notion disparue depuis se signale (`outdated`) : un écran qui ne l’a pas montré ne peut plus valider. Supprimer un document ou en retirer une page efface les brouillons qui le citent, même en pleine analyse, et l’effacement est demandé au fournisseur. Un cours qui disparaîtrait de la base aussi, même si rien ne le permet aujourd’hui. Un brouillon est effacé 30 jours après son dernier changement, au premier `open` ou `list` suivant.

## Ajouter un fournisseur, ou une demande

- Fournisseur : implémenter `analysis::Analyst` dans une crate à part, comme `memora-pronote`. Le cœur reste sans réseau. Conditions préalables : I12 et les [contrôles avant mise en service](confidentialite.md#contrôles-avant-toute-mise-en-service).
- #29 lit le texte du cahier par `Purpose::Transcribe` et en tire son [brouillon](#brouillon-de-cours-29).
- Une version qui ne connaît pas un type de demande le laisse en base, sans retenir les tâches suivantes, et l’abandonne après 24 heures.
- Une nouvelle demande ajoute une valeur à `Purpose` et à `Answer`, comme #30 et #32. Accord, empreinte, file, reprise et effacement ne changent pas. Une tâche porte sur un document ou sur un brouillon de supports (`About`) : une autre cible demande une valeur et une colonne d’`extractions` de plus. Cette table se refait alors avec toutes celles qui en dépendent, et avec son déclencheur `extraction_lost` (voir la migration 0029).
