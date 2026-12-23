//! Moyenne générale et série datée (MJ-HOME-002). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        average::{ComputedAverages, OnTwenty, Period},
        capacity::NaiveDate,
        course::{ChapterDetails, ChapterId, CourseDetails},
        cycle::Target,
        engine::Score,
        exam::{Exam, ExamDetails, ExamKind, ExamState, Outcome, Scale},
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{Coefficient, PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{Error, averages, courses, engine, exams, profiles, subjects},
};

const TODAY: &str = "2026-12-23";
/// 23 décembre 2026 à 12 h UTC.
const NOON: i64 = 1_798_027_200;

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

#[derive(Clone)]
struct Course {
    subject: SubjectId,
    chapter: ChapterId,
}

fn pupil(store: &Store) -> ProfileId {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn course(store: &Store, owner: &ProfileId, name: &str, coefficient: u32) -> Course {
    let details = SubjectDetails {
        coefficient: Coefficient::from_hundredths(coefficient).unwrap(),
        ..SubjectDetails::new(name, PALETTE[0])
    };
    let subject = subjects::create(store, owner, details).unwrap().id;
    let chapter = ChapterDetails::new("Chapitre");
    let chapter = courses::create_chapter(store, owner, &subject, chapter)
        .unwrap()
        .id;
    Course { subject, chapter }
}

fn planned(course: &Course, day: &str) -> ExamDetails {
    ExamDetails::new(
        course.subject.clone(),
        vec![course.chapter.clone()],
        ExamKind::Test,
        date(day),
    )
}

/// Note de coefficient 1, points et barème au centième.
fn marked(course: &Course, day: &str, points: u32, scale: u32) -> ExamDetails {
    ExamDetails {
        scale: Some(Scale::from_hundredths(scale).unwrap()),
        coefficient: Some(Coefficient::default()),
        outcome: Some(Outcome::Score(points)),
        ..planned(course, day)
    }
}

fn add(store: &Store, owner: &ProfileId, details: ExamDetails) -> Exam {
    exams::create(store, owner, details).unwrap()
}

fn read(store: &Store, owner: &ProfileId, period: Period) -> ComputedAverages {
    averages::averages(store, owner, period, None, NOON).unwrap()
}

fn value(average: Option<OnTwenty>) -> Option<u32> {
    average.map(OnTwenty::hundredths)
}

fn by_subject(found: &ComputedAverages) -> Vec<(SubjectId, u32)> {
    let subjects = found.subjects.iter();
    subjects
        .map(|s| (s.subject.clone(), s.average.hundredths()))
        .collect()
}

fn curve(found: &ComputedAverages) -> Vec<(NaiveDate, u32)> {
    let points = found.points.iter();
    points.map(|p| (p.date, p.general.hundredths())).collect()
}

#[test]
fn seven_of_ten_and_sixteen_of_twenty_make_fifteen() {
    let db = TempDb::new("average-fifteen");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    add(&store, &owner, marked(&maths, "2026-12-01", 700, 1000));
    add(&store, &owner, marked(&maths, "2026-12-08", 1600, 2000));
    drop(store);

    let store = Store::open(db.path()).unwrap();
    let found = read(&store, &owner, Period::Month);
    assert_eq!(by_subject(&found), [(maths.subject.clone(), 1500)]);
    assert_eq!(value(found.general), Some(1500));
    assert_eq!(
        curve(&found),
        [(date("2026-12-01"), 1400), (date("2026-12-08"), 1500)]
    );
    let first = &found.points[0].marks[0];
    assert_eq!(first.subject, maths.subject);
    assert_eq!(first.value.hundredths(), 1400);
}

#[test]
fn marks_then_subjects_are_weighted() {
    let db = TempDb::new("average-weight");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 300);
    let french = course(&store, &owner, "Français", 100);
    // Maths : (8 × 1 + 14 × 2) / 3 = 12. Français : 18, sans que ses trois notes
    // pèsent davantage dans la moyenne générale.
    add(&store, &owner, marked(&maths, "2026-12-01", 800, 2000));
    let double = ExamDetails {
        coefficient: Some(Coefficient::from_hundredths(200).unwrap()),
        ..marked(&maths, "2026-12-02", 1400, 2000)
    };
    add(&store, &owner, double);
    for day in ["2026-12-03", "2026-12-03", "2026-12-04"] {
        add(&store, &owner, marked(&french, day, 1800, 2000));
    }

    let found = read(&store, &owner, Period::Month);
    assert_eq!(
        by_subject(&found),
        [(maths.subject, 1200), (french.subject, 1800)]
    );
    assert_eq!(value(found.general), Some(1350));
    assert_eq!(
        curve(&found),
        [
            (date("2026-12-01"), 800),
            (date("2026-12-02"), 1200),
            (date("2026-12-03"), 1350),
            (date("2026-12-04"), 1350),
        ]
    );
    assert_eq!(found.points[2].marks.len(), 2);
}

