//! Confidentialité du stockage local (MJ-PRIV-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        color::Color,
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{LyceeGrade, Program},
        subject::SubjectDetails,
    },
    storage::{Store, StoreError},
    usecases::{
        Error,
        profiles::{Profiles, create, program_history, switch, update},
        subjects,
    },
};
use rusqlite::Connection;
use std::{
    fmt::{Debug, Display},
    path::PathBuf,
};

/// Marque placée dans chaque texte saisi, à ne retrouver dans aucune erreur.
const MARK: &str = "ZZFICTIF";

fn marked(who: &str) -> ProfileDetails {
    ProfileDetails {
        name: format!("{MARK} {who}"),
        program: Some(Program::Lycee {
            grade: LyceeGrade::Terminale,
            track: None,
            specialties: vec![format!("{MARK} spécialité {who}")],
        }),
        establishment: Some(format!("{MARK} lycée {who}")),
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    }
}

/// Un message part dans un journal ou un rapport par `Display` ou par `Debug`.
fn assert_silent(error: &(impl Debug + Display), secret: &str) {
    for text in [format!("{error}"), format!("{error:?}")] {
        assert!(!text.contains(secret), "donnée révélée : {text}");
    }
}

/// T16, part locale : seul l'identifiant exact ouvre un profil.
#[test]
fn a_forged_identifier_reaches_no_profile() {
    let db = TempDb::new("forged");
    let store = Store::open(db.path()).unwrap();
    let a = create(&store, marked("A")).unwrap();
    let b = create(&store, marked("B")).unwrap();
    switch(&store, &b.id).unwrap();
    let id = a.id.as_str();
    for forged in [
        String::new(),
        "%".into(),
        "_".repeat(id.len()),
        format!("{id} "),
        format!("{}%", &id[..8]),
        format!("{id}' OR '1'='1"),
        a.details.name.clone(),
    ] {
        let forged = ProfileId::new(forged);
        assert_eq!(store.load(&forged), Ok(None));
        assert_eq!(program_history(&store, &forged), Err(Error::NotFound));
        assert_eq!(switch(&store, &forged), Err(Error::NotFound));
        assert_eq!(
            update(&store, &forged, a.version, marked("C")),
            Err(Error::NotFound)
        );
    }
    assert_eq!(store.active(), Ok(Some(b.id.clone())));
    assert_eq!(store.load(&a.id), Ok(Some(a)));
    assert_eq!(store.load(&b.id), Ok(Some(b)));
}

/// Règle de l'ADR 001, vérifiée aussi pour les tables des migrations à venir.
/// Une relation sans clé étrangère déclarée échappe à ce test. Une table virtuelle
/// (index de recherche) y échoue : l'exempter ici après avoir vérifié son accès. Exemptées :
/// les suites d'une suppression (#130), qui ne portent aucun contenu (`tests/removal.rs`).
#[test]
fn every_table_belongs_to_a_profile() {
    let db = TempDb::new("owner");
    drop(Store::open(db.path()).unwrap());
    let db = Connection::open(db.path()).unwrap();
    let names = |sql: &str, table: &str| -> Vec<String> {
        let mut statement = db.prepare(sql).unwrap();
        let rows = statement.query_map([table], |r| r.get(0)).unwrap();
        rows.map(|name| name.unwrap()).collect()
    };
    let tables = names(
        "SELECT name FROM sqlite_schema
         WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name <> ?
             AND name NOT IN ('profile_removals', 'orphan_erasures')",
        "profiles",
    );
    assert!(!tables.is_empty());
    for table in tables {
        let owner = names(
            "SELECT name FROM pragma_table_info(?) WHERE name = 'profile_id' AND \"notnull\"",
            &table,
        );
        assert_eq!(owner, ["profile_id"], "{table} sans propriétaire");
        let links = names(
            "SELECT DISTINCT \"table\" FROM pragma_foreign_key_list(?)",
            &table,
        );
        assert!(!links.is_empty(), "{table} n'est rattachée à aucun profil");
        // Une relation sans le propriétaire pourrait relier deux profils.
        let unowned = names(
            "SELECT \"table\" FROM pragma_foreign_key_list(?) GROUP BY id, \"table\"
             HAVING NOT max(\"from\" = 'profile_id'
                 AND (\"to\" = 'profile_id' OR (\"table\" = 'profiles' AND \"to\" = 'id')))",
            &table,
        );
        assert_eq!(unowned, [""; 0], "relation de {table} sans propriétaire");
    }
}

#[test]
fn errors_never_repeat_what_the_student_typed() {
    let db = TempDb::new("errors");
    let store = Store::open(db.path()).unwrap();
    let profile = create(&store, marked("A")).unwrap();

    let refused = ProfileDetails {
        name: " ".into(),
        ..marked("B")
    };
    // Sans passer par le cas d'usage, pour atteindre la contrainte de la base.
    assert_silent(&store.insert(&refused).unwrap_err(), MARK);
    assert_silent(&create(&store, refused).unwrap_err(), MARK);
    let stale = update(&store, &profile.id, profile.version + 1, marked("B"));
    assert_silent(&stale.unwrap_err(), MARK);
    let unknown = ProfileId::new(MARK);
    assert_silent(&switch(&store, &unknown).unwrap_err(), MARK);

    // Le nom de l'enseignant est la donnée d'un tiers.
    let subject = SubjectDetails {
        teacher: Some(format!("{MARK} enseignant")),
        ..SubjectDetails::new(MARK, Color::rgb(0, 0, 0))
    };
    let saved = subjects::create(&store, &profile.id, subject.clone()).unwrap();
    let twice = subjects::create(&store, &profile.id, subject);
    assert_silent(&twice.unwrap_err(), MARK);
    let color = subjects::recolor(&store, &profile.id, &saved.id, saved.version, MARK);
    assert_silent(&color.unwrap_err(), MARK);

    let damaged = Connection::open(db.path()).unwrap();
    for damage in [
        "UPDATE profiles SET time_zone = 'ZZFICTIF'",
        "UPDATE profiles SET time_zone = 'Europe/Paris', name = CAST('ZZFICTIF' AS BLOB)",
        "UPDATE profiles SET name = CAST(x'5A5A46494354494646' AS TEXT) || CAST(x'FF' AS TEXT)",
        "UPDATE profiles SET name = 'ZZFICTIF'; UPDATE profile_programs SET kind = 'ZZFICTIF'",
        "ALTER TABLE profile_programs RENAME TO moved",
    ] {
        damaged.execute_batch(damage).unwrap();
        assert_silent(&store.load(&profile.id).unwrap_err(), MARK);
    }
}

/// Le chemin de la base contient souvent le nom de l'élève, par son compte système.
#[test]
fn opening_error_hides_the_path() {
    let db = TempDb::new("path");
    let missing = db.path().with_file_name(MARK).join("memora.sqlite");
    assert_silent(&Store::open(missing).err().unwrap(), MARK);
    // L'erreur d'origine donne ici le chemin en octets : comparer à une erreur vide.
    let invalid = db.path().with_file_name(format!("{MARK}\0"));
    let hidden = StoreError::Sqlite(rusqlite::Error::InvalidPath(PathBuf::new()));
    assert_eq!(Store::open(invalid).err(), Some(hidden));
}
