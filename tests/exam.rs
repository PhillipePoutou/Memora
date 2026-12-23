//! Évaluations multi-chapitres (MJ-EXAM-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        capacity::NaiveDate,
        course::{ChapterDetails, ChapterId, Course, CourseDetails, NotionDetails},
        cycle::{Cycle, Target},
        exam::{ExamDetails, ExamId, ExamKind, ExamSource, ExamState, Outcome, Scale},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{Coefficient, PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{Error, courses, exams, profiles, subjects},
};

const MONDAY: &str = "2026-12-21";
const FRIDAY: &str = "2027-01-08";

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

struct Pupil {
    owner: ProfileId,
    maths: SubjectId,
    chapters: Vec<ChapterId>,
}

fn pupil(store: &Store) -> Pupil {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let maths = subject(store, &owner, "Mathématiques");
    let chapters = ["Fractions", "Angles", "Puissances"]
        .map(|title| chapter(store, &owner, &maths, title))
        .into();
    Pupil {
        owner,
        maths,
        chapters,
    }
}

fn subject(store: &Store, owner: &ProfileId, name: &str) -> SubjectId {
    let details = SubjectDetails::new(name, PALETTE[0]);
    subjects::create(store, owner, details).unwrap().id
}

fn chapter(store: &Store, owner: &ProfileId, subject: &SubjectId, title: &str) -> ChapterId {
    courses::create_chapter(store, owner, subject, ChapterDetails::new(title))
        .unwrap()
        .id
}

fn test_on(pupil: &Pupil, day: &str) -> ExamDetails {
    ExamDetails::new(
        pupil.maths.clone(),
        pupil.chapters.clone(),
        ExamKind::Test,
        date(day),
    )
}

fn out_of_twenty(details: ExamDetails, outcome: Outcome) -> ExamDetails {
    ExamDetails {
        scale: Some(Scale::from_hundredths(2000).unwrap()),
        outcome: Some(outcome),
        ..details
    }
}

fn agenda(store: &Store, owner: &ProfileId) -> Vec<ExamId> {
    exams::agenda(store, owner, date(MONDAY), date(FRIDAY))
        .unwrap()
        .into_iter()
        .map(|exam| exam.id)
        .collect()
}

/// Un cours, sa notion et son cycle sous chaque chapitre.
fn lessons(store: &Store, pupil: &Pupil) -> Vec<(ChapterId, Course, Cycle)> {
    pupil
        .chapters
        .iter()
        .map(|chapter| {
            let details = CourseDetails::new(date(MONDAY));
            let course = courses::create_course(store, &pupil.owner, chapter, details).unwrap();
            let notion = NotionDetails::new("Définition");
            courses::add_notion(store, &pupil.owner, &course.id, notion).unwrap();
            let target = Target::Course(course.id.clone());
            let cycle = courses::open_cycle(store, &pupil.owner, &target, date(MONDAY)).unwrap();
            (chapter.clone(), course, cycle)
        })
        .collect()
}

#[test]
fn removing_a_test_removes_no_course() {
    let db = TempDb::new("exam-delete");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    let lessons = lessons(&store, &pupil);
    let kept = exams::create(&store, &pupil.owner, test_on(&pupil, FRIDAY)).unwrap();
    let graded = out_of_twenty(test_on(&pupil, MONDAY), Outcome::Score(1200));
    let exam = exams::create(&store, &pupil.owner, graded).unwrap();

    let stale = exams::delete(&store, &pupil.owner, &exam.id, exam.version + 1);
    assert_eq!(stale, Err(Error::Conflict));
    assert_eq!(
        exams::delete(&store, &pupil.owner, &exam.id, exam.version),
        Ok(())
    );
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(
        exams::exam(&store, &pupil.owner, &exam.id),
        Err(Error::NotFound)
    );
    assert_eq!(
        exams::delete(&store, &pupil.owner, &exam.id, exam.version),
        Err(Error::NotFound)
    );
    assert_eq!(exams::exam(&store, &pupil.owner, &kept.id), Ok(kept));
    for (chapter, course, cycle) in &lessons {
        assert!(courses::chapter(&store, &pupil.owner, chapter).is_ok());
        assert_eq!(
            courses::courses(&store, &pupil.owner, chapter),
            Ok(vec![course.clone()])
        );
        let notions = courses::notions(&store, &pupil.owner, &course.id).unwrap();
        assert_eq!(notions.len(), 1);
        assert_eq!(
            courses::cycle(&store, &pupil.owner, &cycle.id),
            Ok(cycle.clone())
        );
    }
}

