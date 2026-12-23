//! La matrice de recette (`docs/recette.md`) ne cite que des tests qui existent, couvre
//! chaque scénario et ne compte pas les attentes comme des réussites (#55).
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&full).unwrap_or_else(|error| panic!("{path} : {error}"))
}

/// Cellules d'une ligne de tableau qui commence par un scénario, `T01` ou `Q01`.
fn rows(markdown: &str) -> impl Iterator<Item = Vec<&str>> {
    markdown.lines().filter_map(|line| {
        // Sans la barre finale, la ligne est lue quand même : elle n'échappe pas au contrôle.
        let line = line.trim().strip_prefix('|')?;
        let cells: Vec<_> = line
            .strip_suffix('|')
            .unwrap_or(line)
            .split('|')
            .map(str::trim)
            .collect();
        let id = cells[0];
        let scenario = id.len() == 3
            && id.starts_with(['T', 'Q'])
            && id[1..].bytes().all(|b| b.is_ascii_digit());
        scenario.then_some(cells)
    })
}

/// Vrai si `source` contient un test nommé `name` qui n'est pas ignoré.
fn declares(source: &str, name: &str) -> bool {
    let signature = format!("fn {name}(");
    let mut attributes = Vec::new();
    for line in source.lines().map(str::trim) {
        if line.starts_with("#[") {
            attributes.push(line);
        } else if !line.starts_with("//") {
            // Une autre ligne peut finir un attribut écrit sur plusieurs lignes.
            let function = line.strip_prefix("async ").unwrap_or(line);
            if function.starts_with(&signature) {
                return attributes
                    .iter()
                    .any(|a| *a == "#[test]" || *a == "#[gpui::test]")
                    // `ignore`, `cfg_attr` ou `cfg` : le test peut ne pas tourner.
                    && !attributes
                        .iter()
                        .any(|a| a.starts_with("#[cfg") || a.starts_with("#[ignore"));
            }
            if line.is_empty() || line.ends_with(['{', '}', ';']) {
                attributes.clear();
            }
        }
    }
    false
}

/// Tests cités, sous la forme `` `chemin.rs::nom` ``.
fn cited(cell: &str) -> impl Iterator<Item = (&str, &str)> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|quoted| quoted.split_once("::"))
}

#[test]
fn every_scenario_has_a_row_with_existing_tests_or_a_reason() {
    let scenarios = read("tests/scenarios.md");
    let matrix = read("docs/recette.md");
    let expected: BTreeSet<_> = rows(&scenarios).map(|cells| cells[0]).collect();
    assert!(expected.len() >= 24, "{expected:?}");

    // Par scénario : au moins une ligne automatisée, au moins une en attente.
    let mut found: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
    let mut sources: BTreeMap<&str, String> = BTreeMap::new();
    for cells in rows(&matrix) {
        let [id, _, tickets, _, status, proof] = cells[..] else {
            panic!("six colonnes attendues : {cells:?}")
        };
        assert!(tickets.starts_with('#'), "{id} sans ticket");
        let entry = found.entry(id).or_default();
        match status {
            "automatisé" => {
                entry.0 = true;
                assert!(cited(proof).next().is_some(), "{id} sans test");
                for (path, name) in cited(proof) {
                    let source = sources.entry(path).or_insert_with(|| read(path));
                    assert!(
                        declares(source, name),
                        "{id} : test absent ou ignoré, {path}::{name}"
                    );
                }
            }
            "en attente" => {
                entry.1 = true;
                assert!(
                    !proof.is_empty() && cited(proof).next().is_none(),
                    "{id} : une attente donne sa raison et ne cite aucun test"
                );
            }
            other => panic!("{id} : statut inconnu « {other} »"),
        }
    }
    let listed: BTreeSet<_> = found.keys().copied().collect();
    assert_eq!(listed, expected, "matrice à gauche, scénarios à droite");

    let count = |wanted| found.values().filter(|&&state| state == wanted).count();
    let summary = format!(
        "**Bilan** : {} scénarios automatisés, {} partiels, {} en attente.",
        count((true, false)),
        count((true, true)),
        count((false, true))
    );
    assert!(matrix.contains(&summary), "bilan attendu : {summary}");
}

#[test]
fn a_missing_ignored_or_plain_function_is_not_a_test() {
    let source = "
        /// Un test.
        #[test]
        // Pourquoi.
        fn kept() {}
        #[gpui::test]
        async fn on_screen(cx: &mut TestAppContext) {}
        #[test]
        #[ignore = \"plus tard\"]
        fn skipped() {}
        fn helper() {}
        #[ignore = \"une raison sur
            deux lignes\"]
        #[test]
        fn split() {}
        #[test]
        #[cfg_attr(unix, ignore)]
        fn conditional() {}
        // #[test] fn commented() {}
    ";
    assert!(declares(source, "kept"));
    assert!(declares(source, "on_screen"));
    for name in [
        "skipped",
        "helper",
        "split",
        "conditional",
        "commented",
        "absent",
        "kep",
    ] {
        assert!(!declares(source, name), "{name}");
    }
}
