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
        vec![grade("2030-01-09", "maths", 0, 9.0)],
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
    // Toutes les matières du profil sont déjà reliées : sans réponse, elle est nouvelle.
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
