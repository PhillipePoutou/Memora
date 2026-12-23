//! Réglages des sons (MJ-AUDIO-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        backup::{OnDuplicate, Pictures},
        profile::{ProfileDetails, ProfileId},
        sound::{SoundSettings, Volume},
    },
    storage::Store,
    usecases::{Error, backup, profiles, sounds},
};

fn profile(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(memora::domain::program::Program::College(
            memora::domain::program::CollegeGrade::Troisieme,
        )),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Default::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn chosen() -> SoundSettings {
    SoundSettings {
        enabled: true,
        volume: Volume::new(80).unwrap(),
    }
}

#[test]
fn sounds_start_off_and_quiet_and_each_profile_keeps_its_own() {
    let db = TempDb::new("sounds");
    let store = Store::open(db.path()).unwrap();
    let (a, b) = (profile(&store, "A"), profile(&store, "B"));
    let start = sounds::settings(&store, &a).unwrap();
    assert!(!start.enabled);
    assert_eq!(start.volume.percent(), 40);
    sounds::set(&store, &a, chosen()).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(sounds::settings(&store, &a), Ok(chosen()));
    assert_eq!(sounds::settings(&store, &b), Ok(SoundSettings::default()));
    let unknown = ProfileId::new("inconnu");
    assert_eq!(sounds::settings(&store, &unknown), Err(Error::NotFound));
    let refused = sounds::set(&store, &unknown, chosen());
    assert_eq!(refused, Err(Error::NotFound));
}

#[test]
fn a_volume_is_between_one_and_a_hundred() {
    assert_eq!(Volume::new(0), None);
    assert_eq!(Volume::new(101), None);
    assert!(
        Volume::STEPS
            .iter()
            .all(|v| Volume::new(v.percent()).is_some())
    );
    assert!(Volume::STEPS.contains(&Volume::default()));
}

#[test]
fn an_unreadable_setting_is_silent_rather_than_blocking() {
    let db = TempDb::new("sounds-unreadable");
    let store = Store::open(db.path()).unwrap();
    let owner = profile(&store, "A");
    sounds::set(&store, &owner, chosen()).unwrap();
    rusqlite::Connection::open(db.path())
        .unwrap()
        .execute("UPDATE profile_preferences SET value = 'peut-être'", [])
        .unwrap();
    assert_eq!(
        sounds::settings(&store, &owner),
        Ok(SoundSettings::default())
    );
}

#[test]
fn sound_settings_travel_without_a_new_schema() {
    let (first, second) = (TempDb::new("sounds-from"), TempDb::new("sounds-to"));
    let source = Store::open(first.path()).unwrap();
    let owner = profile(&source, "Élève");
    sounds::set(&source, &owner, chosen()).unwrap();
    let file = first.path().with_file_name("sons.memora");
    backup::export(&source, &owner, 1_797_854_400, Pictures::Included, &file).unwrap();

    let target = Store::open(second.path()).unwrap();
    let mut archive = backup::open::<memora::storage::StoreError>(&file).unwrap();
    let restored = backup::restore(&target, &mut archive, OnDuplicate::Refuse).unwrap();
    assert_eq!(sounds::settings(&target, &restored.id), Ok(chosen()));
}
