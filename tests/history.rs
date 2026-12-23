//! Historique par matière (MJ-STAT-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, ChapterId, CourseDetails, NotionDetails},
        cycle::{CycleId, Target},
        engine::{LearnerProfile, Score, next_step},
        exam::{ExamDetails, ExamKind, Outcome, Scale},
        history::{History, Ratio, Summary},
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{Error, courses, engine, exams, history, profiles, review, subjects},
};

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;

/// Le même moment, `days` jours plus tard.
fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

fn profile(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Sixieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn subject(store: &Store, owner: &ProfileId, name: &str) -> SubjectId {
    let details = SubjectDetails::new(name, PALETTE[0]);
    subjects::create(store, owner, details).unwrap().id
}

fn chapter(store: &Store, owner: &ProfileId, subject: &SubjectId, title: &str) -> ChapterId {
    let details = ChapterDetails::new(title);
    courses::create_chapter(store, owner, subject, details)
        .unwrap()
        .id
}

fn cycle(store: &Store, owner: &ProfileId, target: Target) -> CycleId {
    let start = "2026-12-21".parse().unwrap();
    courses::open_cycle(store, owner, &target, start)
        .unwrap()
        .id
}

/// Valide la révision attendue, `days` jours après le 21 décembre.
fn run(store: &Store, owner: &ProfileId, id: &CycleId, days: i64, percent: i64) {
    let version = courses::cycle(store, owner, id).unwrap().version;
    engine::complete_step(store, owner, id, version, on(days), score(percent)).unwrap();
}

fn read(store: &Store, owner: &ProfileId, subject: &SubjectId) -> History {
    history::read(store, owner, subject, None).unwrap()
}

fn ratio(count: u32, total: u32) -> Ratio {
    Ratio { count, total }
}

#[test]
fn t22_a_missing_score_is_never_counted_as_zero() {
    let db = TempDb::new("missing");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let fractions = chapter(&store, &a, &maths, "Fractions");
    let id = cycle(&store, &a, Target::Chapter(fractions.clone()));

    let empty = read(&store, &a, &maths);
    assert_eq!(empty.summary(), Summary::default());
    assert!(empty.by_step().is_empty());
    let none = empty.summary();
    assert_eq!(none.mean_score, None);
    let rates = [none.passed, none.first, none.retries, none.late, none.lists];
    assert!(rates.iter().all(|r| r.percent().is_none()));

    // J0 seul, puis une séance ouverte sans score, une autre évaluée sans être
    // terminée, une simulation et une note d'évaluation : rien de tout cela ne
    // compte.
    run(&store, &a, &id, 0, 0);
    let before = read(&store, &a, &maths);
    let session = review::open(&store, &a, &id, on(1)).unwrap();
    assert_eq!(read(&store, &a, &maths), before);
    review::confirm_score(&store, &a, &session.review.id, score(0)).unwrap();
    let current = courses::cycle(&store, &a, &id).unwrap();
    let day = "2026-12-22".parse().unwrap();
    next_step(&current, day, score(0), LearnerProfile::Neutral, &[]).unwrap();
    let mut exam = ExamDetails::new(maths.clone(), vec![fractions], ExamKind::Test, day);
    exam.scale = Some(Scale::from_hundredths(2000).unwrap());
    exam.outcome = Some(Outcome::Score(0));
    exams::create(&store, &a, exam).unwrap();

    let history = read(&store, &a, &maths);
    assert_eq!(history, before);
    let summary = history.summary();
    assert_eq!((summary.learnings, summary.mean_score), (1, None));
    assert_eq!(summary.first, Ratio::default());

    // Un zéro réellement déclaré, lui, est mesuré.
    run(&store, &a, &id, 1, 0);
    assert_eq!(read(&store, &a, &maths).summary().mean_score, Some(0));
}

#[test]
fn a_step_failed_then_passed_is_filtered_by_chapter() {
    let db = TempDb::new("retry");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let fractions = chapter(&store, &a, &maths, "Fractions");
    let angles = chapter(&store, &a, &maths, "Angles");
    let date = "2026-12-21".parse().unwrap();
    let course = courses::create_course(&store, &a, &fractions, CourseDetails::new(date))
        .unwrap()
        .id;
    let notion = courses::add_notion(&store, &a, &course, NotionDetails::new("Somme"))
        .unwrap()
        .id;

    let id = cycle(&store, &a, Target::Course(course.clone()));
    run(&store, &a, &id, 0, 0);
    run(&store, &a, &id, 1, 50);
    // J3 : raté à la date prévue, puis réussi deux jours après la reprise prévue.
    run(&store, &a, &id, 3, 40);
    run(&store, &a, &id, 6, 80);
    let by_notion = cycle(&store, &a, Target::Notion(notion));
    run(&store, &a, &by_notion, 6, 100);
    let other = cycle(&store, &a, Target::Chapter(angles.clone()));
    run(&store, &a, &other, 6, 100);
    run(&store, &a, &other, 7, 10);

    let filtered = history::read(&store, &a, &maths, Some(&fractions)).unwrap();
    assert!(filtered.entries.iter().all(|e| e.chapter == fractions));
    assert!(
        filtered
            .entries
            .iter()
            .all(|e| e.course == Some(course.clone()))
    );
    let summary = filtered.summary();
    assert_eq!(
        summary,
        Summary {
            // J0 du cours et J0 de la notion, hors du taux initial.
            learnings: 2,
            passed: ratio(2, 3),
            first: ratio(1, 2),
            retries: ratio(1, 1),
            late: ratio(1, 3),
            days_late: 2,
            mean_score: Some(56),
            lists: Ratio::default(),
        }
    );
    assert_eq!(summary.first.percent(), Some(50));
    let steps = filtered.by_step();
    assert_eq!(steps.keys().copied().collect::<Vec<_>>(), [1, 3]);
    assert_eq!(
        (steps[&3].first, steps[&3].passed),
        (ratio(0, 1), ratio(1, 2))
    );
    let dated: Vec<_> = filtered
        .entries
        .iter()
        .filter(|e| e.attempt.step.day() == 3)
        .map(|e| {
            (
                e.attempt.date.to_string(),
                e.attempt.score.percent(),
                e.days_late(),
            )
        })
        .collect();
    assert_eq!(
        dated,
        [
            ("2026-12-24".into(), 40, Some(0)),
            ("2026-12-27".into(), 80, Some(2)),
        ]
    );

    let others = history::read(&store, &a, &maths, Some(&angles)).unwrap();
    assert_eq!(others.summary().first, ratio(0, 1));
    let whole = read(&store, &a, &maths).summary();
    assert_eq!((whole.learnings, whole.first), (3, ratio(1, 3)));
}

#[test]
fn a_climb_after_a_zero_is_not_a_first_attempt() {
    let db = TempDb::new("climb");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let id = cycle(
        &store,
        &a,
        Target::Chapter(chapter(&store, &a, &maths, "Fractions")),
    );
    run(&store, &a, &id, 0, 100);
    run(&store, &a, &id, 1, 100);
    run(&store, &a, &id, 3, 0);
    run(&store, &a, &id, 4, 100);
    run(&store, &a, &id, 5, 100);

    let summary = read(&store, &a, &maths).summary();
    // Premiers essais : J1 réussi, J3 raté. Reprise : J1 puis J3.
    assert_eq!((summary.first, summary.retries), (ratio(1, 2), ratio(2, 2)));
}

#[test]
fn list_progress_stays_apart_from_scores() {
    let db = TempDb::new("lists");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let fractions = chapter(&store, &a, &maths, "Fractions");
    let date = "2026-12-21".parse().unwrap();
    let course = courses::create_course(&store, &a, &fractions, CourseDetails::new(date))
        .unwrap()
        .id;
    let notions = ["Somme", "Produit"].map(|title| {
        courses::add_notion(&store, &a, &course, NotionDetails::new(title))
            .unwrap()
            .id
    });
    let id = cycle(&store, &a, Target::Course(course));
    let session = |days, checked: usize| {
        let session = review::open(&store, &a, &id, on(days)).unwrap();
        let mut current =
            review::confirm_score(&store, &a, &session.review.id, score(100)).unwrap();
        for item in current.items.clone().iter().take(checked) {
            current = review::check(&store, &a, &current.id, &item.notion_id, true).unwrap();
        }
        let version = current.version;
        review::finish(&store, &a, &current.id, version, &session.key, on(days)).unwrap();
    };
    session(0, 2);
    session(1, 1);

    let history = read(&store, &a, &maths);
    let lists: Vec<_> = history.entries.iter().map(|e| e.checklist).collect();
    assert_eq!(lists, [Some(ratio(2, 2)), Some(ratio(1, 2))]);
    let summary = history.summary();
    assert_eq!(
        (summary.lists, summary.mean_score),
        (ratio(1, 2), Some(100))
    );

    // Résultat validé à côté d'une séance restée ouverte : pas de checklist.
    let open = review::open(&store, &a, &id, on(3)).unwrap();
    review::confirm_score(&store, &a, &open.review.id, score(0)).unwrap();
    run(&store, &a, &id, 3, 100);
    let history = read(&store, &a, &maths);
    assert_eq!(history.entries.last().unwrap().checklist, None);
    assert_eq!(history.summary().lists, ratio(1, 2));

    // Chaque cycle apporte sa dernière checklist. Par palier, aucune.
    let other = cycle(&store, &a, Target::Notion(notions[0].clone()));
    let session = review::open(&store, &a, &other, on(3)).unwrap();
    let scored = review::confirm_score(&store, &a, &session.review.id, score(0)).unwrap();
    let version = scored.version;
    review::finish(&store, &a, &scored.id, version, &session.key, on(3)).unwrap();
    let history = read(&store, &a, &maths);
    assert_eq!(history.summary().lists, ratio(1, 3));
    let by_step = history.by_step();
    assert!(by_step.values().all(|s| s.lists == Ratio::default()));
}

#[test]
fn t22_renaming_subjects_never_mixes_them() {
    let db = TempDb::new("renamed");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let physics = subject(&store, &a, "Physique");
    let fractions = chapter(&store, &a, &maths, "Unités");
    let forces = chapter(&store, &a, &physics, "Unités");
    for (chapter, percent) in [(&fractions, 90), (&forces, 10)] {
        let id = cycle(&store, &a, Target::Chapter(chapter.clone()));
        run(&store, &a, &id, 0, 0);
        run(&store, &a, &id, 1, percent);
    }
    let before = [read(&store, &a, &maths), read(&store, &a, &physics)];

    // Les deux matières échangent leurs noms.
    for (id, name) in [
        (&maths, "Temporaire"),
        (&physics, "Maths"),
        (&maths, "Physique"),
    ] {
        let current = subjects::list(&store, &a)
            .unwrap()
            .into_iter()
            .find(|s| s.id == *id)
            .unwrap();
        let details = SubjectDetails {
            name: name.into(),
            ..current.details
        };
        subjects::update(&store, &a, id, current.version, details).unwrap();
    }
    let after = [read(&store, &a, &maths), read(&store, &a, &physics)];
    assert_eq!(after, before);
    let means = after.map(|h| h.summary().mean_score);
    assert_eq!(means, [Some(90), Some(10)]);
}

#[test]
fn another_profile_and_a_foreign_chapter_give_nothing() {
    let db = TempDb::new("isolation");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let b = profile(&store, "B");
    let maths = subject(&store, &a, "Maths");
    let physics = subject(&store, &a, "Physique");
    let theirs = subject(&store, &b, "Maths");
    let fractions = chapter(&store, &a, &maths, "Fractions");
    let id = cycle(&store, &a, Target::Chapter(fractions.clone()));
    run(&store, &a, &id, 0, 0);

    assert_eq!(read(&store, &b, &theirs), History::default());
    assert_eq!(read(&store, &a, &physics), History::default());
    for (owner, subject, chapter) in [
        (&b, &maths, None),
        (&b, &theirs, Some(&fractions)),
        (&a, &physics, Some(&fractions)),
    ] {
        let refused = history::read(&store, owner, subject, chapter);
        assert_eq!(refused, Err(Error::NotFound));
    }
}
