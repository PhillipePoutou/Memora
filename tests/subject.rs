mod common;

use common::TempDb;
use memora::{
    domain::{
        preferences::Preferences,
        profile::{Invalid, Profile, ProfileDetails, ProfileId},
        program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
        subject::{
            Coefficient, Difficulty, IconId, PALETTE, SubjectDetails, SubjectId, name_key,
            suggested_names,
        },
    },
    storage::Store,
    usecases::{
        Error,
        profiles::{self, Profiles},
        subjects::{Subjects, create, get, list, recolor, suggestions, update},
    },
};

fn profile(store: &Store, program: Program) -> Profile {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(program),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap()
}

fn troisieme(store: &Store) -> ProfileId {
    profile(store, Program::College(CollegeGrade::Troisieme)).id
}

fn subject(name: &str) -> SubjectDetails {
    SubjectDetails::new(name, "#4338CA".parse().unwrap())
}

#[test]
fn a_renamed_and_recolored_subject_keeps_its_identifier_after_restart() {
    let db = TempDb::new("subject-restart");
    let store = Store::open(db.path()).unwrap();
    let owner = troisieme(&store);
    let details = SubjectDetails {
        icon: "calculator".parse().unwrap(),
        teacher: Some("Mme Martin".into()),
        coefficient: Coefficient::from_hundredths(350).unwrap(),
        difficulty: Some(Difficulty::new(4).unwrap()),
        ..subject("Maths")
    };
    let created = create(&store, &owner, details.clone()).unwrap();
    assert_eq!(created.details, details);
    let renamed = SubjectDetails {
        name: "Mathématiques".into(),
        ..details
    };
    let renamed = update(&store, &owner, &created.id, created.version, renamed).unwrap();
    let saved = recolor(&store, &owner, &created.id, renamed.version, "ff7468").unwrap();
    assert_eq!(
        (&saved.id, saved.created_utc, saved.version),
        (&created.id, created.created_utc, created.version + 2)
    );
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(get(&store, &owner, &created.id), Ok(saved.clone()));
    assert_eq!(list(&store, &owner), Ok(vec![saved.clone()]));
    assert_eq!(saved.details.name, "Mathématiques");
    assert_eq!(saved.details.color.to_string(), "#FF7468");
}

#[test]
fn an_invalid_color_keeps_the_last_valid_one() {
    let db = TempDb::new("subject-color");
    let store = Store::open(db.path()).unwrap();
    let owner = troisieme(&store);
    let created = create(&store, &owner, subject("SVT")).unwrap();
    let valid = recolor(&store, &owner, &created.id, created.version, "#0F8B8D").unwrap();
    for refused in ["", "#FFF", "#12345G", "bleu", "#0F8B8D00"] {
        assert_eq!(
            recolor(&store, &owner, &valid.id, valid.version, refused),
            Err(Error::Invalid(Invalid::Color))
        );
    }
    assert_eq!(get(&store, &owner, &valid.id), Ok(valid));
}

#[test]
fn coefficient_and_difficulty_are_independent_and_bounded() {
    let db = TempDb::new("subject-coefficient");
    let store = Store::open(db.path()).unwrap();
    let owner = troisieme(&store);
    let created = create(&store, &owner, subject("Anglais")).unwrap();
    assert_eq!(created.details.coefficient.hundredths(), 100);
    assert_eq!(created.details.difficulty, None);
    let heavier = SubjectDetails {
        coefficient: Coefficient::from_hundredths(1600).unwrap(),
        ..created.details.clone()
    };
    let heavier = update(&store, &owner, &created.id, created.version, heavier).unwrap();
    assert_eq!(heavier.details.difficulty, None);
    let harder = SubjectDetails {
        difficulty: Some(Difficulty::new(5).unwrap()),
        ..heavier.details.clone()
    };
    let harder = update(&store, &owner, &created.id, heavier.version, harder).unwrap();
    assert_eq!(harder.details.coefficient, heavier.details.coefficient);

    for refused in [0, 10_001, u32::MAX] {
        assert_eq!(
            Coefficient::from_hundredths(refused),
            Err(Invalid::Coefficient)
        );
    }
    for refused in [0, 6] {
        assert_eq!(Difficulty::new(refused), Err(Invalid::Difficulty));
    }
    for refused in ["", "Calculatrice", "a b", &"a".repeat(65)] {
        assert_eq!(refused.parse::<IconId>(), Err(Invalid::Icon));
    }
}

