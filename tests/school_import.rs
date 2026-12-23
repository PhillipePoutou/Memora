//! Import scolaire (MJ-SYNC-002), T18. Source fictive seulement : aucun de ces tests
//! ne prouve ce qu'un vrai serveur Pronote répond.
mod common;

use chrono::{NaiveDate, Weekday};
use common::TempDb;
use memora::{
    domain::{
        course::ChapterDetails,
        exam::{Exam, ExamDetails, ExamKind, ExamSource, ExamState, Outcome, Scale},
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        school_import::{
            Choices, GradeChoice, Question, Report, SchoolId, SlotChoice, SubjectChoice, Trial,
        },
        subject::{Coefficient, PALETTE, SubjectDetails, SubjectId},
        timetable::{Change, Entry, Hours, SlotDetails, SlotSource, Status},
    },
    school::{FakeSource, Grade, Lesson, Mark, ReadError, Reading, Subject, Unavailable},
    storage::Store,
    usecases::{
        averages, courses, exams, profiles,
        school_import::{self as import, Failure, Import, Imported},
        subjects, timetable,
    },
};
use rusqlite::Connection;
use std::time::Duration;

const NOW: i64 = 1_894_176_000;

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

/// Un mercredi.
fn today() -> NaiveDate {
    date("2030-01-09")
}

fn hours(start: &str, end: &str) -> Hours {
    Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap()
}

fn pupil(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Default::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn link(store: &Store, owner: &ProfileId) -> SchoolId {
    let id = import::declare_consent(store, owner, None, NOW).unwrap().id;
    import::connected(store, owner, &id).unwrap();
    id
}

fn lesson(day: &str, start: &str, end: &str, subject: &str) -> Lesson {
    Lesson {
        external_id: format!("{day}T{start}|{subject}"),
        subject_id: Some(subject.into()),
        date: day.into(),
        start: start.into(),
        end: end.into(),
        place: Some("B12".into()),
        cancelled: Some(false),
    }
}

fn grade(day: &str, subject: &str, rank: usize, value: f64) -> Grade {
    Grade {
        external_id: format!("{day}|{subject}|{rank}"),
        subject_id: Some(subject.into()),
        date: day.into(),
        mark: Mark::Points {
            value,
            out_of: 20.0,
        },
        coefficient: Some(1.0),
        bonus: false,
        optional: false,
    }
}

fn source(lessons: Vec<Lesson>, grades: Vec<Grade>) -> FakeSource {
    let subject = |id: &str, label: &str| Subject {
        external_id: id.into(),
        label: label.into(),
    };
    FakeSource {
        lessons: Ok(Reading::Available(lessons)),
        grades: Ok(Reading::Available(grades)),
        subjects: Ok(Reading::Available(vec![
            subject("maths", "MATHEMATIQUES"),
            subject("anglais", "ANGLAIS"),
        ])),
        ..FakeSource::demo()
    }
}

struct Pupil {
    store: Store,
    owner: ProfileId,
    school: SchoolId,
    // Après `store` : Windows refuse d'effacer un fichier ouvert.
    db: TempDb,
}

impl Pupil {
    fn new(test: &str) -> Self {
        let db = TempDb::new(test);
        let store = Store::open(db.path()).unwrap();
        let owner = pupil(&store, "Élève");
        let school = link(&store, &owner);
        Self {
            store,
            owner,
            school,
            db,
        }
    }

    fn run(&self, source: &FakeSource, choices: &Choices) -> Import {
        let batch = import::fetch(source, today()).unwrap();
        let trial =
            import::preview(&self.store, &self.owner, &self.school, &batch, choices, NOW).unwrap();
        let done =
            import::import(&self.store, &self.owner, &self.school, &batch, choices, NOW).unwrap();
        // L'aperçu dit exactement ce que l'écriture fait, aux matières créées près.
        let same = |mut a: Report, b: &Report| {
            for (a, b) in a.subjects.iter_mut().zip(&b.subjects) {
                a.subject = b.subject.clone();
            }
            assert_eq!(a, *b);
        };
        match &done {
            Import::Done(report) => same(trial.report, report),
            Import::ToDecide(again) => {
                assert_eq!(trial.questions, again.questions);
                same(trial.report, &again.report);
            }
        }
        done
    }

    fn done(&self, source: &FakeSource) -> Report {
        self.decided(source, &Choices::default())
    }

    fn decided(&self, source: &FakeSource, choices: &Choices) -> Report {
        match self.run(source, choices) {
            Import::Done(report) => report,
            Import::ToDecide(trial) => panic!("{:?}", trial.questions),
        }
    }

    /// Questions posées, sans que rien ne soit écrit.
    fn asked(&self, source: &FakeSource, choices: &Choices) -> Trial {
        let before = dump(&self.db);
        let Import::ToDecide(trial) = self.run(source, choices) else {
            panic!("aucune question");
        };
        assert_eq!(dump(&self.db), before);
        trial
    }

    fn exams(&self) -> Vec<Exam> {
        exams::agenda(
            &self.store,
            &self.owner,
            date("2029-01-01"),
            date("2031-01-01"),
        )
        .unwrap()
    }

    fn day(&self, day: &str) -> Vec<Entry> {
        timetable::day(&self.store, &self.owner, date(day))
            .unwrap()
            .entries
    }

    fn subject(&self, name: &str) -> SubjectId {
        subjects::create(
            &self.store,
            &self.owner,
            SubjectDetails::new(name, PALETTE[0]),
        )
        .unwrap()
        .id
    }

    fn slot(&self, details: SlotDetails) -> memora::domain::timetable::Slot {
        timetable::create_slot(&self.store, &self.owner, details).unwrap()
    }

    fn manual_exam(&self, subject: &SubjectId, day: &str) -> Exam {
        let title = ChapterDetails::new(format!("Chapitre {day}"));
        let chapter = courses::create_chapter(&self.store, &self.owner, subject, title).unwrap();
        let details =
            ExamDetails::new(subject.clone(), vec![chapter.id], ExamKind::Test, date(day));
        exams::create(&self.store, &self.owner, details).unwrap()
    }
}

fn dump(db: &TempDb) -> Vec<String> {
    let db = Connection::open(db.path()).unwrap();
    let mut names = db
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap();
    let names: Vec<String> = names
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut lines = Vec::new();
    for name in names {
        let mut statement = db.prepare(&format!("SELECT * FROM {name}")).unwrap();
        let width = statement.column_count();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let cells: Vec<rusqlite::types::Value> =
                (0..width).map(|i| row.get(i).unwrap()).collect();
            lines.push(format!("{name} {cells:?}"));
        }
    }
    lines
}

fn score(exam: &Exam) -> Option<u32> {
    match exam.details.outcome {
        Some(Outcome::Score(points)) => Some(points),
        _ => None,
    }
}

fn usual() -> FakeSource {
    source(
        vec![
            lesson("2030-01-07", "08:00", "09:00", "maths"),
            lesson("2030-01-14", "08:00", "09:00", "maths"),
            lesson("2030-01-08", "10:00", "11:00", "anglais"),
        ],
        vec![
            grade("2030-01-07", "maths", 0, 15.0),
            grade("2030-01-08", "anglais", 0, 12.5),
        ],
    )
}

