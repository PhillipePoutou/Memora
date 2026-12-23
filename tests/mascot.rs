//! Réglage de la mascotte (MJ-DESIGN-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        backup::{OnDuplicate, Pictures},
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
    },
    storage::{Store, StoreError},
    usecases::{Error, backup, mascot, profiles},
};

fn profile(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Default::default(),
    };
    profiles::create(store, details).unwrap().id
}

#[test]
fn the_mascot_is_shown_at_first_and_each_profile_keeps_its_own_choice() {
    let db = TempDb::new("mascot");
    let store = Store::open(db.path()).unwrap();
    let (a, b) = (profile(&store, "A"), profile(&store, "B"));
    assert_eq!(mascot::shown(&store, &a), Ok(true));
    mascot::show(&store, &a, false).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(mascot::shown(&store, &a), Ok(false));
    assert_eq!(mascot::shown(&store, &b), Ok(true));
    // Un autre réglage du profil ne la ramène pas.
    let read = profiles::Profiles::load(&store, &a).unwrap().unwrap();
    let mut details = read.details.clone();
    details.name = "Autre nom".into();
    profiles::update(&store, &a, read.version, details).unwrap();
    assert_eq!(mascot::shown(&store, &a), Ok(false));
    mascot::show(&store, &a, true).unwrap();
    assert_eq!(mascot::shown(&store, &a), Ok(true));

    let unknown = ProfileId::new("inconnu");
    assert_eq!(mascot::shown(&store, &unknown), Err(Error::NotFound));
    assert_eq!(mascot::show(&store, &unknown, false), Err(Error::NotFound));
}

#[test]
fn an_unreadable_choice_does_not_block() {
    let db = TempDb::new("mascot-unreadable");
    let store = Store::open(db.path()).unwrap();
    let owner = profile(&store, "A");
    mascot::show(&store, &owner, false).unwrap();
    rusqlite::Connection::open(db.path())
        .unwrap()
        .execute("UPDATE profile_preferences SET value = 'peut-être'", [])
        .unwrap();
    assert_eq!(mascot::shown(&store, &owner), Ok(true));
}

/// Même schéma : une archive d'avant ce réglage se restaure, mascotte montrée.
#[test]
fn the_choice_travels_without_a_new_schema() {
    for hidden in [true, false] {
        let (first, second) = (TempDb::new("mascot-from"), TempDb::new("mascot-to"));
        let source = Store::open(first.path()).unwrap();
        let owner = profile(&source, "Élève");
        if hidden {
            mascot::show(&source, &owner, false).unwrap();
        }
        let file = first
            .path()
            .with_file_name(format!("mascotte-{hidden}.memora"));
        backup::export(&source, &owner, 1_797_854_400, Pictures::Included, &file).unwrap();

        let target = Store::open(second.path()).unwrap();
        let mut archive = backup::open::<StoreError>(&file).unwrap();
        let restored = backup::restore(&target, &mut archive, OnDuplicate::Refuse).unwrap();
        assert_eq!(mascot::shown(&target, &restored.id), Ok(!hidden));
    }
}
