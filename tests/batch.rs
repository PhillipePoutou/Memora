//! Saisie groupée à confirmer (MJ-COURSE-004). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        batch::Line,
        course::{ChapterDetails, NotionDetails},
        engine::RuleVersion,
        new_course::{ChapterChoice, NewCourse},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
        timetable::{Hours, SlotDetails, Weekday},
    },
    storage::{Store, StoreError},
    usecases::{
        Error, batch, batch::Problem, courses, group, new_course, profiles, subjects, suggestions,
        timetable,
    },
};
use rusqlite::Connection;

/// Lundi 21 décembre 2026 à 10 h UTC.
const MONDAY: i64 = 1_797_847_200;

fn student(store: &Store) -> (ProfileId, SubjectId) {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let maths = subject(store, &owner, "Mathématiques", 0);
    (owner, maths)
}

fn subject(store: &Store, owner: &ProfileId, name: &str, color: usize) -> SubjectId {
    let details = SubjectDetails::new(name, PALETTE[color]);
    subjects::create(store, owner, details).unwrap().id
}

fn form(store: &Store, owner: &ProfileId, subject: &SubjectId, chapter: &str) -> NewCourse {
    NewCourse {
        subject: Some(subject.clone()),
        chapter: ChapterChoice::Titled(chapter.into()),
        ..new_course::draft(store, owner, MONDAY).unwrap()
    }
}