#[test]
fn only_the_final_result_is_rounded() {
    let db = TempDb::new("average-round");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    let french = course(&store, &owner, "Français", 100);
    // Maths : 1/3, soit 6,666… sur 20. Français : 0. Ensemble : 3,333… et non
    // 3,34, ce que donnerait la moyenne de 6,67 et de 0.
    add(&store, &owner, marked(&maths, "2026-12-01", 100, 300));
    add(&store, &owner, marked(&french, "2026-12-01", 0, 2000));

    let found = read(&store, &owner, Period::Month);
    assert_eq!(
        by_subject(&found),
        [(maths.subject, 667), (french.subject, 0)]
    );
    assert_eq!(value(found.general), Some(333));
}

#[test]
fn an_absence_and_an_ungraded_test_are_not_zeros() {
    let db = TempDb::new("average-absent");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    let french = course(&store, &owner, "Français", 100);
    add(&store, &owner, marked(&maths, "2026-12-01", 1200, 2000));
    for outcome in [Some(Outcome::Absent), Some(Outcome::NotGraded), None] {
        for course in [&maths, &french] {
            let details = ExamDetails {
                outcome,
                ..marked(course, "2026-12-08", 0, 2000)
            };
            add(&store, &owner, details);
        }
    }
    let cancelled = ExamDetails {
        state: ExamState::Cancelled,
        ..planned(&french, "2026-12-09")
    };
    add(&store, &owner, cancelled);

    let found = read(&store, &owner, Period::Month);
    assert_eq!(by_subject(&found), [(maths.subject.clone(), 1200)]);
    assert_eq!(value(found.general), Some(1200));
    assert_eq!(curve(&found), [(date("2026-12-01"), 1200)]);
    assert!(found.without_coefficient.is_empty());

    // Un vrai zéro, lui, compte.
    add(&store, &owner, marked(&maths, "2026-12-10", 0, 2000));
    assert_eq!(
        value(read(&store, &owner, Period::Month).general),
        Some(600)
    );
}

#[test]
fn a_mark_without_coefficient_is_set_aside_and_named() {
    let db = TempDb::new("average-coefficient");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    let french = course(&store, &owner, "Français", 100);
    add(&store, &owner, marked(&maths, "2026-12-01", 1000, 2000));
    let unweighted = |course, day| ExamDetails {
        coefficient: None,
        ..marked(course, day, 2000, 2000)
    };
    let first = add(&store, &owner, unweighted(&french, "2026-12-02"));
    let second = add(&store, &owner, unweighted(&maths, "2026-12-03"));

    let found = read(&store, &owner, Period::Month);
    assert_eq!(by_subject(&found), [(maths.subject, 1000)]);
    assert_eq!(value(found.general), Some(1000));
    assert_eq!(curve(&found), [(date("2026-12-01"), 1000)]);
    assert_eq!(found.without_coefficient, [first.id, second.id.clone()]);
    assert_eq!(
        found.noted_days,
        Some((date("2026-12-01"), date("2026-12-03")))
    );

    // Une fois le coefficient saisi, la note compte.
    let details = ExamDetails {
        coefficient: Some(Coefficient::default()),
        ..second.details
    };
    exams::update(&store, &owner, &second.id, second.version, details).unwrap();
    let found = read(&store, &owner, Period::Month);
    assert_eq!(value(found.general), Some(1500));
    assert_eq!(found.without_coefficient.len(), 1);
}