/// T18 : aucun doublon, annulation visible, saisies de l'élève préservées.
#[test]
fn t18_a_repeated_import_adds_nothing_and_shows_a_cancellation() {
    let pupil = Pupil::new("t18");
    let mut source = usual();
    let first = pupil.done(&source);
    assert_eq!((first.lessons_added, first.grades_added), (3, 2));
    assert_eq!(first.subjects.len(), 2);
    assert!(first.subjects.iter().all(|s| s.created));
    let maths = &first
        .subjects
        .iter()
        .find(|s| s.name == "MATHEMATIQUES")
        .unwrap()
        .subject;
    let manual = pupil.manual_exam(maths, "2030-02-20");
    let before = dump(&pupil.db);
    assert_eq!(pupil.done(&source), Report::default());
    assert_eq!(dump(&pupil.db), before, "un second import n'écrit rien");
    assert_eq!(pupil.exams().len(), 3);

    if let Ok(Reading::Available(lessons)) = &mut source.lessons {
        lessons[0].cancelled = Some(true);
    }
    let report = pupil.done(&source);
    assert_eq!(
        report,
        Report {
            cancelled: 1,
            ..Report::default()
        }
    );
    let monday = pupil.day("2030-01-07");
    assert_eq!(monday.len(), 1);
    assert_eq!(monday[0].status, Status::Cancelled);
    assert_eq!(pupil.day("2030-01-14")[0].status, Status::Planned);
    assert!(pupil.exams().contains(&manual));

    // Finalement maintenu.
    assert_eq!(pupil.done(&usual()).restored, 1);
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Planned);
}

#[test]
fn imported_grades_have_no_chapter_and_count_in_the_averages() {
    let pupil = Pupil::new("grades");
    let mut bonus = grade("2030-01-07", "maths", 1, 1.0);
    bonus.bonus = true;
    let mut absent = grade("2030-01-06", "maths", 0, 0.0);
    absent.mark = Mark::Absent;
    let mut over = grade("2030-01-05", "maths", 0, 22.0);
    over.bonus = true;
    let grades = vec![grade("2030-01-07", "maths", 0, 15.5), bonus, absent, over];
    let report = pupil.done(&source(vec![], grades));
    // Une note au-dessus du barème serait déformée : elle est signalée.
    assert_eq!((report.grades_added, report.skipped), (3, 1));
    let exams = pupil.exams();
    for exam in &exams {
        assert_eq!(exam.source, ExamSource::School);
        assert_eq!(exam.details.kind, ExamKind::Other);
        assert!(exam.details.chapters.is_empty());
    }
    assert_eq!(exams[0].details.outcome, Some(Outcome::Absent));
    assert_eq!(score(&exams[1]), Some(1550));
    let period = memora::domain::average::Period::Month;
    let averages =
        averages::averages(&pupil.store, &pupil.owner, period, Some(today()), NOW).unwrap();
    assert_eq!(averages.general.unwrap().hundredths(), 1550);
    // Le bonus n'a pas de poids connu.
    assert_eq!(averages.without_coefficient.len(), 1);
}

#[test]
fn a_failed_read_or_write_changes_nothing() {
    let pupil = Pupil::new("cut");
    pupil.done(&usual());
    let before = dump(&pupil.db);
    let offline = ReadError::Transient { retry_after: None };
    let broken = [
        FakeSource {
            lessons: Err(offline),
            ..usual()
        },
        FakeSource {
            grades: Err(ReadError::Unauthorized),
            ..usual()
        },
        FakeSource {
            subjects: Err(ReadError::Incompatible),
            ..usual()
        },
    ];
    for source in &broken {
        assert!(import::fetch(source, today()).is_err());
    }

    // Panne au milieu de l'écriture, après des cours déjà ajoutés.
    let more = source(
        vec![lesson("2030-01-15", "08:00", "09:00", "maths")],
        vec![
            grade("2030-01-07", "maths", 0, 15.0),
            grade("2030-01-09", "maths", 0, 9.0),
        ],
    );
    let db = Connection::open(pupil.db.path()).unwrap();
    db.execute_batch(
        "CREATE TRIGGER panne BEFORE INSERT ON school_grades
         BEGIN SELECT RAISE(ABORT, 'panne'); END",
    )
    .unwrap();
    let batch = import::fetch(&more, today()).unwrap();
    let failed = import::import(
        &pupil.store,
        &pupil.owner,
        &pupil.school,
        &batch,
        &Choices::default(),
        NOW + 60,
    );
    assert!(matches!(failed, Err(Failure::Storage(_))));
    assert_eq!(dump(&pupil.db), before);
    db.execute_batch("DROP TRIGGER panne").unwrap();
    assert_eq!(pupil.done(&more).lessons_added, 1);

    // Un champ non partagé, ou une liste vide, ne supprime rien.
    let exams = pupil.exams();
    let empty = FakeSource {
        grades: Ok(Reading::Unavailable(Unavailable::NotShared)),
        ..source(vec![], vec![])
    };
    assert_eq!(pupil.done(&empty).no_grades, Some(Unavailable::NotShared));
    assert_eq!(pupil.exams(), exams);
    assert_eq!(pupil.day("2030-01-07").len(), 1);
}

#[test]
fn after_a_disconnection_nothing_is_read_or_written_until_a_new_consent() {
    let pupil = Pupil::new("disconnected");
    let (store, owner, school) = (&pupil.store, &pupil.owner, &pupil.school);
    let late = import::fetch(&usual(), today()).unwrap();
    pupil.done(&usual());
    assert_eq!(import::ready(store, owner, school, NOW), Ok(()));
    import::disconnect(store, owner, school, Imported::Keep).unwrap();
    let before = dump(&pupil.db);
    assert_eq!(
        import::ready(store, owner, school, NOW),
        Err(Failure::NotConnected)
    );
    // Un lot lu avant la déconnexion arrive trop tard.
    let choices = Choices::default();
    assert_eq!(
        import::import(store, owner, school, &late, &choices, NOW),
        Err(Failure::NotConnected)
    );
    assert_eq!(
        import::connected(store, owner, school),
        Err(Failure::NotConnected)
    );
    assert_eq!(dump(&pupil.db), before);

    // Les correspondances restent : se reconnecter ne crée aucun doublon.
    let known = import::schools(store, owner).unwrap();
    assert_eq!((known.len(), known[0].consent_utc), (1, None));
    assert_eq!(known[0].last_success_utc, Some(NOW));
    import::declare_consent(store, owner, Some(school), NOW).unwrap();
    import::connected(store, owner, school).unwrap();
    assert_eq!(pupil.done(&usual()), Report::default());
    assert_eq!(pupil.exams().len(), 2);
}

#[test]
fn erasing_removes_only_what_the_import_created() {
    let pupil = Pupil::new("erase");
    let maths = pupil.subject("Mathématiques");
    let slot = pupil.slot(SlotDetails::new(
        maths.clone(),
        Weekday::Mon,
        hours("08:00", "09:00"),
        date("2030-01-07"),
    ));
    let manual = pupil.manual_exam(&maths, "2030-03-01");
    let english = Choices {
        subjects: [("anglais".into(), SubjectChoice::Create)].into(),
        ..Choices::default()
    };
    pupil.decided(&usual(), &english);
    assert_eq!(pupil.exams().len(), 3);
    import::disconnect(&pupil.store, &pupil.owner, &pupil.school, Imported::Erase).unwrap();
    assert_eq!(pupil.exams(), [manual]);
    let slots = timetable::slots(&pupil.store, &pupil.owner).unwrap();
    assert_eq!(slots, [slot]);
    let known = import::schools(&pupil.store, &pupil.owner).unwrap();
    assert_eq!(known[0].last_success_utc, None);
}

