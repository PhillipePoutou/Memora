//! Saisie rapide du cours (MJ-COURSE-002). Données fictives seulement.
mod common;

use common::TempDb;
use memora::domain::capacity::NaiveDate;
use memora::{
    domain::{
        course::{ChapterDetails, CourseDetails, NotionDetails},
        cycle::{CycleState, Target},
        new_course::{ChapterChoice, NewCourse},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{Error, courses, new_course::*, profiles, subjects},
};
use rusqlite::Connection;

/// Lundi 21 décembre 2026 à 23 h 30 UTC.
const LATE_MONDAY: i64 = 1_797_895_800;

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn student_in(store: &Store, zone: &str) -> (ProfileId, SubjectId) {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: zone.parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let subject = SubjectDetails::new("Mathématiques", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    (owner, subject)
}

fn student(store: &Store) -> (ProfileId, SubjectId) {
    student_in(store, "Europe/Paris")
}

/// Brouillon rempli avec le strict nécessaire.
fn filled(store: &Store, owner: &ProfileId, subject: &SubjectId, chapter: &str) -> NewCourse {
    NewCourse {
        subject: Some(subject.clone()),
        chapter: ChapterChoice::Titled(chapter.into()),
        ..draft(store, owner, LATE_MONDAY).unwrap()
    }
}

/// Nombre de chapitres, cours, notions, cycles et saisies abouties.
fn rows(db: &TempDb) -> [i64; 5] {
    let db = Connection::open(db.path()).unwrap();
    [
        "chapters",
        "courses",
        "notions",
        "cycles",
        "course_requests",
    ]
    .map(|table| {
        let count = format!("SELECT count(*) FROM {table}");
        db.query_row(&count, [], |r| r.get(0)).unwrap()
    })
}

#[test]
fn the_draft_is_dated_today_in_the_profile_time_zone() {
    let db = TempDb::new("draft-date");
    let store = Store::open(db.path()).unwrap();
    for (zone, today) in [
        ("Europe/Paris", "2026-12-22"),
        ("America/Guadeloupe", "2026-12-21"),
    ] {
        let (owner, _) = student_in(&store, zone);
        let form = draft(&store, &owner, LATE_MONDAY).unwrap();
        assert_eq!(form.course, CourseDetails::new(date(today)), "{zone}");
        assert_eq!(form.subject, None);
        assert_eq!(form.chapter, ChapterChoice::Titled(String::new()));
        assert_eq!(form.notions, []);
    }
    assert_eq!(
        draft(&store, &ProfileId::new("inconnu"), LATE_MONDAY),
        Err(Error::NotFound)
    );
}

#[test]
fn subject_and_chapter_alone_create_the_course_and_its_j0() {
    let db = TempDb::new("draft-minimal");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let form = filled(&store, &owner, &maths, " Fractions ");
    let created = submit(&store, &owner, form).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    let course = courses::course(&store, &owner, &created.course.id).unwrap();
    assert_eq!(course, created.course);
    let chapter = courses::chapter(&store, &owner, &course.chapter_id).unwrap();
    assert_eq!(chapter.subject_id, maths);
    assert_eq!(chapter.details, ChapterDetails::new("Fractions"));
    // Le chapitre sert de titre de repli.
    assert_eq!(course.details.title, None);
    assert_eq!(course.details.title_in(&chapter.details), "Fractions");
    assert_eq!(course.details.description, None);
    assert_eq!(course.details.deadline, None);
    let target = Target::Course(course.id);
    assert_eq!(
        courses::cycles(&store, &owner, &target),
        Ok(vec![created.cycle.clone()])
    );
    assert_eq!(created.cycle.start, date("2026-12-22"));
    assert_eq!(created.cycle.state, CycleState::Active);
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);
}

#[test]
fn optional_fields_and_a_changed_date_are_kept() {
    let db = TempDb::new("draft-optional");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut form = filled(&store, &owner, &maths, "Fractions");
    form.course = CourseDetails {
        title: Some("Sommes".into()),
        description: Some("Même dénominateur".into()),
        date: date("2026-12-18"),
        deadline: Some(date("2027-01-08")),
    };
    let difficult = NotionDetails {
        difficult: true,
        ..NotionDetails::new("Produit")
    };
    form.notions = vec![NotionDetails::new("Somme"), difficult];
    let created = submit(&store, &owner, form.clone()).unwrap();

    assert_eq!(created.course.details, form.course);
    assert_eq!(created.cycle.start, date("2026-12-18"));
    let notions = courses::notions(&store, &owner, &created.course.id).unwrap();
    let saved: Vec<_> = notions.into_iter().map(|n| n.details).collect();
    assert_eq!(saved, form.notions);
    // Aucun cycle pour le chapitre ni pour les notions : rien n'a été choisi.
    assert_eq!(rows(&db), [1, 1, 2, 1, 1]);

    // L'échéance se corrige comme le reste du cours.
    let details = CourseDetails {
        deadline: None,
        ..created.course.details
    };
    let (id, version) = (&created.course.id, created.course.version);
    let updated = courses::update_course(&store, &owner, id, version, details.clone()).unwrap();
    assert_eq!((updated.details, updated.version), (details, version + 1));
}

#[test]
fn an_existing_chapter_is_reused_by_choice_or_by_title() {
    let db = TempDb::new("draft-chapter");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let details = ChapterDetails {
        title: "Théorème de Thalès".into(),
        description: Some("Géométrie".into()),
    };
    let chapter = courses::create_chapter(&store, &owner, &maths, details).unwrap();

    let typed = filled(&store, &owner, &maths, "  THÉORÈME de   thalès ");
    let by_title = submit(&store, &owner, typed).unwrap();
    let mut chosen = filled(&store, &owner, &maths, "");
    chosen.chapter = ChapterChoice::Existing(chapter.id.clone());
    chosen.course.date = date("2026-12-24");
    let by_choice = submit(&store, &owner, chosen).unwrap();

    assert_eq!(by_title.course.chapter_id, chapter.id);
    assert_eq!(by_choice.course.chapter_id, chapter.id);
    assert_ne!(by_title.cycle.id, by_choice.cycle.id);
    assert_eq!(courses::chapters(&store, &owner, &maths), Ok(vec![chapter]));
}

#[test]
fn submitting_twice_duplicates_nothing() {
    let db = TempDb::new("draft-twice");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut form = filled(&store, &owner, &maths, "Fractions");
    form.notions = vec![NotionDetails::new("Somme")];
    let first = submit(&store, &owner, form.clone()).unwrap();
    assert_eq!(submit(&store, &owner, form.clone()), Ok(first.clone()));
    drop(store);

    // Reprise après redémarrage, et même après un changement du contenu envoyé.
    let store = Store::open(db.path()).unwrap();
    form.course.date = date("2027-01-04");
    assert_eq!(submit(&store, &owner, form), Ok(first));
    assert_eq!(rows(&db), [1, 1, 1, 1, 1]);
}

#[test]
fn simultaneous_submissions_create_one_course() {
    let db = TempDb::new("draft-race");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let form = filled(&store, &owner, &maths, "Fractions");
    // Deux fenêtres, chacune avec sa connexion.
    let windows = [store, Store::open(db.path()).unwrap()];
    let start = std::sync::Barrier::new(windows.len());
    let results: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = windows
            .into_iter()
            .map(|window| {
                let (owner, form, start) = (&owner, form.clone(), &start);
                scope.spawn(move || {
                    start.wait();
                    submit(&window, owner, form)
                })
            })
            .collect();
        running.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(results[0].is_ok(), "{:?}", results[0]);
    assert_eq!(results[0], results[1]);
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);
}

