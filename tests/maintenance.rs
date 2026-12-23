//! Cycles d'entretien (MJ-ARCH-002). Données fictives seulement.
mod common;

use chrono::{Datelike, Days, NaiveDate};
use common::TempDb;
use memora::{
    domain::{
        archive::{ArchivedCycle, Filter, Reactivation},
        average::Period,
        backup::{OnDuplicate, Pictures},
        capacity::{Capacity, Limit},
        course::{ChapterDetails, CourseDetails, CourseId, NotionDetails},
        cycle::{Cycle, CycleId, CycleState, Target},
        engine::{Reason, Score},
        exam::{ExamDetails, ExamKind},
        history::Ratio,
        planning::View,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId, ProfileSummary},
        program::{CollegeGrade, Program},
        review::Finished,
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::{Store, StoreError},
    usecases::{
        Error, archives, averages, backup, capacity, courses, engine, exams, help, history,
        maintenance, planning, preparations, priority, profiles, redistribution, reschedule,
        review, subjects,
    },
};
use rusqlite::Connection;
use std::{sync::Barrier, thread};

/// Midi UTC, le lundi 21 décembre 2026.
const J0: i64 = 1_797_854_400;

/// Séances (jour, score) réussies au seuil : les intervalles restent nominaux et le
/// J100 est validé le 31 mars 2027.
const LEARNING: [(i64, i64); 8] = [
    (0, 0),
    (1, 50),
    (3, 60),
    (7, 70),
    (15, 80),
    (30, 90),
    (60, 95),
    (100, 97),
];

/// Jour de la réactivation, en 2028 : le J fini date d'une année passée.
const LATER: i64 = 400;

fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn date(days: i64) -> NaiveDate {
    let j0: NaiveDate = "2026-12-21".parse().unwrap();
    j0.checked_add_days(Days::new(days.try_into().unwrap()))
        .unwrap()
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

struct Lesson {
    owner: ProfileId,
    subject: SubjectId,
    course: CourseId,
    /// Le J fini.
    finished: CycleId,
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

fn run(store: &Store, owner: &ProfileId, id: &CycleId, days: i64, percent: i64) -> Finished {
    let session = review::open(store, owner, id, on(days)).unwrap();
    let id = &session.review.id;
    let confirmed = review::confirm_score(store, owner, id, score(percent)).unwrap();
    review::finish(store, owner, id, confirmed.version, &session.key, on(days)).unwrap()
}

/// Un cours d'une notion dont le J est fini.
fn course(store: &Store, owner: &ProfileId, subject: &SubjectId, title: &str) -> Lesson {
    let details = ChapterDetails::new(title);
    let chapter = courses::create_chapter(store, owner, subject, details)
        .unwrap()
        .id;
    let details = CourseDetails::new(date(0));
    let course = courses::create_course(store, owner, &chapter, details)
        .unwrap()
        .id;
    courses::add_notion(store, owner, &course, NotionDetails::new("Somme")).unwrap();
    let target = Target::Course(course.clone());
    let finished = courses::open_cycle(store, owner, &target, date(0))
        .unwrap()
        .id;
    for (days, percent) in LEARNING {
        run(store, owner, &finished, days, percent);
    }
    Lesson {
        owner: owner.clone(),
        subject: subject.clone(),
        course,
        finished,
    }
}

fn lesson(store: &Store) -> Lesson {
    let owner = profile(store, "Élève fictif");
    let subject = SubjectDetails::new("Maths", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    course(store, &owner, &subject, "Fractions")
}

fn cycle(store: &Store, owner: &ProfileId, id: &CycleId) -> Cycle {
    courses::cycle(store, owner, id).unwrap()
}

fn cycles(store: &Store, l: &Lesson) -> Vec<Cycle> {
    let target = Target::Course(l.course.clone());
    courses::cycles(store, &l.owner, &target).unwrap()
}

fn running(store: &Store, l: &Lesson) -> usize {
    let cycles = cycles(store, l);
    cycles
        .iter()
        .filter(|c| c.state == CycleState::Active)
        .count()
}

fn request(store: &Store, l: &Lesson) -> Reactivation {
    archives::prepare_reactivation(store, &l.owner, &l.finished).unwrap()
}

/// Réactive le J fini au jour `days` et rend le cycle d'entretien.
fn reactivate(store: &Store, l: &Lesson, days: i64) -> CycleId {
    let request = request(store, l);
    maintenance::reactivate(store, &l.owner, &request, on(days))
        .unwrap()
        .id
}

fn suggested(store: &Store, l: &Lesson, days: i64, on_holiday: bool) -> Vec<CycleId> {
    let found = maintenance::suggestions(store, &l.owner, on(days), on_holiday).unwrap();
    found.into_iter().map(|e| e.cycle.id).collect()
}

fn listed(store: &Store, l: &Lesson) -> Vec<ArchivedCycle> {
    archives::list(store, &l.owner, &Filter::default()).unwrap()
}

/// Palier, seuil et jour de la prochaine révision.
fn next(done: &Finished) -> (u16, u8, NaiveDate) {
    let next = done.next.unwrap();
    (next.step.day(), next.step.threshold().percent(), next.due)
}

#[test]
fn a_reactivation_opens_a_distinct_cycle_and_keeps_the_acquisition() {
    let db = TempDb::new("maintenance-distinct");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let before = archives::open(&store, &l.owner, &l.finished).unwrap();

    let id = reactivate(&store, &l, LATER);
    assert_ne!(id, l.finished);
    let new = cycle(&store, &l.owner, &id);
    assert!(new.step.rules().is_maintenance());
    assert_eq!((new.start, new.due), (date(LATER), Some(date(LATER))));
    assert_eq!((new.step.day(), new.step.threshold().percent()), (1, 80));
    assert_eq!(new.target, before.entry.cycle.target);

    run(&store, &l.owner, &id, LATER, 30);
    assert_eq!(archives::open(&store, &l.owner, &l.finished), Ok(before));
}

/// Critère 1.
#[test]
fn at_the_maintenance_j1_79_percent_retries_tomorrow_and_80_moves_on() {
    let db = TempDb::new("maintenance-threshold");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let id = reactivate(&store, &l, LATER);

    let below = run(&store, &l.owner, &id, LATER, 79);
    assert_eq!(below.reason, Reason::BelowThreshold);
    assert_eq!(next(&below), (1, 80, date(LATER + 1)));

    let passed = run(&store, &l.owner, &id, LATER + 1, 80);
    assert_eq!(passed.reason, Reason::Passed);
    assert_eq!(next(&passed), (3, 85, date(LATER + 3)));
}

/// Critère 2, première partie.
#[test]
fn a_refusal_writes_nothing_and_leaves_the_archive_intact() {
    let db = TempDb::new("maintenance-refusal");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let before = archives::open(&store, &l.owner, &l.finished).unwrap();
    let raw = Connection::open(db.path()).unwrap();
    let version = || -> i64 {
        raw.query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap()
    };
    let unchanged = version();

    // Proposé, préparé, jamais confirmé : la proposition revient.
    for days in [LATER, LATER + 1] {
        assert_eq!(
            suggested(&store, &l, days, false),
            std::slice::from_ref(&l.finished)
        );
        request(&store, &l);
    }
    assert_eq!(version(), unchanged);
    assert_eq!(archives::open(&store, &l.owner, &l.finished), Ok(before));
    assert_eq!(running(&store, &l), 0);
}

/// Critère 2, deuxième partie.
#[test]
fn a_finished_maintenance_is_archived_and_nothing_comes_back_at_j160() {
    let db = TempDb::new("maintenance-end");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let original = archives::open(&store, &l.owner, &l.finished).unwrap();
    let id = reactivate(&store, &l, LATER);

    let mut days = LATER;
    let mut reached = Vec::new();
    loop {
        let step = cycle(&store, &l.owner, &id).step;
        reached.push((step.day(), step.threshold().percent()));
        // Au seuil : ni fenêtre ni allongement.
        let done = run(
            &store,
            &l.owner,
            &id,
            days,
            step.threshold().percent().into(),
        );
        let Some(next) = done.next else {
            assert_eq!(done.reason, Reason::Finished);
            break;
        };
        days = (next.due - date(0)).num_days();
    }
    assert_eq!(
        reached,
        [
            (1, 80),
            (3, 85),
            (7, 90),
            (15, 92),
            (30, 95),
            (60, 97),
            (100, 97)
        ]
    );
    // J1 à J100 : 99 jours d'écart nominal.
    assert_eq!(days, LATER + 99);

    let done = cycle(&store, &l.owner, &id);
    assert_eq!((done.state, done.due), (CycleState::Archived, None));
    assert_eq!(running(&store, &l), 0);
    assert_eq!(cycles(&store, &l).len(), 2);
    assert_eq!(
        planning::upcoming(&store, &l.owner, on(days + 1)),
        Ok(vec![])
    );
    let month = planning::view(
        &store,
        &l.owner,
        View::Month,
        date(days + 60),
        on(days + 60),
    );
    assert!(month.unwrap().iter().all(|day| day.entries.is_empty()));
    let ids: Vec<_> = listed(&store, &l).into_iter().map(|e| e.cycle.id).collect();
    assert_eq!(ids, [id.clone(), l.finished.clone()]);
    assert_eq!(archives::open(&store, &l.owner, &l.finished), Ok(original));
    // Il peut être réactivé à son tour, sur demande seulement.
    assert!(archives::prepare_reactivation(&store, &l.owner, &id).is_ok());
}

/// Critère 2, troisième partie.
#[test]
fn a_repeated_request_never_opens_a_second_running_cycle() {
    let db = TempDb::new("maintenance-repeat");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let asked = request(&store, &l);
    let refused: Result<Cycle, Error<StoreError>> = Err(Error::Invalid(Invalid::ActiveCycle));

    let barrier = Barrier::new(2);
    let results: Vec<_> = thread::scope(|scope| {
        let threads: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    let store = Store::open(db.path()).unwrap();
                    barrier.wait();
                    maintenance::reactivate(&store, &l.owner, &asked, on(LATER))
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    assert!(results.contains(&refused), "{results:?}");

    assert_eq!(
        maintenance::reactivate(&store, &l.owner, &asked, on(LATER + 1)),
        refused
    );
    assert_eq!(
        archives::prepare_reactivation(&store, &l.owner, &l.finished),
        Err(Error::Invalid(Invalid::ActiveCycle))
    );
    // Un nouveau J ordinaire ne passe pas non plus à côté.
    let target = Target::Course(l.course.clone());
    assert_eq!(
        courses::open_cycle(&store, &l.owner, &target, date(LATER)),
        refused
    );
    assert_eq!(running(&store, &l), 1);
    // La cible suivie n'est plus proposée.
    assert!(suggested(&store, &l, LATER + 1, true).is_empty());
}

#[test]
fn a_reactivation_stays_within_its_profile_and_needs_the_shown_archive() {
    let db = TempDb::new("maintenance-isolation");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let other = profile(&store, "Autre élève fictif");
    let asked = request(&store, &l);

    assert_eq!(
        maintenance::reactivate(&store, &other, &asked, on(LATER)),
        Err(Error::NotFound)
    );
    assert_eq!(
        maintenance::suggestions(&store, &other, on(LATER), true),
        Ok(vec![])
    );
    let stale = Reactivation {
        version: asked.version - 1,
        ..asked.clone()
    };
    assert_eq!(
        maintenance::reactivate(&store, &l.owner, &stale, on(LATER)),
        Err(Error::Conflict)
    );
    assert_eq!(running(&store, &l), 0);

    let id = reactivate(&store, &l, LATER);
    assert_eq!(maintenance::relearning(&store, &l.owner, &id), Ok(None));
    assert_eq!(
        maintenance::relearning(&store, &other, &id),
        Err(Error::NotFound)
    );
}

#[test]
fn past_years_courses_are_suggested_on_free_days_only() {
    let db = TempDb::new("maintenance-suggestions");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let second = course(&store, &l.owner, &l.subject, "Suites");
    let both = [l.finished.clone(), second.finished.clone()];
    // Fini en mars 2027 : rien avant 2028.
    assert_eq!(date(375).year(), 2027);
    assert!(suggested(&store, &l, 375, true).is_empty());
    assert_eq!(suggested(&store, &l, LATER, false), both);

    // Un seul J à faire : le jour reste léger.
    let third = course(&store, &l.owner, &l.subject, "Limites");
    let target = Target::Course(third.course.clone());
    courses::open_cycle(&store, &l.owner, &target, date(LATER)).unwrap();
    assert_eq!(suggested(&store, &l, LATER, false), both);
    // Sauf si ce J atteint déjà le plafond du jour.
    let weekday = date(LATER).weekday();
    let mut limits = Capacity::default();
    limits.set_weekly(weekday, Some(Limit::new(1)));
    capacity::save(&store, &l.owner, 0, &limits).unwrap();
    assert!(suggested(&store, &l, LATER, false).is_empty());
    limits.set_weekly(weekday, Some(Limit::new(2)));
    capacity::save(&store, &l.owner, 1, &limits).unwrap();
    assert_eq!(suggested(&store, &l, LATER, false), both);
    // Deux : il ne l'est plus, sauf en vacances.
    let details = CourseDetails::new(date(1));
    let chapter = courses::course(&store, &l.owner, &third.course)
        .unwrap()
        .chapter_id;
    let extra = courses::create_course(&store, &l.owner, &chapter, details).unwrap();
    courses::open_cycle(&store, &l.owner, &Target::Course(extra.id), date(LATER)).unwrap();
    assert!(suggested(&store, &l, LATER, false).is_empty());
    assert_eq!(suggested(&store, &l, LATER, true), both);

    // Un jour indisponible, rien n'est ajouté.
    let day = date(LATER - 10);
    assert_eq!(suggested(&store, &l, LATER - 10, false), both);
    limits.add_leave(day, day).unwrap();
    capacity::save(&store, &l.owner, 2, &limits).unwrap();
    assert!(suggested(&store, &l, LATER - 10, false).is_empty());
}

#[test]
fn a_zero_and_a_very_good_score_follow_the_same_principles_as_learning() {
    let db = TempDb::new("maintenance-principles");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let id = reactivate(&store, &l, LATER);

    // Très bon score : jusqu'à un quart du délai nominal en plus.
    let done = run(&store, &l.owner, &id, LATER, 100);
    assert_eq!(next(&done), (3, 85, date(LATER + 3)));
    let done = run(&store, &l.owner, &id, LATER + 3, 85);
    assert_eq!(next(&done), (7, 90, date(LATER + 7)));

    let zero = run(&store, &l.owner, &id, LATER + 7, 0);
    assert_eq!(zero.reason, Reason::Forgotten);
    assert_eq!(next(&zero), (1, 80, date(LATER + 8)));
    let back = run(&store, &l.owner, &id, LATER + 8, 80);
    assert_eq!(back.reason, Reason::Recovering);
    assert_eq!(next(&back), (3, 85, date(LATER + 9)));
    let back = run(&store, &l.owner, &id, LATER + 9, 85);
    assert_eq!(back.reason, Reason::Recovering);
    assert_eq!(next(&back), (7, 90, date(LATER + 10)));
    // Les essais de l'apprentissage ne comptent pas dans l'entretien.
    let passed = run(&store, &l.owner, &id, LATER + 10, 90);
    let adjustment = passed.adjustment.unwrap();
    assert_eq!((adjustment.observed, adjustment.percent), (1, 100));

    let curve = planning::curve(&store, &l.owner, &id, on(LATER + 11)).unwrap();
    let reasons: Vec<_> = curve.points.iter().map(|p| p.reason).collect();
    assert_eq!(
        reasons,
        [
            Reason::Passed,
            Reason::Passed,
            Reason::Forgotten,
            Reason::Recovering,
            Reason::Recovering,
            Reason::Passed
        ]
    );
    assert_eq!(curve.projection.last().unwrap().step.day(), 100);
}

#[test]
fn repeated_low_scores_shorten_the_maintenance_interval() {
    let db = TempDb::new("maintenance-shortened");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let id = reactivate(&store, &l, LATER);
    for rank in 0..3 {
        run(&store, &l.owner, &id, LATER + rank, 40);
    }
    let passed = run(&store, &l.owner, &id, LATER + 3, 80);
    let adjustment = passed.adjustment.unwrap();
    assert_eq!((adjustment.observed, adjustment.percent), (3, 80));
}

#[test]
fn three_failures_offer_a_relearning_that_is_never_imposed() {
    let db = TempDb::new("maintenance-relearning");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let original = archives::open(&store, &l.owner, &l.finished).unwrap();
    let id = reactivate(&store, &l, LATER);
    let offered = |store: &Store| maintenance::relearning(store, &l.owner, &id).unwrap();

    for (rank, percent) in [(0, 0), (1, 40)] {
        run(&store, &l.owner, &id, LATER + rank, percent);
        assert_eq!(offered(&store), None);
    }
    let third = review::open(&store, &l.owner, &id, on(LATER + 2)).unwrap();
    review::confirm_score(&store, &l.owner, &third.review.id, score(40)).unwrap();
    // L'aide de la séance (#46) compte aussi le J1 d'entretien.
    let help = help::for_review(&store, &l.owner, &third.review.id, on(LATER + 2));
    assert!(help.unwrap().is_some());
    let version = third.review.version + 1;
    let key = &third.key;
    review::finish(
        &store,
        &l.owner,
        &third.review.id,
        version,
        key,
        on(LATER + 2),
    )
    .unwrap();
    let offer = offered(&store).unwrap();

    // Ignorée, elle reste proposée et l'entretien continue.
    run(&store, &l.owner, &id, LATER + 3, 10);
    assert_eq!(running(&store, &l), 1);
    assert_eq!(
        maintenance::relearn(&store, &l.owner, &offer, on(LATER + 4)),
        Err(Error::Conflict)
    );
    let offer = offered(&store).unwrap();
    let open = review::open(&store, &l.owner, &id, on(LATER + 4)).unwrap();
    let confirmed = review::confirm_score(&store, &l.owner, &open.review.id, score(90)).unwrap();
    let new = maintenance::relearn(&store, &l.owner, &offer, on(LATER + 4)).unwrap();
    assert_eq!(
        (new.step.day(), new.due, new.step.rules().is_maintenance()),
        (0, Some(date(LATER + 4)), false)
    );
    assert_eq!(running(&store, &l), 1);
    assert_eq!(
        maintenance::relearn(&store, &l.owner, &offer, on(LATER + 4)),
        Err(Error::Conflict)
    );
    assert_eq!(cycles(&store, &l).len(), 3);
    // La séance restée ouverte ne valide plus rien.
    let (session, version, key) = (&open.review.id, confirmed.version, &open.key);
    assert_eq!(
        review::finish(&store, &l.owner, session, version, key, on(LATER + 4)),
        Err(Error::Conflict)
    );

    // L'entretien quitté garde son historique sans passer pour un J fini.
    assert_eq!(engine::attempts(&store, &l.owner, &id).unwrap().len(), 4);
    let ids: Vec<_> = listed(&store, &l).into_iter().map(|e| e.cycle.id).collect();
    assert_eq!(ids, std::slice::from_ref(&l.finished));
    assert_eq!(
        archives::prepare_reactivation(&store, &l.owner, &id),
        Err(Error::Invalid(Invalid::ActiveCycle))
    );
    assert_eq!(archives::open(&store, &l.owner, &l.finished), Ok(original));
    let curve = planning::curve(&store, &l.owner, &id, on(LATER + 4)).unwrap();
    assert!(curve.to_string().contains("cycle arrêté"), "{curve}");
    assert!(!curve.to_string().contains("J terminé"), "{curve}");
    // Une fois l'apprentissage fini, l'entretien quitté reste hors du dossier et
    // ne se réactive pas.
    for (days, percent) in LEARNING {
        run(&store, &l.owner, &new.id, LATER + 4 + days, percent);
    }
    assert_eq!(running(&store, &l), 0);
    let ids: Vec<_> = listed(&store, &l).into_iter().map(|e| e.cycle.id).collect();
    assert_eq!(ids, [new.id, l.finished.clone()]);
    assert_eq!(
        archives::prepare_reactivation(&store, &l.owner, &id),
        Err(Error::NotFound)
    );
}

#[test]
fn a_relearning_is_refused_without_an_offer() {
    let db = TempDb::new("maintenance-no-offer");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let id = reactivate(&store, &l, LATER);
    let forged = maintenance::Relearning {
        cycle_id: id.clone(),
        version: cycle(&store, &l.owner, &id).version,
    };
    assert_eq!(
        maintenance::relearn(&store, &l.owner, &forged, on(LATER)),
        Err(Error::Invalid(Invalid::NoRelearning))
    );
    assert_eq!(running(&store, &l), 1);
}

/// Planning, priorités, charge, historique et moyennes.
#[test]
fn existing_readings_treat_a_maintenance_cycle_as_a_running_j() {
    let db = TempDb::new("maintenance-readings");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let past = history::read(&store, &l.owner, &l.subject, None)
        .unwrap()
        .summary();
    let grades =
        |store: &Store| averages::averages(store, &l.owner, Period::Year, None, on(LATER)).unwrap();
    let before = grades(&store);
    let id = reactivate(&store, &l, LATER);

    let today = planning::view(&store, &l.owner, View::Day, date(LATER), on(LATER)).unwrap();
    assert_eq!(today[0].entries[0].card.cycle_id, id);
    let ranked = priority::due(&store, &l.owner, on(LATER)).unwrap();
    assert_eq!(ranked.items.len(), 1);
    assert_eq!(ranked.items[0].step.threshold().percent(), 80);

    // Sous un plafond nul, la redistribution le déplace comme un autre J.
    let mut limits = Capacity::default();
    limits.add_leave(date(LATER), date(LATER)).unwrap();
    capacity::save(&store, &l.owner, 0, &limits).unwrap();
    let proposal = redistribution::preview(&store, &l.owner, on(LATER)).unwrap();
    redistribution::accept(&store, &l.owner, &proposal, on(LATER)).unwrap();
    let due = cycle(&store, &l.owner, &id).due.unwrap();
    assert!(due > date(LATER));

    let days = (due - date(0)).num_days();
    run(&store, &l.owner, &id, days, 79);
    let now = history::read(&store, &l.owner, &l.subject, None)
        .unwrap()
        .summary();
    // Le J1 d'entretien est une restitution, pas un apprentissage.
    assert_eq!(now.learnings, past.learnings);
    assert_eq!(now.passed.total, past.passed.total + 1);
    assert_eq!(now.passed.count, past.passed.count);
    assert_eq!(grades(&store), before);
}

/// Déplacement volontaire (#18).
#[test]
fn a_maintenance_review_can_be_moved_and_the_move_undone() {
    let db = TempDb::new("maintenance-move");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let id = reactivate(&store, &l, LATER);
    let original = archives::open(&store, &l.owner, &l.finished).unwrap();

    let to = date(LATER + 2);
    let shown = reschedule::preview(&store, &l.owner, &id, to, on(LATER)).unwrap();
    assert!(shown.conflicts.is_empty(), "{shown}");
    let moved = reschedule::confirm(&store, &l.owner, &shown, false, on(LATER));
    assert_eq!(moved, Ok(reschedule::Outcome::Moved));
    assert_eq!(cycle(&store, &l.owner, &id).due, Some(to));
    let version = cycle(&store, &l.owner, &id).version;
    let back = reschedule::undo(&store, &l.owner, &id, version).unwrap();
    assert_eq!(back.due, Some(date(LATER)));
    assert!(back.step.rules().is_maintenance());
    assert_eq!(archives::open(&store, &l.owner, &l.finished), Ok(original));
}

/// Préparations d'un contrôle (#19).
#[test]
fn a_preparation_follows_the_maintenance_and_forgets_a_stopped_one() {
    let db = TempDb::new("maintenance-preparation");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let chapter = courses::course(&store, &l.owner, &l.course)
        .unwrap()
        .chapter_id;
    let exam = ExamDetails::new(
        l.subject.clone(),
        vec![chapter],
        ExamKind::Test,
        date(LATER + 10),
    );
    let exam = exams::create(&store, &l.owner, exam).unwrap().id;
    let fragile = |days| {
        let proposal = preparations::preview(&store, &l.owner, &exam, on(days)).unwrap();
        proposal.chapters[0].need.fragile
    };

    let id = reactivate(&store, &l, LATER);
    for rank in 0..3 {
        run(&store, &l.owner, &id, LATER + rank, 40);
    }
    // L'échec de l'entretien l'emporte sur la réussite de l'apprentissage.
    assert_eq!(fragile(LATER + 3), Ratio { count: 1, total: 1 });
    let offer = maintenance::relearning(&store, &l.owner, &id)
        .unwrap()
        .unwrap();
    let new = maintenance::relearn(&store, &l.owner, &offer, on(LATER + 3)).unwrap();
    run(&store, &l.owner, &new.id, LATER + 3, 0);
    run(&store, &l.owner, &new.id, LATER + 4, 80);
    assert_eq!(fragile(LATER + 4), Ratio { count: 0, total: 1 });
}

/// Une préparation à faire prend une place dans la journée.
#[test]
fn preparations_of_the_day_count_against_a_light_day() {
    let db = TempDb::new("maintenance-light");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let chapter = courses::course(&store, &l.owner, &l.course)
        .unwrap()
        .chapter_id;
    // La veille du contrôle : la préparation ne peut tomber que ce jour.
    let exam = ExamDetails::new(
        l.subject.clone(),
        vec![chapter],
        ExamKind::Test,
        date(LATER + 1),
    );
    let exam = exams::create(&store, &l.owner, exam).unwrap().id;
    let mut limits = Capacity::default();
    limits.set_weekly(date(LATER).weekday(), Some(Limit::new(1)));
    capacity::save(&store, &l.owner, 0, &limits).unwrap();
    assert_eq!(
        suggested(&store, &l, LATER, false),
        std::slice::from_ref(&l.finished)
    );

    let proposal = preparations::preview(&store, &l.owner, &exam, on(LATER)).unwrap();
    preparations::accept(&store, &l.owner, &proposal, on(LATER)).unwrap();
    assert!(suggested(&store, &l, LATER, false).is_empty());
}

#[test]
fn a_backup_restores_maintenance_cycles() {
    let (first, second) = (
        TempDb::new("maintenance-export"),
        TempDb::new("maintenance-import"),
    );
    let source = Store::open(first.path()).unwrap();
    let l = lesson(&source);
    let id = reactivate(&source, &l, LATER);
    run(&source, &l.owner, &id, LATER, 100);
    // Avec un J d'entretien déplacé et une préparation de son chapitre.
    let now = on(LATER);
    let shown = reschedule::preview(&source, &l.owner, &id, date(LATER + 4), now).unwrap();
    reschedule::confirm(&source, &l.owner, &shown, true, now).unwrap();
    let chapter = courses::course(&source, &l.owner, &l.course)
        .unwrap()
        .chapter_id;
    let exam = ExamDetails::new(
        l.subject.clone(),
        vec![chapter],
        ExamKind::Test,
        date(LATER + 6),
    );
    let exam = exams::create(&source, &l.owner, exam).unwrap().id;
    let proposal = preparations::preview(&source, &l.owner, &exam, now).unwrap();
    preparations::accept(&source, &l.owner, &proposal, now).unwrap();

    let target = Store::open(second.path()).unwrap();
    let restored = transfer(&source, &l.owner, on(LATER), &second, &target);
    let owner = restored.id;

    assert_eq!(cycle(&target, &owner, &id), cycle(&source, &l.owner, &id));
    assert_eq!(
        engine::attempts(&target, &owner, &id),
        engine::attempts(&source, &l.owner, &id)
    );
    assert_eq!(
        archives::open(&target, &owner, &l.finished),
        archives::open(&source, &l.owner, &l.finished)
    );
    let moved = reschedule::current(&source, &l.owner, &id).unwrap();
    assert!(moved.is_some());
    assert_eq!(reschedule::current(&target, &owner, &id), Ok(moved));
    let saved = preparations::for_exam(&source, &l.owner, &exam).unwrap();
    assert!(!saved.is_empty());
    assert_eq!(preparations::for_exam(&target, &owner, &exam), Ok(saved));
    assert_eq!(
        review::open(&target, &owner, &id, on(LATER + 4))
            .unwrap()
            .sheet
            .step
            .threshold()
            .percent(),
        85
    );
}

/// Passe le profil par un fichier d'archive, rangé à côté de la base d'arrivée.
fn transfer(
    source: &Store,
    owner: &ProfileId,
    now: i64,
    folder: &TempDb,
    target: &Store,
) -> ProfileSummary {
    let file = folder.path().with_file_name("profil.memora");
    backup::export(source, owner, now, Pictures::Included, &file).unwrap();
    let mut file = backup::open::<StoreError>(&file).unwrap();
    backup::restore(target, &mut file, OnDuplicate::Refuse).unwrap()
}

/// L'état propre à la reprise : un entretien arrêté, avec sa séance restée ouverte
/// et son déplacement.
#[test]
fn a_backup_restores_a_stopped_maintenance() {
    let (first, second) = (
        TempDb::new("maintenance-stopped-export"),
        TempDb::new("maintenance-stopped-import"),
    );
    let source = Store::open(first.path()).unwrap();
    let l = lesson(&source);
    let id = reactivate(&source, &l, LATER);
    for rank in 0..3 {
        run(&source, &l.owner, &id, LATER + rank, 40);
    }
    let now = on(LATER + 3);
    let shown = reschedule::preview(&source, &l.owner, &id, date(LATER + 5), now).unwrap();
    reschedule::confirm(&source, &l.owner, &shown, true, now).unwrap();
    let now = on(LATER + 5);
    let open = review::open(&source, &l.owner, &id, now).unwrap();
    review::confirm_score(&source, &l.owner, &open.review.id, score(90)).unwrap();
    let offer = maintenance::relearning(&source, &l.owner, &id)
        .unwrap()
        .unwrap();
    maintenance::relearn(&source, &l.owner, &offer, now).unwrap();

    let target = Store::open(second.path()).unwrap();
    let restored = transfer(&source, &l.owner, now, &second, &target);
    let owner = restored.id;

    assert_eq!(cycle(&target, &owner, &id), cycle(&source, &l.owner, &id));
    let course = Target::Course(l.course.clone());
    assert_eq!(
        courses::cycles(&target, &owner, &course),
        courses::cycles(&source, &l.owner, &course)
    );
    assert_eq!(
        review::review(&target, &owner, &open.review.id),
        review::review(&source, &l.owner, &open.review.id)
    );
    assert_eq!(
        archives::list(&target, &owner, &Filter::default())
            .unwrap()
            .len(),
        1
    );
}