#[test]
fn each_period_keeps_its_exact_bounds() {
    let db = TempDb::new("average-period");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    // Pour chaque durée : la veille du premier jour, puis le premier jour.
    for day in [
        "2025-12-23",
        "2025-12-24",
        "2026-09-23",
        "2026-09-24",
        "2026-11-23",
        "2026-11-24",
        TODAY,
        "2026-12-24",
    ] {
        add(&store, &owner, marked(&maths, day, 1000, 2000));
    }
    let days = |period| {
        let found = read(&store, &owner, period);
        assert_eq!(found.window.to, date(TODAY));
        let points = found.points.iter();
        points.map(|p| p.date.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(days(Period::Month), ["2026-11-24", TODAY]);
    assert_eq!(
        days(Period::Quarter),
        ["2026-09-24", "2026-11-23", "2026-11-24", TODAY]
    );
    assert_eq!(
        days(Period::Year),
        [
            "2025-12-24",
            "2026-09-23",
            "2026-09-24",
            "2026-11-23",
            "2026-11-24",
            TODAY
        ]
    );
}

#[test]
fn the_curve_slides_and_shows_its_gaps() {
    let db = TempDb::new("average-gap");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    add(&store, &owner, marked(&maths, "2026-09-10", 800, 2000));
    add(&store, &owner, marked(&maths, "2026-12-10", 1600, 2000));
    let until =
        |period, day| averages::averages(&store, &owner, period, Some(date(day)), NOON).unwrap();

    // Deux points seulement : aucun n'est ajouté entre les notes.
    let year = until(Period::Year, TODAY);
    assert_eq!(
        curve(&year),
        [(date("2026-09-10"), 800), (date("2026-12-10"), 1200)]
    );

    // Une durée sans note n'a ni point ni moyenne, mais sait où aller.
    let empty = until(Period::Month, "2026-11-15");
    assert_eq!((empty.general, empty.points.len()), (None, 0));
    assert!(empty.subjects.is_empty());
    assert_eq!(
        empty.noted_days,
        Some((date("2026-09-10"), date("2026-12-10")))
    );

    let earlier = until(Period::Month, "2026-09-30");
    assert_eq!(curve(&earlier), [(date("2026-09-10"), 800)]);
}

/// La courbe part du début de la durée affichée : la faire glisser au-delà d'une
/// note change la valeur des points qui restent à l'écran.
#[test]
fn sliding_past_a_mark_changes_the_later_points() {
    let db = TempDb::new("average-slide");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    add(&store, &owner, marked(&maths, "2026-11-20", 1000, 2000));
    add(&store, &owner, marked(&maths, "2026-12-10", 2000, 2000));
    let until = |day| {
        let day = Some(date(day));
        let found = averages::averages(&store, &owner, Period::Month, day, NOON);
        curve(&found.unwrap())
    };
    assert_eq!(
        until("2026-12-19"),
        [(date("2026-11-20"), 1000), (date("2026-12-10"), 1500)]
    );
    assert_eq!(until("2026-12-20"), [(date("2026-12-10"), 2000)]);
}

#[test]
fn a_corrected_subject_coefficient_applies_to_past_marks() {
    let db = TempDb::new("average-corrected");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    let french = course(&store, &owner, "Français", 100);
    add(&store, &owner, marked(&maths, "2026-12-01", 1000, 2000));
    add(&store, &owner, marked(&french, "2026-12-01", 1800, 2000));
    assert_eq!(
        value(read(&store, &owner, Period::Month).general),
        Some(1400)
    );

    let subject = subjects::get(&store, &owner, &maths.subject).unwrap();
    let details = SubjectDetails {
        coefficient: Coefficient::from_hundredths(300).unwrap(),
        ..subject.details
    };
    subjects::update(&store, &owner, &subject.id, subject.version, details).unwrap();
    let found = read(&store, &owner, Period::Month);
    assert_eq!(curve(&found), [(date("2026-12-01"), 1200)]);
}

#[test]
fn today_follows_the_profile_time_zone() {
    let db = TempDb::new("average-zone");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    // 23 h 30 UTC : déjà le 24 à Paris.
    let late = NOON + 11 * 3600 + 1800;
    let found = averages::averages(&store, &owner, Period::Month, None, late).unwrap();
    assert_eq!(found.window.to, date("2026-12-24"));
    assert_eq!(found.noted_days, None);
}

#[test]
fn revision_percentages_stay_out_of_school_averages() {
    let db = TempDb::new("average-cycles");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store);
    let maths = course(&store, &owner, "Mathématiques", 100);
    let lesson = courses::create_course(
        &store,
        &owner,
        &maths.chapter,
        CourseDetails::new(date(TODAY)),
    )
    .unwrap();
    let target = Target::Course(lesson.id);
    let cycle = courses::open_cycle(&store, &owner, &target, date(TODAY)).unwrap();
    let score = Score::new(40).unwrap();
    engine::complete_step(&store, &owner, &cycle.id, cycle.version, NOON, score).unwrap();

    let found = read(&store, &owner, Period::Month);
    assert_eq!((found.general, found.points.len()), (None, 0));

    add(&store, &owner, marked(&maths, TODAY, 1500, 2000));
    assert_eq!(
        value(read(&store, &owner, Period::Month).general),
        Some(1500)
    );
}

#[test]
fn another_profile_marks_are_never_counted() {
    let db = TempDb::new("average-owner");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let b = pupil(&store);
    let maths = course(&store, &a, "Mathématiques", 100);
    add(&store, &a, marked(&maths, TODAY, 1500, 2000));

    let found = read(&store, &b, Period::Year);
    assert_eq!((found.general, found.noted_days), (None, None));
    let until = Some(date(TODAY));
    let unknown = ProfileId::new("x");
    for until in [None, until] {
        let refused = averages::averages(&store, &unknown, Period::Year, until, NOON);
        assert_eq!(refused, Err(Error::NotFound));
    }
}