#[test]
fn a_correction_by_the_student_survives_the_next_imports() {
    let pupil = Pupil::new("corrections");
    let (store, owner) = (&pupil.store, &pupil.owner);
    pupil.done(&usual());
    let exam = pupil.exams().remove(0);
    let maths = exam.details.subject.clone();
    let chapter =
        courses::create_chapter(store, owner, &maths, ChapterDetails::new("Suites")).unwrap();
    let mut corrected = exam.details.clone();
    corrected.chapters = vec![chapter.id];
    corrected.kind = ExamKind::Oral;
    corrected.outcome = Some(Outcome::Score(1600));
    let corrected = exams::update(store, owner, &exam.id, exam.version, corrected).unwrap();
    let slot = timetable::slots(store, owner)
        .unwrap()
        .into_iter()
        .find(|s| s.details.first == date("2030-01-07"))
        .unwrap();
    let mut moved = slot.details.clone();
    moved.place = Some("Gymnase".into());
    timetable::update_slot(store, owner, &slot.id, slot.version, moved).unwrap();
    assert_eq!(pupil.done(&usual()), Report::default());

    // La source change tout : seul ce que l'élève n'a pas touché suit.
    let mut changed = lesson("2030-01-07", "08:00", "09:30", "maths");
    changed.place = Some("C3".into());
    changed.cancelled = Some(true);
    let mut other = grade("2030-01-07", "maths", 0, 14.0);
    other.coefficient = Some(2.0);
    let report = pupil.done(&source(vec![changed], vec![other]));
    assert_eq!((report.kept, report.cancelled), (2, 1));
    let after = exams::exam(store, owner, &exam.id).unwrap();
    assert_eq!(score(&after), Some(1600));
    assert_eq!(after.details.chapters, corrected.details.chapters);
    assert_eq!(after.details.kind, ExamKind::Oral);
    assert_eq!(after.details.coefficient.unwrap().hundredths(), 200);
    let entry = &pupil.day("2030-01-07")[0];
    assert_eq!(entry.place.as_deref(), Some("Gymnase"));
    assert_eq!(entry.hours, hours("08:00", "09:30"));
    assert_eq!(entry.status, Status::Cancelled);
}

#[test]
fn a_cancellation_by_the_student_is_never_lifted_by_the_import() {
    let pupil = Pupil::new("own-cancellation");
    let (store, owner) = (&pupil.store, &pupil.owner);
    pupil.done(&usual());
    let slot = pupil.day("2030-01-14")[0].slot.clone();
    let version = timetable::slot(store, owner, &slot).unwrap().version;
    let day = date("2030-01-14");
    timetable::change(store, owner, &slot, version, day, Change::Cancelled).unwrap();
    assert_eq!(pupil.done(&usual()), Report::default());
    assert_eq!(pupil.day("2030-01-14")[0].status, Status::Cancelled);
    // De même pour une évaluation que l'élève annule.
    let exam = pupil.exams().remove(0);
    let mut cancelled = exam.details.clone();
    cancelled.state = ExamState::Cancelled;
    cancelled.outcome = None;
    let maths = exam.details.subject.clone();
    let chapter =
        courses::create_chapter(store, owner, &maths, ChapterDetails::new("Suites")).unwrap();
    cancelled.chapters = vec![chapter.id];
    exams::update(store, owner, &exam.id, exam.version, cancelled).unwrap();
    let new = source(vec![], vec![grade("2030-01-07", "maths", 0, 3.0)]);
    assert_eq!(pupil.done(&new).kept, 1);
    assert_eq!(pupil.exams()[0].details.outcome, None);
}

#[test]
fn what_the_student_removed_does_not_come_back() {
    let pupil = Pupil::new("removed");
    let (store, owner) = (&pupil.store, &pupil.owner);
    pupil.done(&usual());
    let exam = pupil.exams().remove(0);
    exams::delete(store, owner, &exam.id, exam.version).unwrap();
    let slot = pupil.day("2030-01-07")[0].slot.clone();
    let version = timetable::slot(store, owner, &slot).unwrap().version;
    timetable::delete_slot(store, owner, &slot, version).unwrap();
    assert_eq!(pupil.done(&usual()), Report::default());
    let changed = source(vec![], vec![grade("2030-01-07", "maths", 0, 8.0)]);
    assert_eq!(pupil.done(&changed), Report::default());
    assert_eq!(pupil.exams().len(), 1);
    assert!(pupil.day("2030-01-07").is_empty());
}

#[test]
fn a_subject_without_an_obvious_match_is_asked_once() {
    let pupil = Pupil::new("subjects");
    let maths = pupil.subject("Maths");
    let english = pupil.subject("Anglais");
    let trial = pupil.asked(&usual(), &Choices::default());
    // « ANGLAIS » est la même matière, « MATHEMATIQUES » est à dire.
    assert_eq!(
        trial.questions,
        [Question::Subject {
            remote: "maths".into(),
            label: "MATHEMATIQUES".into()
        }]
    );
    assert_eq!(trial.report.subjects[0].subject, english);
    let choices = |choice| Choices {
        subjects: [("maths".into(), choice)].into(),
        ..Choices::default()
    };
    // Une matière d'un autre profil reste introuvable.
    let other = pupil_subject(&pupil.store);
    pupil.asked(&usual(), &choices(SubjectChoice::Link(other)));

    let report = pupil.decided(&usual(), &choices(SubjectChoice::Ignore));
    assert_eq!((report.lessons_added, report.grades_added), (1, 1));
    let again = pupil.done(&usual());
    assert_eq!(again.ignored_subjects.len(), 1);
    assert_eq!(again.lessons_added, 0);
    // L'élève change d'avis.
    let link = choices(SubjectChoice::Link(maths.clone()));
    let report = pupil.decided(&usual(), &link);
    assert_eq!((report.lessons_added, report.grades_added), (2, 1));
    assert_eq!(pupil.day("2030-01-07")[0].subject, maths);
    assert_eq!(pupil.done(&usual()), Report::default());
}

fn pupil_subject(store: &Store) -> SubjectId {
    let other = pupil(store, "Autre");
    let details = SubjectDetails::new("Maths", PALETTE[0]);
    subjects::create(store, &other, details).unwrap().id
}

/// L'établissement renomme une matière : son identifiant change avec elle.
#[test]
fn a_renamed_subject_brings_no_second_grade_nor_lesson() {
    let pupil = Pupil::new("renamed");
    let first = pupil.done(&usual());
    let maths = first
        .subjects
        .iter()
        .find(|s| s.name == "MATHEMATIQUES")
        .unwrap();
    let mut renamed = source(
        vec![lesson("2030-01-07", "08:00", "09:00", "maths-expertes")],
        vec![grade("2030-01-07", "maths-expertes", 0, 15.0)],
    );
    renamed.subjects = Ok(Reading::Available(vec![Subject {
        external_id: "maths-expertes".into(),
        label: "MATHS EXPERTES".into(),
    }]));
    let choices = Choices {
        subjects: [(
            "maths-expertes".into(),
            SubjectChoice::Link(maths.subject.clone()),
        )]
        .into(),
        ..Choices::default()
    };
    // « MATHEMATIQUES » n'est plus citée : est-ce la même ? L'élève le dit.
    let trial = pupil.asked(&renamed, &Choices::default());
    assert!(
        matches!(&trial.questions[..], [Question::Subject { remote, .. }]
        if remote == "maths-expertes")
    );
    let report = pupil.decided(&renamed, &choices);
    assert_eq!((report.lessons_added, report.grades_added), (0, 0));
    assert_eq!(pupil.exams().len(), 2);
    assert_eq!(pupil.day("2030-01-07").len(), 1);
}

