mod common;

use common::TempDb;
use memora::{
    domain::{
        preferences::{CardSize, Preferences, Theme},
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
        today::{Surface, visible_capacity},
    },
    storage::Store,
    usecases::{
        Error,
        profiles::{Profiles, create, program_history, switch, update},
    },
};

fn details(name: &str, program: Program) -> ProfileDetails {
    ProfileDetails {
        name: name.into(),
        program: Some(program),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    }
}

fn troisieme(name: &str) -> ProfileDetails {
    details(name, Program::College(CollegeGrade::Troisieme))
}

fn with_size(details: &ProfileDetails, card_size: CardSize) -> ProfileDetails {
    ProfileDetails {
        preferences: Preferences {
            card_size,
            ..details.preferences.clone()
        },
        ..details.clone()
    }
}

#[test]
fn each_profile_finds_its_preferences_after_restart_and_switch() {
    let db = TempDb::new("preferences");
    let store = Store::open(db.path()).unwrap();
    assert_eq!(store.active().unwrap(), None);
    let a = create(&store, with_size(&troisieme("A"), CardSize::Large)).unwrap();
    let b = create(&store, troisieme("B")).unwrap();
    assert_eq!(b.details.preferences.card_size, CardSize::Standard);
    assert_eq!(b.details.preferences.theme, Theme::Dark);
    let b = update(
        &store,
        &b.id,
        b.version,
        with_size(&b.details, CardSize::Compact),
    )
    .unwrap();
    switch(&store, &a.id).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(store.active().unwrap(), Some(a.id.clone()));
    assert_eq!(switch(&store, &b.id).unwrap(), b);
    assert_eq!(store.active().unwrap(), Some(b.id.clone()));
    assert_eq!(switch(&store, &a.id).unwrap(), a);
    let listed = store.list().unwrap();
    let listed: Vec<_> = listed.iter().map(|p| (&p.id, p.name.as_str())).collect();
    assert_eq!(listed, [(&a.id, "A"), (&b.id, "B")]);
}

#[test]
fn preview_follows_the_size_without_touching_the_profile() {
    let db = TempDb::new("preview");
    let store = Store::open(db.path()).unwrap();
    let profile = create(&store, troisieme("Élève")).unwrap();
    let screen = Surface {
        width: 1280,
        height: 720,
        brain_diameter: 420,
    };
    let announced = CardSize::ALL.map(|size| visible_capacity(screen, size));
    assert!(announced[0] > announced[1] && announced[1] > announced[2]);
    assert_eq!(store.load(&profile.id).unwrap(), Some(profile));
}

#[test]
fn changing_level_keeps_the_profile_and_its_past_programs() {
    let db = TempDb::new("level");
    let store = Store::open(db.path()).unwrap();
    let a = create(&store, troisieme("A")).unwrap();
    let b = create(&store, troisieme("B")).unwrap();
    let seconde = Program::Lycee {
        grade: LyceeGrade::Seconde,
        track: Some(LyceeTrack::Generale),
        specialties: vec![],
    };
    let moved = update(&store, &a.id, a.version, details("A", seconde.clone())).unwrap();
    assert_eq!(
        (&moved.id, moved.created_utc, moved.version),
        (&a.id, a.created_utc, a.version + 1)
    );
    // Un autre réglage n'ajoute pas de programme.
    update(
        &store,
        &a.id,
        moved.version,
        with_size(&moved.details, CardSize::Large),
    )
    .unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    let programs = |id| -> Vec<Program> {
        let history = program_history(&store, id).unwrap();
        history.into_iter().map(|period| period.program).collect()
    };
    let troisieme = Program::College(CollegeGrade::Troisieme);
    assert_eq!(programs(&a.id), [troisieme.clone(), seconde]);
    assert_eq!(programs(&b.id), [troisieme]);
    assert_eq!(store.load(&b.id).unwrap(), Some(b));
}

/// Aucun cas d'usage local ne reçoit de session : ni compte ni connexion requis.
#[test]
fn student_profile_needs_no_establishment() {
    let db = TempDb::new("student");
    let store = Store::open(db.path()).unwrap();
    let program = Program::Medicine(MedicineStage::Pass);
    let student = create(&store, details("Étudiant", program)).unwrap();
    assert_eq!(student.details.establishment, None);
    assert_eq!(switch(&store, &student.id).unwrap(), student);
    let larger = with_size(&student.details, CardSize::Large);
    let saved = update(&store, &student.id, student.version, larger).unwrap();
    assert_eq!(store.load(&student.id).unwrap(), Some(saved));
}

#[test]
fn input_is_cleaned_or_refused_without_writing() {
    let db = TempDb::new("input");
    let store = Store::open(db.path()).unwrap();
    let other = |course: &str| Program::Other {
        course: course.into(),
        year: Some(" ".into()),
        modules: vec![" Droit ".into(), "".into(), "Droit".into()],
    };
    for (refused, cause) in [
        (troisieme("  "), Invalid::EmptyName),
        (
            ProfileDetails {
                program: None,
                ..troisieme("Élève")
            },
            Invalid::MissingProgram,
        ),
        (details("Élève", other(" ")), Invalid::EmptyCourse),
        (
            details("Élève", Program::Medicine(MedicineStage::Year(0))),
            Invalid::StudyYear,
        ),
    ] {
        assert_eq!(create(&store, refused), Err(Error::Invalid(cause)));
    }
    assert_eq!(store.list().unwrap(), []);

    let cleaned = create(
        &store,
        ProfileDetails {
            establishment: Some(" ".into()),
            ..details(" Élève ", other(" Licence "))
        },
    )
    .unwrap();
    assert_eq!(cleaned.details.name, "Élève");
    assert_eq!(cleaned.details.establishment, None);
    assert_eq!(
        cleaned.details.program,
        Some(Program::Other {
            course: "Licence".into(),
            year: None,
            modules: vec!["Droit".into()],
        })
    );
    let erased = ProfileDetails {
        program: None,
        ..cleaned.details.clone()
    };
    assert_eq!(
        update(&store, &cleaned.id, cleaned.version, erased),
        Err(Error::Invalid(Invalid::MissingProgram))
    );
    assert_eq!(store.load(&cleaned.id).unwrap(), Some(cleaned));
}

#[test]
fn stale_or_unknown_profile_is_refused() {
    let db = TempDb::new("conflict");
    let store = Store::open(db.path()).unwrap();
    let elsewhere = Store::open(db.path()).unwrap();
    let read = create(&store, troisieme("Élève")).unwrap();
    switch(&store, &read.id).unwrap();
    let saved = update(&elsewhere, &read.id, read.version, troisieme("Premier")).unwrap();
    assert_eq!(
        update(&store, &read.id, read.version, troisieme("Second")),
        Err(Error::Conflict)
    );
    // Renvoyer la même saisie ne crée pas de nouvelle version.
    let again = update(&store, &saved.id, saved.version, saved.details.clone());
    assert_eq!(again.as_ref(), Ok(&saved));

    let unknown = ProfileId::new("inconnu");
    assert_eq!(switch(&store, &unknown), Err(Error::NotFound));
    assert_eq!(program_history(&store, &unknown), Err(Error::NotFound));
    assert_eq!(
        update(&store, &unknown, 1, troisieme("Élève")),
        Err(Error::NotFound)
    );
    assert_eq!(store.active().unwrap(), Some(saved.id));
}