#[test]
fn a_test_on_three_chapters_appears_once() {
    let db = TempDb::new("exam-agenda");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    let mut details = test_on(&pupil, FRIDAY);
    // Un chapitre cité deux fois n'est lié qu'une fois.
    details.chapters.push(pupil.chapters[0].clone());
    let exam = exams::create(&store, &pupil.owner, details).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    let seen = exams::agenda(&store, &pupil.owner, date(FRIDAY), date(FRIDAY)).unwrap();
    assert_eq!(seen, std::slice::from_ref(&exam));
    assert_eq!(seen[0].source, ExamSource::Manual);
    let mut expected = pupil.chapters.clone();
    expected.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(seen[0].details.chapters, expected);

    // Les bornes sont incluses, et l'ordre suit les dates.
    let earlier = exams::create(&store, &pupil.owner, test_on(&pupil, MONDAY)).unwrap();
    assert_eq!(agenda(&store, &pupil.owner), [earlier.id, exam.id]);
    let between = exams::agenda(&store, &pupil.owner, date("2026-12-22"), date("2027-01-07"));
    assert_eq!(between, Ok(vec![]));
    let unknown = exams::agenda(&store, &ProfileId::new("x"), date(MONDAY), date(FRIDAY));
    assert_eq!(unknown, Err(Error::NotFound));
}

#[test]
fn a_zero_scale_is_refused() {
    assert_eq!(Scale::from_hundredths(0), Err(Invalid::Scale));
    assert_eq!(Scale::from_hundredths(100_001), Err(Invalid::Scale));
    for bound in [1, 100_000] {
        assert_eq!(Scale::from_hundredths(bound).unwrap().hundredths(), bound);
    }
}

#[test]
fn an_absence_is_not_a_zero() {
    let db = TempDb::new("exam-absent");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    let saved = [Outcome::Absent, Outcome::NotGraded, Outcome::Score(0)].map(|outcome| {
        let details = out_of_twenty(test_on(&pupil, MONDAY), outcome);
        exams::create(&store, &pupil.owner, details).unwrap()
    });
    // Une mention n'a pas besoin de barème.
    let absent = ExamDetails {
        outcome: Some(Outcome::Absent),
        ..test_on(&pupil, FRIDAY)
    };
    let unscaled = exams::create(&store, &pupil.owner, absent).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    for exam in saved.iter().chain([&unscaled]) {
        assert_eq!(
            exams::exam(&store, &pupil.owner, &exam.id).as_ref(),
            Ok(exam)
        );
    }
    let outcomes = saved.map(|exam| exam.details.outcome);
    assert_eq!(
        outcomes,
        [
            Some(Outcome::Absent),
            Some(Outcome::NotGraded),
            Some(Outcome::Score(0))
        ]
    );
}

#[test]
fn a_planned_date_is_not_a_received_mark() {
    let db = TempDb::new("exam-mark");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    // Une date passée ne crée aucune note.
    let planned = exams::create(&store, &pupil.owner, test_on(&pupil, MONDAY)).unwrap();
    let details = &planned.details;
    assert_eq!(details.state, ExamState::Planned);
    assert_eq!(
        (details.outcome, details.scale, details.coefficient),
        (None, None, None)
    );

    let received = ExamDetails {
        coefficient: Some(Coefficient::from_hundredths(200).unwrap()),
        teacher: Some("  Enseignant fictif ".into()),
        ..out_of_twenty(details.clone(), Outcome::Score(1550))
    };
    let graded = exams::update(&store, &pupil.owner, &planned.id, 1, received.clone()).unwrap();
    assert_eq!(graded.version, 2);
    assert_eq!(graded.details.date, date(MONDAY));
    assert_eq!(graded.details.teacher.as_deref(), Some("Enseignant fictif"));
    assert_eq!(
        graded.details.coefficient.map(Coefficient::hundredths),
        Some(200)
    );
    assert_eq!(graded.details.outcome, Some(Outcome::Score(1550)));

    // Une écriture périmée ne change rien, une écriture identique non plus.
    let stale = exams::update(&store, &pupil.owner, &planned.id, 1, received);
    assert_eq!(stale, Err(Error::Conflict));
    let same = graded.details.clone();
    assert_eq!(
        exams::update(&store, &pupil.owner, &planned.id, 2, same),
        Ok(graded.clone())
    );

    // Une note saisie par erreur se retire.
    let cleared = ExamDetails {
        outcome: None,
        ..graded.details
    };
    let cleared = exams::update(&store, &pupil.owner, &planned.id, 2, cleared).unwrap();
    assert_eq!(cleared.details.outcome, None);
}