/// Les rangs se décalent quand une note s'ajoute le même jour.
#[test]
fn shifted_ranks_never_overwrite_another_grade() {
    let pupil = Pupil::new("ranks");
    let on = |values: &[f64]| {
        let grades = values
            .iter()
            .enumerate()
            .map(|(rank, value)| grade("2030-01-07", "maths", rank, *value))
            .collect();
        source(vec![], grades)
    };
    pupil.done(&on(&[15.0]));
    let first = pupil.exams().remove(0);
    let report = pupil.done(&on(&[12.0, 15.0]));
    assert_eq!((report.grades_added, report.grades_updated), (1, 0));
    assert_eq!(
        exams::exam(&pupil.store, &pupil.owner, &first.id),
        Ok(first)
    );
    // Deux notes égales restent deux notes.
    assert_eq!(pupil.done(&on(&[12.0, 15.0, 15.0])).grades_added, 1);
    assert_eq!(pupil.done(&on(&[12.0, 15.0, 15.0])), Report::default());

    // Laquelle a été corrigée ? L'élève le dit.
    let changed = on(&[13.0, 15.0, 15.0]);
    let trial = pupil.asked(&changed, &Choices::default());
    let [
        Question::Grade {
            remote, candidates, ..
        },
    ] = &trial.questions[..]
    else {
        panic!("{:?}", trial.questions);
    };
    let twelve = pupil
        .exams()
        .into_iter()
        .find(|e| score(e) == Some(1200))
        .unwrap()
        .id;
    assert_eq!(candidates[..], std::slice::from_ref(&twelve)[..]);
    let choices = Choices {
        grades: [(remote.clone(), GradeChoice::Same(twelve.clone()))].into(),
        ..Choices::default()
    };
    assert_eq!(pupil.decided(&changed, &choices).grades_updated, 1);
    assert_eq!(pupil.exams().len(), 3);
    let exam = exams::exam(&pupil.store, &pupil.owner, &twelve).unwrap();
    assert_eq!(score(&exam), Some(1300));
    assert_eq!(pupil.done(&changed), Report::default());
}

#[test]
fn a_single_grade_corrected_by_the_teacher_is_updated() {
    let pupil = Pupil::new("teacher");
    pupil.done(&usual());
    let new = source(vec![], vec![grade("2030-01-07", "maths", 0, 16.0)]);
    assert_eq!(pupil.done(&new).grades_updated, 1);
    assert_eq!(score(&pupil.exams()[0]), Some(1600));
    assert_eq!(pupil.exams().len(), 2);
}

#[test]
fn a_grade_close_to_a_typed_exam_is_asked_before_writing() {
    let pupil = Pupil::new("similar");
    let maths = pupil.subject("Mathématiques");
    let mut typed = pupil.manual_exam(&maths, "2030-01-04");
    typed.details.coefficient = Some(Coefficient::from_hundredths(300).unwrap());
    typed.details.scale = Some(Scale::from_hundredths(1000).unwrap());
    let typed = exams::update(
        &pupil.store,
        &pupil.owner,
        &typed.id,
        typed.version,
        typed.details,
    )
    .unwrap();
    let new = source(
        vec![],
        vec![
            grade("2030-01-07", "maths", 0, 15.0),
            grade("2030-01-08", "maths", 0, 11.0),
        ],
    );
    let trial = pupil.asked(&new, &Choices::default());
    assert_eq!(trial.questions.len(), 2);
    let same = GradeChoice::Same(typed.id.clone());
    // La même évaluation ne reçoit pas deux notes.
    let twice = Choices {
        grades: [
            ("2030-01-07|maths|0".into(), same.clone()),
            ("2030-01-08|maths|0".into(), same.clone()),
        ]
        .into(),
        ..Choices::default()
    };
    // La seconde n'a plus rien à quoi ressembler : elle est nouvelle.
    let report = pupil.decided(&new, &twice);
    assert_eq!((report.grades_linked, report.grades_added), (1, 1));
    let after = exams::exam(&pupil.store, &pupil.owner, &typed.id).unwrap();
    assert_eq!(score(&after), Some(1500));
    assert_eq!(after.details.scale.unwrap().hundredths(), 2000);
    // Date et coefficient de l'élève.
    assert_eq!(after.details.date, date("2030-01-04"));
    assert_eq!(after.details.coefficient, typed.details.coefficient);
    assert_eq!(after.source, ExamSource::Manual);
    assert_eq!(pupil.done(&new), Report::default());
}

#[test]
fn a_typed_slot_receives_only_the_cancellations() {
    let pupil = Pupil::new("typed-slot");
    let maths = pupil.subject("Mathématiques");
    pupil.subject("Anglais");
    let typed = pupil.slot(SlotDetails::new(
        maths,
        Weekday::Mon,
        hours("08:00", "09:00"),
        date("2029-09-03"),
    ));
    let report = pupil.done(&usual());
    // Mêmes jour, heures et matière : aucun second cours, aucune question.
    assert_eq!((report.lessons_linked, report.lessons_added), (2, 1));
    assert_eq!(pupil.day("2030-01-07").len(), 1);
    let mut cancelled = usual();
    if let Ok(Reading::Available(lessons)) = &mut cancelled.lessons {
        lessons[0].cancelled = Some(true);
        lessons[1].place = Some("Ailleurs".into());
    }
    pupil.done(&cancelled);
    let slot = timetable::slot(&pupil.store, &pupil.owner, &typed.id).unwrap();
    assert_eq!(
        (slot.source, &slot.details),
        (SlotSource::Manual, &typed.details)
    );
    assert_eq!(
        slot.exceptions.into_iter().collect::<Vec<_>>(),
        [(date("2030-01-07"), Change::Cancelled)]
    );
}

#[test]
fn an_overlapping_slot_is_asked_once_and_the_answer_is_kept() {
    for (choice, added, shown) in [(SlotChoice::Follow, 0, 1), (SlotChoice::Separate, 2, 3)] {
        let pupil = Pupil::new("overlap");
        let maths = pupil.subject("Mathématiques");
        let typed = pupil.slot(SlotDetails::new(
            maths,
            Weekday::Mon,
            hours("08:00", "10:00"),
            date("2029-09-03"),
        ));
        let on = |day: &str, cancelled| {
            let mut first = lesson(day, "08:00", "08:55", "maths");
            first.cancelled = Some(cancelled);
            vec![first, lesson(day, "09:00", "09:55", "maths")]
        };
        let monday = source(on("2030-01-07", true), vec![]);
        let trial = pupil.asked(&monday, &Choices::default());
        assert_eq!(
            trial.questions,
            [Question::Slot {
                slot: typed.id.clone(),
                day: date("2030-01-07"),
                hours: hours("08:00", "08:55"),
                lessons: 2
            }]
        );
        let choices = Choices {
            slots: [(typed.id.clone(), choice)].into(),
            ..Choices::default()
        };
        assert_eq!(pupil.decided(&monday, &choices).lessons_added, added);
        let entries = pupil.day("2030-01-07");
        assert_eq!(entries.len(), shown);
        // La moitié du créneau a lieu : il n'est pas annulé.
        let own = entries.iter().find(|e| e.slot == typed.id).unwrap();
        assert_eq!(own.status, Status::Planned);
        // La semaine suivante ne repose pas la question.
        let next = source(on("2030-01-14", false), vec![]);
        assert_eq!(pupil.done(&next).lessons_added, added);
    }
}

#[test]
fn an_unknown_state_is_never_shown_as_maintained() {
    let pupil = Pupil::new("unknown");
    let mut unknown = lesson("2030-01-07", "08:00", "09:00", "maths");
    unknown.cancelled = None;
    let source = source(vec![unknown], vec![]);
    assert_eq!(pupil.done(&source).uncertain, 1);
    assert!(pupil.day("2030-01-07").is_empty());
    let mut cancelled = usual();
    if let Ok(Reading::Available(lessons)) = &mut cancelled.lessons {
        lessons[0].cancelled = Some(true);
    }
    pupil.done(&cancelled);
    assert_eq!(pupil.done(&source).uncertain, 1);
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Cancelled);
}