/// Ligne remplie et confirmée par l'élève.
fn line(store: &Store, owner: &ProfileId, subject: &SubjectId, chapter: &str) -> Line {
    Line {
        confirmed: true,
        ..Line::new(form(store, owner, subject, chapter))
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

fn refused(cause: Invalid) -> Option<Problem<StoreError>> {
    Some(Problem::Refused(Error::Invalid(cause)))
}

fn contents(lines: &[Line]) -> Vec<(NewCourse, bool)> {
    lines
        .iter()
        .map(|l| (l.form.clone(), l.confirmed))
        .collect()
}

/// Critère 1 : l'erreur d'une ligne laisse les autres et tout leur contenu.
#[test]
fn an_error_keeps_the_other_lines_and_their_content() {
    let db = TempDb::new("batch-error");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![
        line(&store, &owner, &maths, "Fractions"),
        line(&store, &owner, &maths, "  "),
        line(&store, &owner, &maths, "Puissances"),
    ];
    lines[1].form.course.description = Some("  À garder  ".into());
    lines[1].form.notions = vec![NotionDetails::new("Somme")];
    let before = contents(&lines);

    let problems = batch::submit(&store, &owner, &mut lines);
    assert_eq!(problems, [None, refused(Invalid::EmptyChapterTitle), None]);
    // La saisie reste telle que tapée, y compris sur la ligne en échec.
    assert_eq!(contents(&lines), before);
    assert!(lines[0].created.is_some());
    assert!(lines[1].created.is_none());
    assert!(lines[2].created.is_some());
    assert_eq!(rows(&db), [2, 2, 0, 2, 2]);
}

/// Critère 1, panne d'enregistrement au milieu de la liste.
#[test]
fn a_storage_failure_on_one_line_leaves_the_others() {
    let db = TempDb::new("batch-failure");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![
        line(&store, &owner, &maths, "Fractions"),
        line(&store, &owner, &maths, "Puissances"),
        line(&store, &owner, &maths, "Racines"),
    ];
    let damaged = Connection::open(db.path()).unwrap();
    damaged
        .execute_batch(
            "CREATE TRIGGER panne BEFORE INSERT ON chapters WHEN NEW.title = 'Puissances'
             BEGIN SELECT RAISE(ABORT, 'panne'); END",
        )
        .unwrap();
    let before = contents(&lines);
    let problems = batch::submit(&store, &owner, &mut lines);
    assert!(
        matches!(
            problems[..],
            [None, Some(Problem::Refused(Error::Storage(_))), None]
        ),
        "{problems:?}"
    );
    assert_eq!(contents(&lines), before);
    assert_eq!(rows(&db), [2, 2, 0, 2, 2]);

    damaged.execute_batch("DROP TRIGGER panne").unwrap();
    assert_eq!(
        batch::submit(&store, &owner, &mut lines),
        [None, None, None]
    );
    assert_eq!(rows(&db), [3, 3, 0, 3, 3]);
}

/// Critère 2 : une reprise ne soumet que les lignes restées en échec.
#[test]
fn only_failed_lines_are_replayed() {
    let db = TempDb::new("batch-replay");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![
        line(&store, &owner, &maths, "Fractions"),
        line(&store, &owner, &maths, ""),
    ];
    batch::submit(&store, &owner, &mut lines);
    let first = lines[0].created.clone().unwrap();

    // Soumise de nouveau, la ligne créée serait refusée : elle ne l'est pas.
    lines[0].form.chapter = ChapterChoice::Titled(String::new());
    lines[1].form.chapter = ChapterChoice::Titled("Puissances".into());
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    assert_eq!(lines[0].created, Some(first));
    assert!(lines[1].created.is_some());
    assert_eq!(rows(&db), [2, 2, 0, 2, 2]);
}

/// Critère 3 : ni la préparation, ni la vérification, ni une soumission sans
/// confirmation ne créent de J.
#[test]
fn nothing_is_created_without_confirmation() {
    let db = TempDb::new("batch-confirm");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![
        Line::new(form(&store, &owner, &maths, "Fractions")),
        Line::new(form(&store, &owner, &maths, "Puissances")),
    ];
    assert!(lines.iter().all(|l| !l.confirmed && l.created.is_none()));
    assert_eq!(batch::check(&store, &owner, &lines), [None, None]);
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    assert_eq!(rows(&db), [0; 5]);

    lines[1].confirmed = true;
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    assert!(lines[0].created.is_none());
    let created = lines[1].created.as_ref().unwrap();
    assert_eq!(created.course.details, lines[1].form.course);
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);
}

#[test]
fn several_courses_of_the_day_from_the_suggestions() {
    let db = TempDb::new("batch-day");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let history = subject(&store, &owner, "Histoire", 1);
    for (subject, start, end) in [(&maths, "08:00", "09:00"), (&history, "09:00", "10:00")] {
        let hours = Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap();
        let first_day = "2026-09-07".parse().unwrap();
        let slot = SlotDetails::new(subject.clone(), Weekday::Mon, hours, first_day);
        timetable::create_slot(&store, &owner, slot).unwrap();
    }
    let mut lines: Vec<Line> = suggestions::today(&store, &owner, MONDAY)
        .unwrap()
        .into_iter()
        .map(|s| Line::new(s.draft))
        .collect();
    // Une seconde partie de maths, le même jour et dans le même chapitre.
    lines.push(Line::new(form(&store, &owner, &maths, "Fractions")));
    for (line, chapter) in lines.iter_mut().zip(["Fractions", "Révolution"]) {
        line.form.chapter = ChapterChoice::Titled(chapter.into());
        line.confirmed = true;
    }
    lines[2].form.course.title = Some("Produits".into());
    lines[2].confirmed = true;

    assert_eq!(batch::check(&store, &owner, &lines), [None, None, None]);
    assert_eq!(
        batch::submit(&store, &owner, &mut lines),
        [None, None, None]
    );
    assert_eq!(rows(&db), [2, 3, 0, 3, 3]);
}

#[test]
fn duplicates_are_reported_before_anything_is_written() {
    let db = TempDb::new("batch-duplicates");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let details = ChapterDetails::new("Théorème de Thalès");
    let chapter = courses::create_chapter(&store, &owner, &maths, details).unwrap();
    let saved = form(&store, &owner, &maths, "Théorème de Thalès");
    new_course::submit(&store, &owner, saved).unwrap();

    let mut lines = vec![
        // Déjà enregistré, à la casse et aux espaces près.
        line(&store, &owner, &maths, " théorème DE  thalès "),
        line(&store, &owner, &maths, "Fractions"),
        line(&store, &owner, &maths, "fractions"),
        // Le même chapitre choisi puis saisi.
        line(&store, &owner, &maths, ""),
        line(&store, &owner, &maths, "Théorème de Thalès"),
        line(&store, &owner, &maths, "Racines"),
        line(&store, &owner, &maths, "Puissances"),
    ];
    lines[3].form.chapter = ChapterChoice::Existing(chapter.id);
    lines[3].form.course.title = Some("Réciproque".into());
    lines[4].form.course.title = Some("réciproque".into());
    lines[5].form.notions = vec![NotionDetails::new("Carré"), NotionDetails::new("carré")];
    lines[6].form.key = lines[1].form.key.clone();

    let before = rows(&db);
    assert_eq!(
        batch::check(&store, &owner, &lines),
        [
            refused(Invalid::DuplicateCourse),
            None,
            Some(Problem::SameCourse(1)),
            None,
            Some(Problem::SameCourse(3)),
            refused(Invalid::DuplicateNotion),
            Some(Problem::SameKey(1)),
        ]
    );
    assert_eq!(rows(&db), before);

    // Soumettre malgré tout ne crée aucun doublon.
    assert_eq!(
        batch::submit(&store, &owner, &mut lines),
        [
            refused(Invalid::DuplicateCourse),
            None,
            refused(Invalid::DuplicateCourse),
            None,
            refused(Invalid::DuplicateCourse),
            refused(Invalid::DuplicateNotion),
            Some(Problem::SameKey(1)),
        ]
    );
    assert!(lines[6].created.is_none());
    assert_eq!(rows(&db), [2, 3, 0, 3, 3]);
    // Une ligne créée n'est plus signalée comme doublon d'elle-même.
    assert_eq!(batch::check(&store, &owner, &lines)[1], None);
}

#[test]
fn each_line_is_refused_as_a_single_entry_would_be() {
    let db = TempDb::new("batch-refusals");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let (other, foreign) = student(&store);
    let details = ChapterDetails::new("Fractions");
    let chapter = courses::create_chapter(&store, &other, &foreign, details).unwrap();
    let mut lines: Vec<Line> = (0..6)
        .map(|_| line(&store, &owner, &maths, "Fractions"))
        .collect();
    lines[0].form.subject = None;
    lines[1].form.chapter = ChapterChoice::Titled(" ".into());
    lines[2].form.course.date = "+10000-01-01".parse().unwrap();
    lines[3].form.course.deadline = Some("2026-12-20".parse().unwrap());
    // Ni la matière ni le chapitre d'un autre profil.
    lines[4].form.subject = Some(foreign);
    lines[5].form.chapter = ChapterChoice::Existing(chapter.id);

    let checked = batch::check(&store, &owner, &lines);
    let not_found = || Some(Problem::Refused(Error::NotFound));
    assert_eq!(
        checked,
        [
            refused(Invalid::MissingSubject),
            refused(Invalid::EmptyChapterTitle),
            refused(Invalid::Date),
            refused(Invalid::Deadline),
            not_found(),
            not_found(),
        ]
    );
    assert_eq!(batch::submit(&store, &owner, &mut lines), checked);
    assert_eq!(rows(&db), [1, 0, 0, 0, 0]);
}

/// Une copie garde la clé : où qu'elle soit, elle ne reçoit pas le cours de
/// l'autre.
#[test]
fn a_copy_placed_before_the_created_line_is_refused() {
    let db = TempDb::new("batch-copy");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![line(&store, &owner, &maths, "Fractions")];
    batch::submit(&store, &owner, &mut lines);
    let mut copy = Line {
        created: None,
        ..lines[0].clone()
    };
    copy.form.chapter = ChapterChoice::Titled("Puissances".into());
    lines.insert(0, copy);

    let same = [Some(Problem::SameKey(1)), None];
    assert_eq!(batch::check(&store, &owner, &lines), same);
    assert_eq!(batch::submit(&store, &owner, &mut lines), same);
    assert!(lines[0].created.is_none());
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);

    lines[0].form.key = form(&store, &owner, &maths, "").key;
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    assert_eq!(rows(&db), [2, 2, 0, 2, 2]);
}