#[test]
fn names_are_cleaned_and_not_repeated_in_a_profile() {
    let db = TempDb::new("subject-names");
    let store = Store::open(db.path()).unwrap();
    let owner = troisieme(&store);
    let maths = create(&store, &owner, subject("  Éducation   musicale ")).unwrap();
    assert_eq!(maths.details.name, "Éducation musicale");
    assert_eq!(
        create(&store, &owner, subject("  ")),
        Err(Error::Invalid(Invalid::EmptySubjectName))
    );
    assert_eq!(
        create(&store, &owner, subject("éducation MUSICALE")),
        Err(Error::Invalid(Invalid::DuplicateSubject))
    );
    // Accents décomposés, comme après certains copier-coller.
    assert_eq!(
        create(&store, &owner, subject("E\u{301}ducation musicale")),
        Err(Error::Invalid(Invalid::DuplicateSubject))
    );
    for invisible in ["\u{200B}", "\0", "\u{200D}", "\u{FEFF} \u{2060}"] {
        assert_eq!(
            create(&store, &owner, subject(invisible)),
            Err(Error::Invalid(Invalid::EmptySubjectName))
        );
    }
    let other = create(&store, &owner, subject("La\0tin\u{200B}")).unwrap();
    assert_eq!(other.details.name, "Latin");
    assert_eq!(name_key("E\u{200B}\u{301}cole"), "\u{e9}cole");
    assert_eq!(
        update(
            &store,
            &owner,
            &other.id,
            other.version,
            maths.details.clone()
        ),
        Err(Error::Invalid(Invalid::DuplicateSubject))
    );
    // Corriger la casse de son propre nom reste permis.
    let upper = subject("LATIN");
    assert!(update(&store, &owner, &other.id, other.version, upper).is_ok());
    assert_eq!(list(&store, &owner).unwrap().len(), 2);
}

#[test]
fn subjects_stay_within_their_profile() {
    let db = TempDb::new("subject-owner");
    let store = Store::open(db.path()).unwrap();
    let (a, b) = (troisieme(&store), troisieme(&store));
    let of_a = create(&store, &a, subject("Maths")).unwrap();
    // Le même nom est libre dans un autre profil.
    let of_b = create(&store, &b, subject("Maths")).unwrap();
    assert_ne!(of_a.id, of_b.id);
    assert_eq!(get(&store, &b, &of_a.id), Err(Error::NotFound));
    assert_eq!(
        update(&store, &b, &of_a.id, of_a.version, subject("Volée")),
        Err(Error::NotFound)
    );
    assert_eq!(
        recolor(&store, &b, &of_a.id, of_a.version, "#000000"),
        Err(Error::NotFound)
    );
    assert_eq!(list(&store, &a), Ok(vec![of_a]));
    assert_eq!(list(&store, &b), Ok(vec![of_b]));
}

#[test]
fn stale_or_unknown_writes_are_refused() {
    let db = TempDb::new("subject-conflict");
    let store = Store::open(db.path()).unwrap();
    let elsewhere = Store::open(db.path()).unwrap();
    let owner = troisieme(&store);
    let read = create(&store, &owner, subject("Maths")).unwrap();
    let saved = update(
        &elsewhere,
        &owner,
        &read.id,
        read.version,
        subject("Algèbre"),
    )
    .unwrap();
    assert_eq!(
        update(&store, &owner, &read.id, read.version, subject("Calcul")),
        Err(Error::Conflict)
    );
    assert_eq!(
        recolor(&store, &owner, &read.id, read.version, "#000000"),
        Err(Error::Conflict)
    );
    // Renvoyer la même saisie ne crée pas de nouvelle version.
    let again = update(
        &store,
        &owner,
        &saved.id,
        saved.version,
        saved.details.clone(),
    );
    assert_eq!(again.as_ref(), Ok(&saved));

    let unknown = ProfileId::new("inconnu");
    assert_eq!(
        create(&store, &unknown, subject("Maths")),
        Err(Error::NotFound)
    );
    assert_eq!(list(&store, &unknown), Err(Error::NotFound));
    assert_eq!(suggestions(&store, &unknown), Err(Error::NotFound));
    let missing = SubjectId::new("inconnue");
    assert_eq!(get(&store, &owner, &missing), Err(Error::NotFound));
    assert_eq!(store.load_subject(&owner, &read.id).unwrap(), Some(saved));
}