#[test]
fn hostile_values_are_counted_and_never_written() {
    let pupil = Pupil::new("hostile");
    let good = lesson("2030-01-07", "08:00", "09:00", "maths");
    let with = |change: fn(&mut Lesson)| {
        let mut lesson = good.clone();
        lesson.external_id = "autre".into();
        change(&mut lesson);
        lesson
    };
    let lessons = vec![
        good.clone(),
        good.clone(),
        with(|l| l.date = "2030-02-30".into()),
        with(|l| l.date = "+2030-01-08".into()),
        with(|l| l.start = "25:00".into()),
        with(|l| l.end = "07:00".into()),
        with(|l| l.subject_id = None),
        with(|l| l.subject_id = Some("inconnue".into())),
        with(|l| l.external_id = "x".repeat(1_000)),
        with(|l| l.external_id = String::new()),
    ];
    let mut source = source(lessons, vec![]);
    // Les dates impossibles passent le filtre du faux fournisseur, pas la lecture.
    let report = pupil.done(&source);
    assert_eq!(report.lessons_added, 1);
    assert!(report.skipped >= 7, "{}", report.skipped);
    source.lessons = Ok(Reading::Available(vec![good; 5_001]));
    assert_eq!(
        import::fetch(&source, today()).err(),
        Some(ReadError::Incompatible)
    );
}

/// P11 : une correspondance ne sert qu'à son profil.
#[test]
fn two_profiles_never_share_an_import() {
    let pupil = Pupil::new("profiles");
    pupil.done(&usual());
    let store = &pupil.store;
    let other = self::pupil(store, "Autre");
    let batch = import::fetch(&usual(), today()).unwrap();
    let choices = Choices::default();
    assert_eq!(
        import::import(store, &other, &pupil.school, &batch, &choices, NOW),
        Err(Failure::NotFound)
    );
    for refused in [
        import::ready(store, &other, &pupil.school, NOW),
        import::connected(store, &other, &pupil.school),
        import::disconnect(store, &other, &pupil.school, Imported::Erase),
        import::declare_consent(store, &other, Some(&pupil.school), NOW).map(drop),
    ] {
        assert_eq!(refused, Err(Failure::NotFound));
    }
    assert_eq!(import::schools(store, &other), Ok(vec![]));
    assert_eq!(
        import::schools(store, &ProfileId::new("?")),
        Err(Failure::NotFound)
    );
    let school = link(store, &other);
    let done = import::import(store, &other, &school, &batch, &choices, NOW).unwrap();
    assert!(matches!(done, Import::Done(r) if r.grades_added == 2));
    assert_eq!(pupil.exams().len(), 2);
    assert_eq!(pupil.done(&usual()), Report::default());
}

#[test]
fn a_second_school_disconnects_the_first() {
    let pupil = Pupil::new("schools");
    let second = link(&pupil.store, &pupil.owner);
    let connected: Vec<_> = import::schools(&pupil.store, &pupil.owner)
        .unwrap()
        .into_iter()
        .map(|s| s.connected)
        .collect();
    assert_eq!(connected, [false, true]);
    assert_eq!(
        import::ready(&pupil.store, &pupil.owner, &second, NOW),
        Ok(())
    );
}

/// L'attente après « trop d'essais » survit à une fermeture et vaut pour tous.
#[test]
fn the_wait_survives_a_restart_and_covers_every_profile() {
    let pupil = Pupil::new("wait");
    let hour = Duration::from_secs(3600);
    import::postpone(&pupil.store, &pupil.owner, &pupil.school, hour, NOW).unwrap();
    let store = Store::open(pupil.db.path()).unwrap();
    let other = self::pupil(&store, "Autre");
    let school = link(&store, &other);
    for (after, expected) in [(0, Some(3601)), (3600, Some(1)), (3601, None)] {
        let left = import::waiting(&store, NOW + after).unwrap();
        assert_eq!(left.map(|w| w.as_secs()), expected);
    }
    assert!(matches!(
        import::ready(&store, &other, &school, NOW),
        Err(Failure::Wait(_))
    ));
    // Une horloge remise en arrière n'allonge pas l'attente sans fin.
    let left = import::waiting(&store, 0).unwrap().unwrap();
    assert_eq!(left, 24 * hour);
}

/// Un profil sans import garde toutes ses saisies, et aucune table d'import.
#[test]
fn a_profile_without_a_school_stays_fully_manual() {
    let db = TempDb::new("manual");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let details = SubjectDetails::new("Maths", PALETTE[0]);
    let maths = subjects::create(&store, &owner, details).unwrap().id;
    let chapter =
        courses::create_chapter(&store, &owner, &maths, ChapterDetails::new("Suites")).unwrap();
    let details = SlotDetails::new(
        maths.clone(),
        Weekday::Mon,
        hours("08:00", "09:00"),
        date("2030-01-07"),
    );
    let slot = timetable::create_slot(&store, &owner, details).unwrap();
    let day = date("2030-01-14");
    let slot = timetable::change(
        &store,
        &owner,
        &slot.id,
        slot.version,
        day,
        Change::Cancelled,
    )
    .unwrap();
    let mut details = ExamDetails::new(maths, vec![chapter.id], ExamKind::Test, today());
    details.scale = Some(Scale::from_hundredths(2000).unwrap());
    details.outcome = Some(Outcome::Score(1200));
    let exam = exams::create(&store, &owner, details).unwrap();
    exams::delete(&store, &owner, &exam.id, exam.version).unwrap();
    timetable::delete_slot(&store, &owner, &slot.id, slot.version).unwrap();
    assert_eq!(import::schools(&store, &owner), Ok(vec![]));
    assert_eq!(import::waiting(&store, NOW), Ok(None));
    assert!(!dump(&db).iter().any(|line| line.starts_with("school")));
}

/// Relecture de #114 : une note écartée ou retirée ne prête pas sa place à une autre.
#[test]
fn another_grade_never_replaces_one_that_is_no_longer_read() {
    let pupil = Pupil::new("replaced");
    pupil.done(&source(vec![], vec![grade("2030-01-07", "maths", 1, 15.0)]));
    let first = pupil.exams().remove(0);
    let mut over = grade("2030-01-07", "maths", 1, 22.0);
    over.bonus = true;
    let second = grade("2030-01-07", "maths", 2, 12.0);
    let next = source(vec![], vec![over, second]);
    let trial = pupil.asked(&next, &Choices::default());
    assert!(
        matches!(&trial.questions[..], [Question::Grade { candidates, .. }]
        if candidates[..] == [first.id.clone()])
    );
    let choices = Choices {
        grades: [("2030-01-07|maths|2".into(), GradeChoice::New)].into(),
        ..Choices::default()
    };
    assert_eq!(pupil.decided(&next, &choices).grades_added, 1);
    assert_eq!(
        exams::exam(&pupil.store, &pupil.owner, &first.id),
        Ok(first)
    );
    assert_eq!(pupil.done(&next).grades_added, 0);
    assert_eq!(pupil.exams().len(), 2);
}

