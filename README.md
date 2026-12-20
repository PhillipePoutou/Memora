# Memora

Application web de révision espacée du collège au supérieur. L’élève indique ce qu’il sait restituer avant de relire son cours. Memora planifie le prochain rappel et tient compte des évaluations et de la charge en nombre de J.

**Livraison de conception · 20 décembre 2026.** Ce dépôt contient les spécifications et les tests de référence, sans le code de l’application. Méthodolo J est le nom historique du projet. Le premier prototype et la maquette Orbite servent de références. Ne pas traiter les valeurs de démonstration comme des résultats réels.

## Par où commencer ?

1. [Parcours et vues](docs/produit.md) — fonctionnalités retenues et périmètre.
2. [Moteur des J](docs/moteur.md) — calculs, priorités et cas limites.
3. [Architecture proposée](docs/technique.md) — modèle, contrats et sécurité.
4. [Backlog ordonné](tickets/README.md) — fiches techniques, dépendances et recettes.
5. [Cas de test](tests/scenarios.md) et [arbitrages](docs/decisions.md).

**Première tranche livrable** — créer une matière, saisir un cours, terminer un J, retrouver son score dans Planning et expliquer la date suivante. Le parcours doit fonctionner sans Pronote ni IA.

Les tickets décrivent le travail à réaliser. Une fonctionnalité présente dans la maquette ne vaut pas validation en production. Chaque livraison doit inclure tests, vérification sur petit écran et clavier, gestion des erreurs et mise à jour des décisions. Aucun identifiant, copie scolaire réelle ou secret ne doit être versionné.