/// La vérification avertit, la soumission tranche.
#[test]
fn a_warning_does_not_decide_the_submission() {
    let db = TempDb::new("batch-warning");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![
        Line::new(form(&store, &owner, &maths, "Fractions")),
        line(&store, &owner, &maths, "Fractions"),
    ];
    let warned = batch::check(&store, &owner, &lines);
    assert_eq!(warned, [None, Some(Problem::SameCourse(0))]);
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    let created = lines[1].created.take();

    // Même sans `created`, la clé rend le cours déjà créé.
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    assert_eq!(lines[1].created, created);
    assert_eq!(rows(&db), [1, 1, 0, 1, 1]);
}

/// Une date, un chapitre ou une matière qui change fait un autre cours, dans la
/// liste comme face à l'enregistré. Un titre absent vaut celui du chapitre.
#[test]
fn only_the_same_subject_chapter_title_and_date_make_a_duplicate() {
    let db = TempDb::new("batch-identity");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let history = subject(&store, &owner, "Histoire", 1);
    let saved = form(&store, &owner, &maths, "Fractions");
    new_course::submit(&store, &owner, saved).unwrap();

    let titled = |subject: &SubjectId, chapter: &str, title: &str| {
        let mut line = line(&store, &owner, subject, chapter);
        line.form.course.title = Some(title.into());
        line
    };
    let mut lines = vec![
        line(&store, &owner, &maths, "Fractions"),
        line(&store, &owner, &history, "Fractions"),
        titled(&maths, "Fractions", "Exercices"),
        titled(&maths, "Puissances", "Exercices"),
        titled(&maths, "Fractions", "Exercices"),
        titled(&maths, "Racines", "racines"),
        line(&store, &owner, &maths, "Racines"),
    ];
    // Le cours enregistré et « Exercices », repris un autre jour.
    for index in [0, 4] {
        lines[index].form.course.date = "2026-12-22".parse().unwrap();
    }
    let mut expected = [None, None, None, None, None, None, None];
    expected[6] = Some(Problem::SameCourse(5));
    assert_eq!(batch::check(&store, &owner, &lines), expected);

    expected[6] = refused(Invalid::DuplicateCourse);
    assert_eq!(batch::submit(&store, &owner, &mut lines), expected);
    assert_eq!(rows(&db), [4, 7, 0, 7, 7]);
}