#[test]
fn a_grade_moved_to_another_day_is_asked_and_not_doubled() {
    let pupil = Pupil::new("moved-grade");
    pupil.done(&source(vec![], vec![grade("2030-01-07", "maths", 0, 15.0)]));
    let first = pupil.exams().remove(0);
    let moved = source(vec![], vec![grade("2030-01-08", "maths", 0, 15.0)]);
    let trial = pupil.asked(&moved, &Choices::default());
    assert_eq!(trial.questions.len(), 1);
    let same = Choices {
        grades: [(
            "2030-01-08|maths|0".into(),
            GradeChoice::Same(first.id.clone()),
        )]
        .into(),
        ..Choices::default()
    };
    pupil.decided(&moved, &same);
    let exams = pupil.exams();
    assert_eq!(exams.len(), 1);
    assert_eq!(exams[0].id, first.id);
    assert_eq!(exams[0].details.date, date("2030-01-08"));
    assert_eq!(pupil.done(&moved), Report::default());
}

#[test]
fn a_typed_result_that_differs_is_asked() {
    for (typed, out_of) in [(750, 1000), (1450, 2000)] {
        let pupil = Pupil::new("typed-result");
        let maths = pupil.subject("Mathématiques");
        let mut exam = pupil.manual_exam(&maths, "2030-01-07");
        exam.details.scale = Some(Scale::from_hundredths(out_of).unwrap());
        exam.details.outcome = Some(Outcome::Score(typed));
        let (store, owner) = (&pupil.store, &pupil.owner);
        let exam = exams::update(store, owner, &exam.id, exam.version, exam.details).unwrap();
        let new = source(vec![], vec![grade("2030-01-07", "maths", 0, 15.0)]);
        assert_eq!(pupil.asked(&new, &Choices::default()).questions.len(), 1);
        let same = GradeChoice::Same(exam.id.clone());
        let choices = Choices {
            grades: [("2030-01-07|maths|0".into(), same)].into(),
            ..Choices::default()
        };
        assert_eq!(pupil.decided(&new, &choices).grades_linked, 1);
        // La saisie de l'élève l'emporte, note et barème ensemble.
        let after = pupil.exams();
        assert_eq!(after.len(), 1);
        assert_eq!(score(&after[0]), Some(typed));
        assert_eq!(after[0].details.scale, exam.details.scale);
        assert_eq!(pupil.done(&new), Report::default());
    }
}

#[test]
fn a_typed_slot_is_not_cancelled_while_a_lesson_is_uncertain() {
    let pupil = Pupil::new("half-known");
    let maths = pupil.subject("Mathématiques");
    let typed = pupil.slot(SlotDetails::new(
        maths,
        Weekday::Mon,
        hours("08:00", "10:00"),
        date("2029-09-03"),
    ));
    let on = |second| {
        let mut lessons = vec![
            lesson("2030-01-07", "08:00", "09:00", "maths"),
            lesson("2030-01-07", "09:00", "10:00", "maths"),
        ];
        lessons[0].cancelled = Some(true);
        lessons[1].cancelled = second;
        source(lessons, vec![])
    };
    let choices = Choices {
        slots: [(typed.id, SlotChoice::Follow)].into(),
        ..Choices::default()
    };
    let report = pupil.decided(&on(None), &choices);
    assert_eq!((report.cancelled, report.uncertain), (0, 1));
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Planned);
    // L'état connu, l'annulation suit.
    assert_eq!(pupil.done(&on(Some(true))).cancelled, 1);
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Cancelled);
}

#[test]
fn a_cancellation_shared_with_the_source_stays_the_students() {
    let pupil = Pupil::new("shared-cancellation");
    let (store, owner) = (&pupil.store, &pupil.owner);
    pupil.done(&usual());
    let slot = pupil.day("2030-01-14")[0].slot.clone();
    let version = timetable::slot(store, owner, &slot).unwrap().version;
    let day = date("2030-01-14");
    timetable::change(store, owner, &slot, version, day, Change::Cancelled).unwrap();
    let mut cancelled = usual();
    if let Ok(Reading::Available(lessons)) = &mut cancelled.lessons {
        lessons[1].cancelled = Some(true);
    }
    assert_eq!(pupil.done(&cancelled).cancelled, 0);
    assert_eq!(pupil.done(&usual()).restored, 0);
    assert_eq!(pupil.day("2030-01-14")[0].status, Status::Cancelled);
}

#[test]
fn an_older_batch_or_a_shorter_wait_never_shortens_the_wait() {
    let pupil = Pupil::new("longest-wait");
    let (store, owner, school) = (&pupil.store, &pupil.owner, &pupil.school);
    let hour = Duration::from_secs(3600);
    import::postpone(store, owner, school, hour, NOW).unwrap();
    import::postpone(store, owner, school, Duration::from_secs(60), NOW).unwrap();
    pupil.done(&usual());
    let left = import::waiting(store, NOW).unwrap().unwrap();
    assert_eq!(left, hour + Duration::from_secs(1));
}

/// Une attente écrite par une horloge en avance finit au plus un jour après.
#[test]
fn a_wrong_clock_never_blocks_for_more_than_a_day() {
    let pupil = Pupil::new("clock");
    let (store, owner, school) = (&pupil.store, &pupil.owner, &pupil.school);
    let day = 24 * 3600;
    let hour = Duration::from_secs(3600);
    import::postpone(store, owner, school, hour, NOW + 365 * day).unwrap();
    assert!(import::waiting(store, NOW).unwrap().unwrap().as_secs() <= day as u64);
    assert_eq!(import::waiting(store, NOW + day), Ok(None));
    assert_eq!(import::ready(store, owner, school, NOW + day), Ok(()));
}

#[test]
fn identical_hours_win_over_a_kept_answer_and_another_slot() {
    let pupil = Pupil::new("exact-hours");
    let maths = pupil.subject("Mathématiques");
    let details = |start, end| {
        let first = date("2029-09-03");
        SlotDetails::new(maths.clone(), Weekday::Mon, hours(start, end), first)
    };
    let long = pupil.slot(details("08:00", "10:00"));
    let choices = Choices {
        slots: [(long.id.clone(), SlotChoice::Separate)].into(),
        ..Choices::default()
    };
    let monday = |day, end| source(vec![lesson(day, "08:00", end, "maths")], vec![]);
    let report = pupil.decided(&monday("2030-01-07", "09:00"), &choices);
    assert_eq!(report.lessons_added, 1);
    assert_eq!(pupil.done(&monday("2030-01-14", "10:00")).lessons_linked, 1);
    assert_eq!(pupil.day("2030-01-14").len(), 1);

    // Un second créneau aux heures exactes : aucune question sur le premier.
    let pupil = Pupil::new("exact-second");
    let maths = pupil.subject("Mathématiques");
    for (start, end) in [("08:00", "10:00"), ("09:00", "10:00")] {
        let first = date("2029-09-03");
        pupil.slot(SlotDetails::new(
            maths.clone(),
            Weekday::Mon,
            hours(start, end),
            first,
        ));
    }
    let lesson = lesson("2030-01-07", "09:00", "10:00", "maths");
    assert_eq!(pupil.done(&source(vec![lesson], vec![])).lessons_linked, 1);
}

#[test]
fn asking_for_a_new_subject_is_honoured_even_if_one_looks_alike() {
    let pupil = Pupil::new("lookalike");
    let plus = pupil.subject("C++");
    let mut source = source(vec![], vec![grade("2030-01-07", "c", 0, 15.0)]);
    source.subjects = Ok(Reading::Available(vec![Subject {
        external_id: "c".into(),
        label: "C".into(),
    }]));
    let choices = Choices {
        subjects: [("c".into(), SubjectChoice::Create)].into(),
        ..Choices::default()
    };
    let report = pupil.decided(&source, &choices);
    assert!(report.subjects[0].created);
    assert_ne!(report.subjects[0].subject, plus);
}