/// Deux formulaires distincts pour le même cours : le second est un doublon.
#[test]
fn a_second_form_for_the_same_course_is_refused() {
    let db = TempDb::new("draft-duplicate");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let first = filled(&store, &owner, &maths, "Fractions");
    let second = filled(&store, &owner, &maths, "fractions");
    assert_ne!(first.key, second.key);
    submit(&store, &owner, first).unwrap();
    assert_eq!(
        submit(&store, &owner, second),
        Err(Error::Invalid(Invalid::DuplicateCourse))
    );
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);
}

#[test]
fn a_cancelled_form_creates_nothing() {
    let db = TempDb::new("draft-cancel");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut form = filled(&store, &owner, &maths, "Fractions");
    form.course.description = Some("Abandonnée".into());
    form.notions = vec![NotionDetails::new("Somme")];
    drop(form);
    assert_eq!(rows(&db), [0; 5]);
}

#[test]
fn a_refused_form_writes_nothing_and_can_be_corrected() {
    let db = TempDb::new("draft-refused");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let form = filled(&store, &owner, &maths, "Fractions");
    let refused = |change: fn(&mut NewCourse)| {
        let mut wrong = form.clone();
        change(&mut wrong);
        submit(&store, &owner, wrong).unwrap_err()
    };
    for (error, cause) in [
        (refused(|f| f.subject = None), Invalid::MissingSubject),
        (
            refused(|f| f.chapter = ChapterChoice::Titled("  ".into())),
            Invalid::EmptyChapterTitle,
        ),
        (
            refused(|f| f.course.date = date("+10000-01-01")),
            Invalid::Date,
        ),
        (
            refused(|f| f.course.deadline = Some(date("2026-12-21"))),
            Invalid::Deadline,
        ),
        (
            refused(|f| f.notions = vec![NotionDetails::new(" ")]),
            Invalid::EmptyNotionTitle,
        ),
        // Refusé après la création du chapitre et du cours, annulés avec lui.
        (
            refused(|f| f.notions = vec![NotionDetails::new("Somme"), NotionDetails::new("somme")]),
            Invalid::DuplicateNotion,
        ),
    ] {
        assert_eq!(error, Error::Invalid(cause));
        assert_eq!(rows(&db), [0; 5], "{cause}");
    }
    assert!(submit(&store, &owner, form).is_ok());
}

