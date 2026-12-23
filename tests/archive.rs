//! J finis (MJ-ARCH-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        archive::{ArchivedCycle, Filter, Reactivation},
        course::{ChapterDetails, ChapterId, CourseDetails, CourseId, NotionDetails, NotionId},
        cycle::{Cycle, CycleId, CycleState, Target},
        engine::{Reason, Score},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        review::{Finished, Session},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::{Store, StoreError},
    usecases::{Error, archives, courses, engine, profiles, review, subjects},
};
use rusqlite::Connection;
use std::{sync::Barrier, thread};

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;

/// Séances (jour, score) réussies au seuil jusqu'au J60 : les intervalles restent
/// nominaux et le J100 est attendu le jour 100.
const BEFORE_J100: [(i64, i64); 7] = [
    (0, 0),
    (1, 50),
    (3, 60),
    (7, 70),
    (15, 80),
    (30, 90),
    (60, 95),
];

/// Le même moment, `days` jours plus tard.
fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

struct Lesson {
    subject: SubjectId,
    chapter: ChapterId,
    course: CourseId,
    notion: NotionId,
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

/// Une matière, un chapitre, un cours et sa notion.
fn lesson(store: &Store, owner: &ProfileId, name: &str) -> Lesson {
    let subject = SubjectDetails::new(name, PALETTE[0]);
    let subject = subjects::create(store, owner, subject).unwrap().id;
    let details = ChapterDetails::new("Chapitre fictif");
    let chapter = courses::create_chapter(store, owner, &subject, details)
        .unwrap()
        .id;
    let details = CourseDetails::new("2026-12-21".parse().unwrap());
    let course = courses::create_course(store, owner, &chapter, details)
        .unwrap()
        .id;
    let notion = courses::add_notion(store, owner, &course, NotionDetails::new("Somme"))
        .unwrap()
        .id;
    Lesson {
        subject,
        chapter,
        course,
        notion,
    }
}

fn start(store: &Store, owner: &ProfileId, target: Target) -> CycleId {
    let start = "2026-12-21".parse().unwrap();
    courses::open_cycle(store, owner, &target, start)
        .unwrap()
        .id
}

fn cycle(store: &Store, owner: &ProfileId, id: &CycleId) -> Cycle {
    courses::cycle(store, owner, id).unwrap()
}

/// Ouvre la séance du jour et confirme le score, sans la terminer.
fn ready(
    store: &Store,
    owner: &ProfileId,
    id: &CycleId,
    days: i64,
    percent: i64,
) -> (Session, i64) {
    let session = review::open(store, owner, id, on(days)).unwrap();
    let review = review::confirm_score(store, owner, &session.review.id, score(percent)).unwrap();
    (session, review.version)
}

fn finish(
    store: &Store,
    owner: &ProfileId,
    (session, version): &(Session, i64),
    days: i64,
) -> Result<Finished, Error<StoreError>> {
    let id = &session.review.id;
    review::finish(store, owner, id, *version, &session.key, on(days))
}

fn run(store: &Store, owner: &ProfileId, id: &CycleId, days: i64, percent: i64) -> Finished {
    let session = ready(store, owner, id, days, percent);
    finish(store, owner, &session, days).unwrap()
}

/// Mène un cycle jusqu'à l'attente du J100.
fn up_to_j100(store: &Store, owner: &ProfileId, id: &CycleId) {
    for (days, percent) in BEFORE_J100 {
        run(store, owner, id, days, percent);
    }
}

/// Termine un cycle, le J100 étant réussi `last` jours après le J0.
fn archive(store: &Store, owner: &ProfileId, id: &CycleId, last: i64) {
    up_to_j100(store, owner, id);
    run(store, owner, id, last, 100);
}

fn listed(store: &Store, owner: &ProfileId, filter: &Filter) -> Vec<CycleId> {
    let entries = archives::list(store, owner, filter).unwrap();
    entries.into_iter().map(|e| e.cycle.id).collect()
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn t05_the_final_threshold_archives_without_a_j160_and_keeps_the_history() {
    let db = TempDb::new("t05");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let l = lesson(&store, &a, "Maths");
    let id = start(&store, &a, Target::Course(l.course.clone()));
    up_to_j100(&store, &a, &id);

    let below = run(&store, &a, &id, 100, 85);
    assert_eq!(below.reason, Reason::BelowThreshold);
    // J101 : le même palier, le lendemain de la séance.
    let next = below.next.unwrap();
    assert_eq!(
        (next.step.day(), next.due),
        (100, "2027-04-01".parse().unwrap())
    );
    assert_eq!(archives::list(&store, &a, &Filter::default()), Ok(vec![]));
    assert_eq!(archives::open(&store, &a, &id), Err(Error::NotFound));

    let last = run(&store, &a, &id, 101, 97);
    assert_eq!((last.reason, last.next), (Reason::Finished, None));
    let done = cycle(&store, &a, &id);
    assert_eq!(done.state, CycleState::Archived);
    assert_eq!((done.step.day(), done.due, done.lost), (100, None, None));
    // Ni J160 ni autre cycle : la cible n'a que celui-ci.
    let target = Target::Course(l.course.clone());
    assert_eq!(courses::cycles(&store, &a, &target), Ok(vec![done.clone()]));

    let archive = archives::open(&store, &a, &id).unwrap();
    assert_eq!(
        archive.entry,
        ArchivedCycle {
            cycle: done,
            subject_id: l.subject,
            chapter_id: l.chapter,
            course_id: Some(l.course),
            finished_on: Some("2027-04-01".parse().unwrap()),
        }
    );
    assert_eq!(archive.attempts, engine::attempts(&store, &a, &id).unwrap());
    let scores: Vec<_> = archive.attempts.iter().map(|t| t.score.percent()).collect();
    assert_eq!(scores, [0, 50, 60, 70, 80, 90, 95, 85, 97]);
    assert_eq!(archive.reviews.len(), 9);
    assert_eq!(archive.reviews.last(), Some(&last.review.id));
    let reread = review::review(&store, &a, &last.review.id).unwrap();
    assert_eq!(reread, last.review);
    assert_eq!(reread.items[0].notion_id, l.notion);
}

#[test]
fn a_failure_at_the_final_step_neither_closes_nor_archives() {
    let db = TempDb::new("atomic");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let l = lesson(&store, &a, "Maths");
    let id = start(&store, &a, Target::Course(l.course));
    up_to_j100(&store, &a, &id);
    let session = ready(&store, &a, &id, 100, 100);
    let before = cycle(&store, &a, &id);

    let raw = Connection::open(db.path()).unwrap();
    // La panne survient après le résultat et l'archivage du cycle.
    raw.execute_batch(
        "CREATE TRIGGER panne BEFORE UPDATE ON reviews
         BEGIN SELECT RAISE(ABORT, 'panne'); END",
    )
    .unwrap();
    assert!(finish(&store, &a, &session, 100).is_err());
    assert_eq!(cycle(&store, &a, &id), before);
    assert_eq!(engine::attempts(&store, &a, &id).unwrap().len(), 7);
    assert_eq!(archives::list(&store, &a, &Filter::default()), Ok(vec![]));

    raw.execute_batch("DROP TRIGGER panne").unwrap();
    finish(&store, &a, &session, 100).unwrap();
    assert_eq!(listed(&store, &a, &Filter::default()), [id]);
}

#[test]
fn a_session_left_open_is_not_listed_as_finished() {
    let db = TempDb::new("left-open");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let l = lesson(&store, &a, "Maths");
    let id = start(&store, &a, Target::Course(l.course));
    up_to_j100(&store, &a, &id);
    let (session, _) = ready(&store, &a, &id, 100, 100);
    // Le cycle s'achève sans cette séance, qui reste en base.
    let version = cycle(&store, &a, &id).version;
    engine::complete_step(&store, &a, &id, version, on(100), score(100)).unwrap();

    let archive = archives::open(&store, &a, &id).unwrap();
    assert_eq!((archive.attempts.len(), archive.reviews.len()), (8, 7));
    assert!(!archive.reviews.contains(&session.review.id));
    assert!(review::review(&store, &a, &session.review.id).is_ok());
}

/// Lance deux validations du même J100, chacune sur sa connexion.
fn race<T: Send>(path: &std::path::Path, validate: impl Fn(&Store, usize) -> T + Sync) -> [T; 2] {
    let barrier = Barrier::new(2);
    thread::scope(|scope| {
        [0, 1]
            .map(|side| {
                let (barrier, validate) = (&barrier, &validate);
                scope.spawn(move || {
                    let store = Store::open(path).unwrap();
                    barrier.wait();
                    validate(&store, side)
                })
            })
            .map(|handle| handle.join().unwrap())
    })
}

/// Une seule archive, et un seul résultat de plus que les sept précédents.
fn assert_archived_once(db: &TempDb, store: &Store, owner: &ProfileId, id: &CycleId) {
    assert_eq!(
        listed(store, owner, &Filter::default()),
        std::slice::from_ref(id)
    );
    assert_eq!(engine::attempts(store, owner, id).unwrap().len(), 8);
    let raw = Connection::open(db.path()).unwrap();
    assert_eq!(count(&raw, "SELECT count(*) FROM cycles"), 1);
}

#[test]
fn simultaneous_validations_of_two_tabs_leave_one_archive() {
    for _ in 0..10 {
        let db = TempDb::new("two-tabs");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let l = lesson(&store, &a, "Maths");
        let id = start(&store, &a, Target::Course(l.course));
        up_to_j100(&store, &a, &id);
        // Même séance, mais chaque onglet a sa propre clé.
        let tabs = [(); 2].map(|()| ready(&store, &a, &id, 100, 100));

        let results = race(&db.path(), |store, side| {
            finish(store, &a, &tabs[side], 100)
        });

        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(results.contains(&Err(Error::Conflict)), "{results:?}");
        assert_archived_once(&db, &store, &a, &id);
    }
}

#[test]
fn a_simultaneous_replay_returns_the_same_archive() {
    for _ in 0..10 {
        let db = TempDb::new("replay");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let l = lesson(&store, &a, "Maths");
        let id = start(&store, &a, Target::Course(l.course));
        up_to_j100(&store, &a, &id);
        let session = ready(&store, &a, &id, 100, 100);

        let [first, second] = race(&db.path(), |store, _| finish(store, &a, &session, 100));

        assert_eq!(first.as_ref().unwrap().reason, Reason::Finished);
        assert_eq!(first, second);
        assert_archived_once(&db, &store, &a, &id);
    }
}

#[test]
fn simultaneous_validations_without_a_session_leave_one_archive() {
    for _ in 0..10 {
        let db = TempDb::new("no-session");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let l = lesson(&store, &a, "Maths");
        let id = start(&store, &a, Target::Course(l.course));
        up_to_j100(&store, &a, &id);
        let version = cycle(&store, &a, &id).version;

        let results = race(&db.path(), |store, _| {
            engine::complete_step(store, &a, &id, version, on(100), score(100))
        });

        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(results.contains(&Err(Error::Conflict)), "{results:?}");
        assert_archived_once(&db, &store, &a, &id);
    }
}

#[test]
fn the_folder_filters_by_year_subject_and_chapter() {
    let db = TempDb::new("filters");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = lesson(&store, &a, "Maths");
    let history = lesson(&store, &a, "Histoire");
    // Une cible de chaque sorte, toutes rattachées à leur chapitre.
    let chapter = start(&store, &a, Target::Chapter(maths.chapter.clone()));
    let course = start(&store, &a, Target::Course(maths.course.clone()));
    let notion = start(&store, &a, Target::Notion(history.notion.clone()));
    let running = start(&store, &a, Target::Course(history.course.clone()));
    // Le 31 mars 2027, le 1er janvier 2028, puis le 31 décembre 2027.
    archive(&store, &a, &chapter, 100);
    archive(&store, &a, &course, 376);
    archive(&store, &a, &notion, 375);
    run(&store, &a, &running, 0, 100);

    let all = Filter::default();
    let expected = [course.clone(), notion.clone(), chapter.clone()];
    assert_eq!(listed(&store, &a, &all), expected);
    let year = |year| Filter {
        year: Some(year),
        ..Filter::default()
    };
    assert_eq!(
        listed(&store, &a, &year(2028)),
        std::slice::from_ref(&course)
    );
    assert_eq!(
        listed(&store, &a, &year(2027)),
        [notion.clone(), chapter.clone()]
    );
    assert!(listed(&store, &a, &year(2026)).is_empty());
    let subject = Filter {
        subject: Some(history.subject.clone()),
        ..Filter::default()
    };
    assert_eq!(listed(&store, &a, &subject), std::slice::from_ref(&notion));
    let by_chapter = Filter {
        chapter: Some(maths.chapter.clone()),
        ..Filter::default()
    };
    assert_eq!(listed(&store, &a, &by_chapter), [course, chapter.clone()]);
    let combined = Filter {
        year: Some(2027),
        ..by_chapter
    };
    assert_eq!(listed(&store, &a, &combined), [chapter]);
    let contradictory = Filter {
        subject: Some(maths.subject),
        chapter: Some(history.chapter.clone()),
        ..Filter::default()
    };
    assert!(listed(&store, &a, &contradictory).is_empty());

    let entry = archives::open(&store, &a, &notion).unwrap().entry;
    assert_eq!(
        (entry.subject_id, entry.chapter_id, entry.course_id),
        (history.subject, history.chapter, Some(history.course))
    );
}

#[test]
fn reading_an_archive_and_preparing_its_reactivation_write_nothing() {
    let db = TempDb::new("read-only");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let l = lesson(&store, &a, "Maths");
    let id = start(&store, &a, Target::Course(l.course.clone()));
    archive(&store, &a, &id, 100);
    let done = cycle(&store, &a, &id);
    // Change dès qu'une autre connexion valide une écriture.
    let raw = Connection::open(db.path()).unwrap();
    let before = count(&raw, "PRAGMA data_version");

    for _ in 0..2 {
        let opened = archives::open(&store, &a, &id).unwrap();
        for session in &opened.reviews {
            review::review(&store, &a, session).unwrap();
        }
        listed(&store, &a, &Filter::default());
    }
    assert_eq!(
        archives::prepare_reactivation(&store, &a, &id),
        Ok(Reactivation {
            cycle_id: id.clone(),
            target: done.target.clone(),
            version: done.version,
        })
    );
    // Une archive ne se révise pas sans réactivation.
    assert_eq!(
        review::open(&store, &a, &id, on(200)),
        Err(Error::Invalid(Invalid::FinishedCycle))
    );

    assert_eq!(count(&raw, "PRAGMA data_version"), before);
    assert_eq!(cycle(&store, &a, &id), done);
}

#[test]
fn a_reactivation_is_refused_while_the_target_has_a_running_cycle() {
    let db = TempDb::new("reactivation");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let l = lesson(&store, &a, "Maths");
    let target = Target::Course(l.course);
    let old = start(&store, &a, target.clone());
    let refused = Err(Error::Invalid(Invalid::ActiveCycle));
    assert_eq!(archives::prepare_reactivation(&store, &a, &old), refused);
    archive(&store, &a, &old, 100);
    let new = start(&store, &a, target);
    assert_eq!(archives::prepare_reactivation(&store, &a, &old), refused);
    assert_eq!(archives::prepare_reactivation(&store, &a, &new), refused);
    // L'archive reste au dossier, à côté du nouveau cycle.
    assert_eq!(listed(&store, &a, &Filter::default()), [old]);
}

/// T16, part locale.
#[test]
fn another_profile_reaches_no_archive() {
    let db = TempDb::new("archive-isolation");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let b = profile(&store, "B");
    let l = lesson(&store, &a, "Maths");
    let id = start(&store, &a, Target::Course(l.course));
    archive(&store, &a, &id, 100);

    let forged = Filter {
        year: Some(2027),
        subject: Some(l.subject),
        chapter: Some(l.chapter),
    };
    assert_eq!(listed(&store, &a, &forged), std::slice::from_ref(&id));
    for filter in [Filter::default(), forged] {
        assert_eq!(archives::list(&store, &b, &filter), Ok(vec![]));
    }
    assert_eq!(archives::open(&store, &b, &id), Err(Error::NotFound));
    assert_eq!(
        archives::prepare_reactivation(&store, &b, &id),
        Err(Error::NotFound)
    );
}