#[test]
fn a_connection_that_failed_leaves_no_school_behind() {
    let db = TempDb::new("ghost");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    for _ in 0..3 {
        import::declare_consent(&store, &owner, None, NOW).unwrap();
    }
    // Même après un « trop d'essais » dont l'attente est finie.
    for turn in 0..3 {
        let now = NOW + turn * 7200;
        let id = import::declare_consent(&store, &owner, None, now)
            .unwrap()
            .id;
        import::postpone(&store, &owner, &id, Duration::from_secs(3600), now).unwrap();
    }
    assert_eq!(import::schools(&store, &owner).unwrap().len(), 1);
}

/// Seconde relecture de #114 : sans ses cours, rien ne lèverait plus l'annulation.
#[test]
fn erasing_also_lifts_the_cancellations_of_the_import() {
    let pupil = Pupil::new("erase-cancelled");
    let maths = pupil.subject("Mathématiques");
    pupil.subject("Anglais");
    let first = date("2029-09-03");
    let typed = pupil.slot(SlotDetails::new(
        maths,
        Weekday::Mon,
        hours("08:00", "09:00"),
        first,
    ));
    let (store, owner) = (&pupil.store, &pupil.owner);
    let own = date("2030-01-14");
    timetable::change(
        store,
        owner,
        &typed.id,
        typed.version,
        own,
        Change::Cancelled,
    )
    .unwrap();
    let mut cancelled = usual();
    if let Ok(Reading::Available(lessons)) = &mut cancelled.lessons {
        lessons[0].cancelled = Some(true);
        lessons[1].cancelled = Some(true);
    }
    assert_eq!(pupil.done(&cancelled).cancelled, 1);
    import::disconnect(store, owner, &pupil.school, Imported::Erase).unwrap();
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Planned);
    // Celle de l'élève reste.
    assert_eq!(pupil.day("2030-01-14")[0].status, Status::Cancelled);
}

#[test]
fn a_doubt_prevents_a_cancellation_but_never_keeps_one() {
    let pupil = Pupil::new("doubt");
    let maths = pupil.subject("Mathématiques");
    let typed = pupil.slot(SlotDetails::new(
        maths,
        Weekday::Mon,
        hours("08:00", "10:00"),
        date("2029-09-03"),
    ));
    let on = |states: &[Option<bool>]| {
        let times = [("08:00", "09:00"), ("09:00", "10:00")];
        let lessons = states.iter().zip(times).map(|(state, (start, end))| {
            let mut lesson = lesson("2030-01-07", start, end, "maths");
            lesson.cancelled = *state;
            lesson
        });
        source(lessons.collect(), vec![])
    };
    let choices = Choices {
        slots: [(typed.id, SlotChoice::Follow)].into(),
        ..Choices::default()
    };
    let status = || pupil.day("2030-01-07")[0].status;
    pupil.decided(&on(&[Some(true)]), &choices);
    assert_eq!(status(), Status::Cancelled);
    // Rétabli, pendant qu'un autre cours paraît sans état connu.
    assert_eq!(pupil.done(&on(&[Some(false), None])).restored, 1);
    assert_eq!(status(), Status::Planned);
    pupil.done(&on(&[Some(true), Some(false)]));
    assert_eq!(pupil.done(&on(&[None, Some(true)])).cancelled, 0);
    assert_eq!(status(), Status::Planned);
    assert_eq!(pupil.done(&on(&[Some(true), Some(true)])).cancelled, 1);
}

#[test]
fn a_grade_moved_and_replaced_the_same_day_is_asked() {
    let pupil = Pupil::new("moved-replaced");
    pupil.done(&source(vec![], vec![grade("2030-01-07", "maths", 0, 15.0)]));
    let first = pupil.exams().remove(0);
    let next = source(
        vec![],
        vec![
            grade("2030-01-07", "maths", 0, 8.0),
            grade("2030-01-08", "maths", 0, 15.0),
        ],
    );
    assert_eq!(pupil.asked(&next, &Choices::default()).questions.len(), 2);
    let choices = Choices {
        grades: [
            ("2030-01-07|maths|0".into(), GradeChoice::New),
            (
                "2030-01-08|maths|0".into(),
                GradeChoice::Same(first.id.clone()),
            ),
        ]
        .into(),
        ..Choices::default()
    };
    assert_eq!(pupil.decided(&next, &choices).grades_added, 1);
    let after = exams::exam(&pupil.store, &pupil.owner, &first.id).unwrap();
    assert_eq!(score(&after), Some(1500));
    assert_eq!(after.details.date, date("2030-01-08"));
    assert_eq!(pupil.exams().len(), 2);
    assert_eq!(pupil.done(&next), Report::default());
}

#[test]
fn an_invisible_subject_name_does_not_block_the_import() {
    let pupil = Pupil::new("invisible");
    let mut source = usual();
    if let Ok(Reading::Available(subjects)) = &mut source.subjects {
        subjects[1].label = format!("{}A", "\u{200d}".repeat(130));
    }
    let report = pupil.done(&source);
    assert_eq!((report.lessons_added, report.grades_added), (2, 1));
    assert_eq!(report.skipped, 2);
}

/// Relecture finale de #114 : le rang d'arrivée était déjà connu en base.
#[test]
fn a_grade_moved_next_to_another_one_is_asked() {
    let pupil = Pupil::new("moved-beside");
    pupil.done(&source(
        vec![],
        vec![
            grade("2030-01-07", "maths", 0, 15.0),
            grade("2030-01-08", "maths", 0, 12.0),
        ],
    ));
    let before = pupil.exams();
    let next = source(
        vec![],
        vec![
            grade("2030-01-07", "maths", 0, 8.0),
            grade("2030-01-08", "maths", 0, 15.0),
            grade("2030-01-08", "maths", 1, 12.0),
        ],
    );
    let trial = pupil.asked(&next, &Choices::default());
    assert_eq!(trial.questions.len(), 2);
    let same = GradeChoice::Same(before[0].id.clone());
    let choices = Choices {
        grades: [
            ("2030-01-07|maths|0".into(), GradeChoice::New),
            ("2030-01-08|maths|0".into(), same),
        ]
        .into(),
        ..Choices::default()
    };
    pupil.decided(&next, &choices);
    let after = exams::exam(&pupil.store, &pupil.owner, &before[0].id).unwrap();
    assert_eq!(score(&after), Some(1500));
    assert_eq!(pupil.exams().len(), 3);
    assert_eq!(pupil.done(&next), Report::default());
}

#[test]
fn erasing_a_school_keeps_a_cancellation_another_one_confirms() {
    let mut pupil = Pupil::new("two-schools");
    let maths = pupil.subject("Mathématiques");
    pupil.subject("Anglais");
    pupil.slot(SlotDetails::new(
        maths,
        Weekday::Mon,
        hours("08:00", "09:00"),
        date("2029-09-03"),
    ));
    let mut cancelled = usual();
    if let Ok(Reading::Available(lessons)) = &mut cancelled.lessons {
        lessons[0].cancelled = Some(true);
    }
    pupil.done(&cancelled);
    let second = link(&pupil.store, &pupil.owner);
    let first = std::mem::replace(&mut pupil.school, second);
    let batch = import::fetch(&cancelled, today()).unwrap();
    // Les notes de l'ancien établissement ressemblent aux nouvelles : à part ici.
    let choices = Choices {
        grades: [
            ("2030-01-07|maths|0".into(), GradeChoice::Ignore),
            ("2030-01-08|anglais|0".into(), GradeChoice::Ignore),
        ]
        .into(),
        ..Choices::default()
    };
    let (store, owner) = (&pupil.store, &pupil.owner);
    let done = import::import(store, owner, &pupil.school, &batch, &choices, NOW).unwrap();
    assert!(matches!(done, Import::Done(_)));
    import::disconnect(store, owner, &first, Imported::Erase).unwrap();
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Cancelled);
    // Et le nouveau peut la lever.
    assert_eq!(pupil.done(&usual()).restored, 1);
    assert_eq!(pupil.day("2030-01-07")[0].status, Status::Planned);
}