#[test]
fn inconsistent_entries_write_nothing() {
    let db = TempDb::new("exam-invalid");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    let exam = exams::create(&store, &pupil.owner, test_on(&pupil, FRIDAY)).unwrap();
    let base = test_on(&pupil, FRIDAY);
    let french = subject(&store, &pupil.owner, "Français");
    let poetry = chapter(&store, &pupil.owner, &french, "Poésie");
    let cases = [
        (
            ExamDetails {
                chapters: vec![],
                ..base.clone()
            },
            Invalid::NoChapter,
        ),
        (
            ExamDetails {
                chapters: vec![pupil.chapters[0].clone(), poetry],
                ..base.clone()
            },
            Invalid::ChapterSubject,
        ),
        (
            ExamDetails {
                outcome: Some(Outcome::Score(0)),
                ..base.clone()
            },
            Invalid::MissingScale,
        ),
        (
            out_of_twenty(base.clone(), Outcome::Score(2001)),
            Invalid::Score,
        ),
        (
            ExamDetails {
                state: ExamState::Cancelled,
                outcome: Some(Outcome::Absent),
                ..base.clone()
            },
            Invalid::CancelledOutcome,
        ),
        (
            ExamDetails {
                date: NaiveDate::from_ymd_opt(10_000, 1, 1).unwrap(),
                ..base
            },
            Invalid::Date,
        ),
    ];
    for (details, cause) in cases {
        let refused = Err(Error::Invalid(cause));
        assert_eq!(
            exams::create(&store, &pupil.owner, details.clone()),
            refused
        );
        assert_eq!(
            exams::update(&store, &pupil.owner, &exam.id, exam.version, details),
            refused
        );
    }
    assert_eq!(agenda(&store, &pupil.owner), std::slice::from_ref(&exam.id));
    assert_eq!(exams::exam(&store, &pupil.owner, &exam.id), Ok(exam));
}

#[test]
fn a_cancelled_test_stays_visible() {
    let db = TempDb::new("exam-cancel");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    let exam = exams::create(&store, &pupil.owner, test_on(&pupil, FRIDAY)).unwrap();
    let cancelled = ExamDetails {
        state: ExamState::Cancelled,
        ..exam.details.clone()
    };
    let cancelled = exams::update(&store, &pupil.owner, &exam.id, 1, cancelled).unwrap();
    let seen = exams::agenda(&store, &pupil.owner, date(FRIDAY), date(FRIDAY));
    assert_eq!(seen, Ok(vec![cancelled]));
}

#[test]
fn every_kind_survives_the_database() {
    let db = TempDb::new("exam-kind");
    let store = Store::open(db.path()).unwrap();
    let pupil = pupil(&store);
    for kind in [
        ExamKind::Test,
        ExamKind::Quiz,
        ExamKind::Oral,
        ExamKind::Homework,
        ExamKind::Mock,
        ExamKind::Exam,
        ExamKind::Other,
    ] {
        let details = ExamDetails {
            kind,
            ..test_on(&pupil, FRIDAY)
        };
        let exam = exams::create(&store, &pupil.owner, details).unwrap();
        let read = exams::exam(&store, &pupil.owner, &exam.id).unwrap();
        assert_eq!(read.details.kind, kind);
    }
}

#[test]
fn another_profile_reaches_neither_chapters_nor_tests() {
    let db = TempDb::new("exam-owner");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let b = pupil(&store);
    let exam = exams::create(&store, &a.owner, test_on(&a, FRIDAY)).unwrap();
    let own = exams::create(&store, &b.owner, test_on(&b, FRIDAY)).unwrap();

    let mut borrowed_chapter = test_on(&b, FRIDAY);
    borrowed_chapter.chapters.push(a.chapters[0].clone());
    let borrowed_subject = ExamDetails {
        subject: a.maths.clone(),
        chapters: a.chapters.clone(),
        ..test_on(&b, FRIDAY)
    };
    // La matière est contrôlée aussi quand les chapitres sont les siens.
    let forged_subject = ExamDetails {
        subject: a.maths.clone(),
        ..test_on(&b, FRIDAY)
    };
    for details in [borrowed_chapter, borrowed_subject, forged_subject] {
        assert_eq!(
            exams::create(&store, &b.owner, details.clone()),
            Err(Error::NotFound)
        );
        assert_eq!(
            exams::update(&store, &b.owner, &own.id, own.version, details),
            Err(Error::NotFound)
        );
    }
    assert_eq!(
        exams::exam(&store, &b.owner, &exam.id),
        Err(Error::NotFound)
    );
    assert_eq!(
        exams::update(
            &store,
            &b.owner,
            &exam.id,
            exam.version,
            test_on(&b, FRIDAY)
        ),
        Err(Error::NotFound)
    );
    assert_eq!(
        exams::delete(&store, &b.owner, &exam.id, exam.version),
        Err(Error::NotFound)
    );
    assert_eq!(agenda(&store, &b.owner), std::slice::from_ref(&own.id));
    assert_eq!(exams::exam(&store, &b.owner, &own.id), Ok(own));
    assert_eq!(exams::exam(&store, &a.owner, &exam.id), Ok(exam));
}