/// La ligne précédente garde sa clé, même en échec ou non confirmée.
#[test]
fn a_copy_after_an_uncreated_line_needs_its_own_key() {
    let db = TempDb::new("batch-copy-after");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    for (chapter, confirmed, first) in [
        ("Fractions", false, None),
        ("", true, refused(Invalid::EmptyChapterTitle)),
    ] {
        let mut original = line(&store, &owner, &maths, chapter);
        original.confirmed = confirmed;
        let mut copy = original.clone();
        copy.form.chapter = ChapterChoice::Titled("Puissances".into());
        copy.confirmed = true;
        let mut lines = [original, copy];
        assert_eq!(
            batch::submit(&store, &owner, &mut lines),
            [first, Some(Problem::SameKey(0))]
        );
        assert_eq!(rows(&db), [0; 5]);
    }
}

/// Un lot ouvre des cycles comme la saisie unitaire : règles courantes (#12), et
/// les J d'un même chapitre réunis dans une bulle (#16), chacun avec sa section.
#[test]
fn lines_of_one_chapter_are_grouped_and_follow_the_current_rules() {
    let db = TempDb::new("batch-group");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let mut lines = vec![
        line(&store, &owner, &maths, "Fractions"),
        line(&store, &owner, &maths, "Fractions"),
    ];
    lines[1].form.course.title = Some("Produits".into());
    assert_eq!(batch::submit(&store, &owner, &mut lines), [None, None]);
    let created: Vec<_> = lines.iter().map(|l| l.created.clone().unwrap()).collect();
    for course in &created {
        assert_eq!(course.cycle.step.rules(), RuleVersion::CURRENT);
    }

    let groups = group::due(&store, &owner, MONDAY).unwrap().groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].chapter, created[0].course.chapter_id);
    let cycles: Vec<_> = groups[0].items.iter().map(|i| &i.card.cycle_id).collect();
    assert_eq!(cycles.len(), 2);
    for course in &created {
        assert!(cycles.contains(&&course.cycle.id));
    }
}