/// Deux jours voisins changent ensemble : l'ordre des jours n'y change rien.
#[test]
fn a_value_taken_by_an_earlier_day_is_asked() {
    let pupil = Pupil::new("earlier-day");
    let on = |first, second| {
        let grades = vec![
            grade("2030-01-07", "maths", 0, first),
            grade("2030-01-08", "maths", 0, second),
        ];
        source(vec![], grades)
    };
    pupil.done(&on(12.0, 15.0));
    let next = on(15.0, 8.0);
    let trial = pupil.asked(&next, &Choices::default());
    assert!(
        matches!(&trial.questions[..], [Question::Grade { remote, .. }]
        if remote == "2030-01-08|maths|0")
    );
    let choices = Choices {
        grades: [("2030-01-08|maths|0".into(), GradeChoice::New)].into(),
        ..Choices::default()
    };
    pupil.decided(&next, &choices);
    assert_eq!(pupil.done(&next), Report::default());
}

/// L'annulation passe à l'établissement connecté, et jamais malgré un doute.
#[test]
fn an_inherited_cancellation_goes_to_the_connected_school_without_a_doubt() {
    // Identifiants tirés au hasard : plusieurs essais éprouvent l'ordre.
    for doubt in [false, false, false, false, true] {
        let mut pupil = Pupil::new("heirs");
        let maths = pupil.subject("Mathématiques");
        let typed = pupil.slot(SlotDetails::new(
            maths,
            Weekday::Mon,
            hours("08:00", "10:00"),
            date("2029-09-03"),
        ));
        let on = |first, second| {
            let mut lessons = vec![
                lesson("2030-01-07", "08:00", "09:00", "maths"),
                lesson("2030-01-07", "09:00", "10:00", "maths"),
            ];
            lessons[0].cancelled = first;
            lessons[1].cancelled = second;
            source(lessons, vec![])
        };
        let choices = Choices {
            slots: [(typed.id.clone(), SlotChoice::Follow)].into(),
            ..Choices::default()
        };
        let all = on(Some(true), Some(true));
        assert_eq!(pupil.decided(&all, &choices).cancelled, 1);
        let first = pupil.school.clone();
        if !doubt {
            pupil.school = link(&pupil.store, &pupil.owner);
            pupil.decided(&all, &choices);
        }
        pupil.school = link(&pupil.store, &pupil.owner);
        let last = if doubt { on(Some(true), None) } else { all };
        pupil.decided(&last, &choices);
        import::disconnect(&pupil.store, &pupil.owner, &first, Imported::Erase).unwrap();
        let status = || pupil.day("2030-01-07")[0].status;
        if doubt {
            assert_eq!(status(), Status::Planned);
        } else {
            assert_eq!(status(), Status::Cancelled);
            pupil.done(&on(Some(false), Some(false)));
            assert_eq!(status(), Status::Planned);
        }
    }
}

/// Deux établissements se contredisent : l'élève ne doit pas manquer le cours.
#[test]
fn a_lesson_one_school_maintains_is_never_shown_cancelled() {
    let state = |cancelled| {
        let mut lesson = lesson("2030-01-07", "08:00", "09:00", "maths");
        lesson.cancelled = Some(cancelled);
        source(vec![lesson], vec![])
    };
    let day = date("2030-01-07");
    let two = |test: &str| {
        let pupil = Pupil::new(test);
        let maths = pupil.subject("Mathématiques");
        let hours = hours("08:00", "09:00");
        let slot = pupil.slot(SlotDetails::new(maths, Weekday::Mon, hours, day));
        (pupil, slot)
    };
    let status = |pupil: &Pupil| {
        let entries = pupil.day("2030-01-07");
        assert_eq!(entries.len(), 1);
        entries[0].status
    };
    let other = |pupil: &mut Pupil| {
        let second = link(&pupil.store, &pupil.owner);
        std::mem::replace(&mut pupil.school, second)
    };
    let back = |pupil: &mut Pupil, school: SchoolId| {
        let (store, owner) = (&pupil.store, &pupil.owner);
        import::declare_consent(store, owner, Some(&school), NOW).unwrap();
        import::connected(store, owner, &school).unwrap();
        std::mem::replace(&mut pupil.school, school)
    };

    // Le premier annule, le second maintient, qu'il ait ou non vu l'annulation.
    for seen in [false, true] {
        let (mut pupil, _) = two("contradiction");
        assert_eq!(pupil.done(&state(true)).cancelled, 1);
        let first = other(&mut pupil);
        if seen {
            pupil.done(&state(true));
            assert_eq!(status(&pupil), Status::Cancelled);
        }
        assert_eq!(pupil.done(&state(false)).restored, 1);
        assert_eq!(status(&pupil), Status::Planned);
        assert_eq!(pupil.done(&state(false)), Report::default());

        // Le premier annonce encore l'annulation : à vérifier, jamais annulé.
        let second = back(&mut pupil, first);
        for _ in 0..2 {
            let report = pupil.done(&state(true));
            assert_eq!((report.cancelled, report.uncertain), (0, 1));
            assert_eq!(status(&pupil), Status::Planned);
        }
        // Le second effacé, plus rien ne contredit l'annulation.
        import::disconnect(&pupil.store, &pupil.owner, &second, Imported::Erase).unwrap();
        assert_eq!(pupil.done(&state(true)).cancelled, 1);
        assert_eq!(status(&pupil), Status::Cancelled);
    }

    // Dans l'autre ordre.
    let (mut pupil, _) = two("contradiction-reversed");
    pupil.done(&state(false));
    other(&mut pupil);
    let report = pupil.done(&state(true));
    assert_eq!((report.cancelled, report.uncertain), (0, 1));
    assert_eq!(status(&pupil), Status::Planned);

    // L'élève rétablit le cours, le second le maintient, puis l'élève l'annule.
    let (mut pupil, slot) = two("contradiction-twice");
    let change = |pupil: &Pupil, change: Option<Change>| {
        let (store, owner) = (&pupil.store, &pupil.owner);
        let version = timetable::slot(store, owner, &slot.id).unwrap().version;
        match change {
            Some(change) => timetable::change(store, owner, &slot.id, version, day, change),
            None => timetable::restore(store, owner, &slot.id, version, day),
        }
        .unwrap();
    };
    pupil.done(&state(true));
    change(&pupil, None);
    let first = other(&mut pupil);
    pupil.done(&state(false));
    change(&pupil, Some(Change::Cancelled));
    assert_eq!(pupil.done(&state(false)), Report::default());
    assert_eq!(status(&pupil), Status::Cancelled);
    // Sans ce choix de l'élève, le premier signale bien la contradiction.
    change(&pupil, None);
    back(&mut pupil, first);
    assert_eq!(pupil.done(&state(true)).uncertain, 1);
    assert_eq!(status(&pupil), Status::Planned);

    // L'annulation de l'élève reste la sienne.
    let (mut pupil, slot) = two("contradiction-own");
    let (store, owner) = (&pupil.store, &pupil.owner);
    timetable::change(store, owner, &slot.id, slot.version, day, Change::Cancelled).unwrap();
    pupil.done(&state(true));
    other(&mut pupil);
    assert_eq!(pupil.done(&state(false)).restored, 0);
    assert_eq!(status(&pupil), Status::Cancelled);
}