#[test]
fn suggestions_follow_the_level_without_writing_or_removing() {
    let db = TempDb::new("subject-suggestions");
    let store = Store::open(db.path()).unwrap();
    let student = profile(&store, Program::College(CollegeGrade::Sixieme));
    let proposed = suggestions(&store, &student.id).unwrap();
    assert!(proposed.iter().any(|s| s.name == "Sciences et technologie"));
    assert!(!proposed.iter().any(|s| s.name == "Philosophie"));
    assert_eq!(store.list_subjects(&student.id).unwrap(), Some(vec![]));

    let added = create(&store, &student.id, proposed[0].clone()).unwrap();
    let remaining = suggestions(&store, &student.id).unwrap();
    assert_eq!(remaining.len(), proposed.len() - 1);
    assert!(!remaining.iter().any(|s| s.name == added.details.name));

    let terminale = ProfileDetails {
        program: Some(Program::Lycee {
            grade: LyceeGrade::Terminale,
            track: Some(LyceeTrack::Generale),
            specialties: vec!["Mathématiques".into(), "NSI".into()],
        }),
        ..student.details.clone()
    };
    profiles::update(&store, &student.id, student.version, terminale).unwrap();
    let proposed = suggestions(&store, &student.id).unwrap();
    for expected in ["Philosophie", "Mathématiques", "NSI"] {
        assert!(proposed.iter().any(|s| s.name == expected), "{expected}");
    }
    assert_eq!(list(&store, &student.id), Ok(vec![added]));
    assert!(store.load(&student.id).unwrap().is_some());
}

#[test]
fn suggested_colors_avoid_those_already_worn() {
    let db = TempDb::new("subject-palette");
    let store = Store::open(db.path()).unwrap();
    let owner = troisieme(&store);
    // Même en sautant la première proposition tant que deux couleurs sont libres,
    // les huit premières matières diffèrent.
    let mut worn = Vec::new();
    for left in (1..=PALETTE.len()).rev() {
        let proposed = suggestions(&store, &owner).unwrap();
        let added = create(&store, &owner, proposed[usize::from(left > 1)].clone()).unwrap();
        let color = added.details.color;
        assert!(!worn.contains(&color), "{}", added.details.name);
        worn.push(color);
    }
}

#[test]
fn every_program_gets_distinct_suggestions() {
    let mut programs = CollegeGrade::ALL.map(Program::College).to_vec();
    for grade in LyceeGrade::ALL {
        for track in LyceeTrack::ALL.map(Some).into_iter().chain([None]) {
            programs.push(Program::Lycee {
                grade,
                track,
                specialties: vec!["histoire-géographie".into()],
            });
        }
    }
    programs.extend(
        [
            MedicineStage::Pass,
            MedicineStage::Las,
            MedicineStage::Year(3),
        ]
        .map(Program::Medicine),
    );
    for program in programs {
        let names = suggested_names(&program);
        let mut keys: Vec<String> = names.iter().map(|n| name_key(n)).collect();
        keys.sort();
        keys.dedup();
        assert!(
            !names.is_empty() && keys.len() == names.len(),
            "{program:?}"
        );
    }
    // Une autre filière ne propose que les modules déclarés.
    let other = Program::Other {
        course: "BTS".into(),
        year: None,
        modules: vec!["Droit".into(), "Gestion".into()],
    };
    assert_eq!(suggested_names(&other), ["Droit", "Gestion"]);
}
