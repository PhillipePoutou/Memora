# Memora

Application native de révision espacée du collège au supérieur. L’élève indique ce qu’il sait restituer avant de relire son cours. Memora planifie le prochain rappel et tient compte des évaluations et de la charge en nombre de J.

**Livraison de conception · 20 décembre 2026.** Le socle Rust est en développement. Le [client ordinateur](docs/client-ordinateur.md) se lance depuis les sources : aucun exécutable n’est encore publié. Des [paquets d’essai](docs/livraison.md) se fabriquent à la demande. Méthodolo J est le nom historique du projet. Le premier prototype et la maquette Orbite servent de références. Ne pas traiter les valeurs de démonstration comme des résultats réels.

La [CI GitHub Actions](.github/workflows/ci.yml) vérifie le formatage, Clippy et les tests (Linux, Windows) du cœur et du client ordinateur sur chaque PR et sur `main`, ainsi que la [liaison Swift et Kotlin](docs/liaison-mobile.md) en Rust et en Kotlin sous Linux, la [lecture de Pronote](docs/pronote.md) contre un serveur fictif, et le [service facultatif](docs/serveur.md) avec un vrai PostgreSQL. Aucun service n’est ouvert. Elle ne couvre pas macOS : les tests y sont lancés localement avant chaque merge (un [workflow manuel](.github/workflows/macos.yml) existe).

## Par où commencer ?

1. [Parcours et vues](docs/produit.md) — fonctionnalités retenues et périmètre.
2. [Moteur des J](docs/moteur.md) — calculs, priorités et cas limites.
3. [Architecture native](docs/technique.md) — modèle, contrats et sécurité.
4. [Backlog ordonné](tickets/README.md) — fiches techniques, dépendances et recettes.
5. [Cas de test](tests/scenarios.md) et [arbitrages](docs/decisions.md).

**Première tranche livrable** — créer une matière, saisir un cours, terminer un J, retrouver son score dans Planning et expliquer la date suivante. Le parcours doit fonctionner sans Pronote ni IA.

Les tickets décrivent le travail à réaliser. Une fonctionnalité présente dans la maquette ne vaut pas validation en production. Chaque livraison doit inclure tests, vérification sur petit écran et clavier, gestion des erreurs et mise à jour des décisions. Aucun identifiant, copie scolaire réelle ou secret ne doit être versionné.