#[test]
fn a_failed_j0_cancels_the_course() {
    // La panne frappe le J0, puis l'enregistrement de la clé, dernière écriture.
    for table in ["cycles", "course_requests"] {
        let db = TempDb::new(&format!("draft-failure-{table}"));
        let store = Store::open(db.path()).unwrap();
        let (owner, maths) = student(&store);
        let mut form = filled(&store, &owner, &maths, "Fractions");
        form.notions = vec![NotionDetails::new("Somme")];
        let damaged = Connection::open(db.path()).unwrap();
        damaged
            .execute_batch(&format!(
                "CREATE TRIGGER panne BEFORE INSERT ON {table}
                 BEGIN SELECT RAISE(ABORT, 'panne'); END"
            ))
            .unwrap();
        let failed = submit(&store, &owner, form.clone());
        assert!(matches!(failed, Err(Error::Storage(_))), "{failed:?}");
        assert_eq!(rows(&db), [0; 5], "panne sur {table}");

        damaged.execute_batch("DROP TRIGGER panne").unwrap();
        assert!(submit(&store, &owner, form).is_ok());
        assert_eq!(rows(&db), [1, 1, 1, 1, 1]);
    }
}

/// T16 : ni la matière, ni le chapitre, ni la clé d'un autre profil.
#[test]
fn another_profile_is_out_of_reach() {
    let db = TempDb::new("draft-owner");
    let store = Store::open(db.path()).unwrap();
    let (a, maths) = student(&store);
    let (b, other) = student(&store);
    let form = filled(&store, &a, &maths, "Fractions");
    let created = submit(&store, &a, form.clone()).unwrap();

    assert_eq!(submit(&store, &b, form.clone()), Err(Error::NotFound));
    for (subject, chapter) in [
        (
            &other,
            ChapterChoice::Existing(created.course.chapter_id.clone()),
        ),
        (&maths, ChapterChoice::Titled("Fractions".into())),
    ] {
        let mut forged = filled(&store, &b, subject, "");
        forged.chapter = chapter;
        assert_eq!(submit(&store, &b, forged), Err(Error::NotFound));
    }
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);

    // La même clé, employée par B, ne rend jamais le cours de A.
    let own = NewCourse {
        subject: Some(other),
        ..form
    };
    let second = submit(&store, &b, own).unwrap();
    assert_ne!(second.course.id, created.course.id);
    assert_eq!(rows(&db), [2, 2, 0, 2, 2]);
}

/// Un chapitre choisi doit appartenir à la matière choisie.
#[test]
fn a_chapter_of_another_subject_is_refused() {
    let db = TempDb::new("draft-subject");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let history = SubjectDetails::new("Histoire", PALETTE[1]);
    let history = subjects::create(&store, &owner, history).unwrap().id;
    let details = ChapterDetails::new("Fractions");
    let chapter = courses::create_chapter(&store, &owner, &maths, details).unwrap();
    let mut form = filled(&store, &owner, &history, "");
    form.chapter = ChapterChoice::Existing(chapter.id);
    assert_eq!(submit(&store, &owner, form), Err(Error::NotFound));
    assert_eq!(rows(&db), [1, 0, 0, 0, 0]);
}
