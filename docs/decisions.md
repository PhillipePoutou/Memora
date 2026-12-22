# Registre des décisions

Les dernières réponses du brainstorming remplacent les variantes antérieures. Le nom choisi est **Memora**, même si le sondage simulé privilégiait Orbia. Aucun sondage réel ni vérification de marque ne sont revendiqués.

| Domaine | Choix retenu | Questions encore ouvertes |
|---|---|---|
| Calendrier | J0, 1, 3, 7, 15, 30, 60, 100. Rattrapage et intervalles depuis la réussite effective | Valider les seuils et coefficients. Jusqu’où poursuivre quotidiennement après 0 % ? |
| Personnalisation | Historique individuel par matière, ajustement selon les résultats, y compris au dernier palier | Nombre de mesures, limites et correction des scores saisis par erreur |
| Charge | Sept plafonds et redistribution acceptée par l’élève | Une bulle regroupée compte-t-elle pour un ou plusieurs J ? Proposition : compter les cycles. Définir priorité des déplacements manuels et conflits insolubles |
| Contenu | Matière et chapitre obligatoires, checklist libre et indépendante du score, aide sur difficulté | Les notions signalées ont-elles un cycle autonome ou une répétition ciblée dans le cours ? Saisie en masse à confirmer |
| Contrôles | Plusieurs chapitres, préparation adaptative, poursuite après contrôle | Combiner une préparation avec un J le même jour ? Définir la moyenne pondérée et le traitement des absences |
| Archives | Conserver et ressortir les J finis | Palier de réactivation à décider. Le J160 a été retiré |
| Interface | Orbite, quatre satellites en taille standard, rotation, anneau et thèmes | Logo Memora, animation finale par défaut, préférences sonores, disponibilité des widgets natifs |
| Connexions | Mode autonome. Reprise de l’intégration Pronote du POC (décidé le 23 décembre 2026), saisie manuelle toujours complète. Voir l’[audit](audit-pronote.md) | Avis juridique (CGVU, mineurs), validation réelle champ par champ, licence de Memora, programme partenaire, prise en charge par établissement, fournisseur IA, coûts, conservation |
| Technique | Tests de référence et découpage proposés | Pile, hébergement, identité, déploiement et autorisations à confirmer |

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
| Suppression d’un profil | Non proposée. La base refuse d’effacer un profil qui possède des données |

Ne pas confondre l’état d’un prototype avec une fonctionnalité livrée. Les identifiants MJ historiques restent stables pour éviter de perdre les références. Les tickets liés aux dépendances externes peuvent être préparés avec un adaptateur fictif.
