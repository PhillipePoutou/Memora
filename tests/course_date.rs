//! Correction de la date d'un cours et J0 (#131). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        backup::{OnDuplicate, Pictures},
        capacity::{Capacity, Limit, NaiveDate, Weekday},
        course::{Chapter, ChapterDetails, Course, CourseDetails, NotionDetails},
        cycle::{Cycle, CycleId, CycleState, Target},
        engine::Score,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails},
    },
    storage::Store,
    usecases::{
        Error, backup, capacity, courses, engine, profiles, redistribution, reschedule, review,
        subjects,
    },
};

/// Midi UTC, le lundi 21 décembre 2026.
const MONDAY: i64 = 1_797_854_400;

fn on(days: i64) -> i64 {
    MONDAY + days * 86_400
}

/// `days` jours après le lundi 21 décembre.
fn day(days: i64) -> NaiveDate {
    "2026-12-21".parse::<NaiveDate>().unwrap() + chrono::TimeDelta::days(days)
}

struct Desk {
    db: TempDb,
    store: Store,
    owner: ProfileId,
    chapter: Chapter,
}

impl Desk {
    fn new(test: &str) -> Self {
        let db = TempDb::new(test);
        let store = Store::open(db.path()).unwrap();
        let details = ProfileDetails {
            name: "Élève".into(),
            program: Some(Program::College(CollegeGrade::Troisieme)),
            establishment: None,
            time_zone: "Europe/Paris".parse().unwrap(),
            preferences: Preferences::default(),
        };
        let owner = profiles::create(&store, details).unwrap().id;
        let subject = SubjectDetails::new("Matière fictive", PALETTE[0]);
        let subject = subjects::create(&store, &owner, subject).unwrap().id;
        let chapter = ChapterDetails::new("Chapitre fictif");
        let chapter = courses::create_chapter(&store, &owner, &subject, chapter).unwrap();
        Self {
            db,
            store,
            owner,
            chapter,
        }
    }

    fn course(&self, title: &str, days: i64) -> Course {
        let details = CourseDetails {
            title: Some(title.into()),
            ..CourseDetails::new(day(days))
        };
        courses::create_course(&self.store, &self.owner, &self.chapter.id, details).unwrap()
    }

    fn open(&self, target: Target, days: i64) -> CycleId {
        courses::open_cycle(&self.store, &self.owner, &target, day(days))
            .unwrap()
            .id
    }

    /// Un cours daté dans `days` jours et son cycle, au J0 du même jour.
    fn followed(&self, title: &str, days: i64) -> (Course, CycleId) {
        let course = self.course(title, days);
        let cycle = self.open(Target::Course(course.id.clone()), days);
        (course, cycle)
    }

    fn correct(&self, course: &Course, days: i64) -> Course {
        let now = courses::course(&self.store, &self.owner, &course.id).unwrap();
        let details = CourseDetails {
            date: day(days),
            ..now.details
        };
        courses::update_course(&self.store, &self.owner, &course.id, now.version, details).unwrap()
    }

    fn cycle(&self, id: &CycleId) -> Cycle {
        courses::cycle(&self.store, &self.owner, id).unwrap()
    }

    #[track_caller]
    fn dates(&self, id: &CycleId, start: i64, due: i64) {
        let cycle = self.cycle(id);
        assert_eq!((cycle.start, cycle.due), (day(start), Some(day(due))));
    }

    /// Choix de l'élève (#18), fait le lundi.
    fn choose(&self, id: &CycleId, days: i64) {
        let shown = reschedule::preview(&self.store, &self.owner, id, day(days), on(0)).unwrap();
        reschedule::confirm(&self.store, &self.owner, &shown, true, on(0)).unwrap();
    }

    fn postponed(&self, id: &CycleId) -> Option<(NaiveDate, NaiveDate)> {
        let found = reschedule::current(&self.store, &self.owner, id).unwrap();
        found.map(|p| (p.engine, p.date))
    }

    /// Fait la séance attendue dans `days` jours.
    fn run(&self, id: &CycleId, days: i64) {
        let session = review::open(&self.store, &self.owner, id, on(days)).unwrap();
        let review_id = &session.review.id;
        let score = Score::new(100).unwrap();
        let version = review::confirm_score(&self.store, &self.owner, review_id, score)
            .unwrap()
            .version;
        let key = &session.key;
        review::finish(&self.store, &self.owner, review_id, version, key, on(days)).unwrap();
    }
}

#[test]
fn a_course_dated_in_the_future_by_mistake_is_no_longer_blocked() {
    let d = Desk::new("date-future");
    let (course, id) = d.followed("Cours", 30);
    let refused = review::open(&d.store, &d.owner, &id, on(0));
    assert_eq!(refused.err(), Some(Error::Invalid(Invalid::EarlyReview)));
    let before = d.cycle(&id);
    d.correct(&course, 0);
    d.dates(&id, 0, 0);
    assert_eq!(d.cycle(&id).version, before.version + 1);
    d.run(&id, 0);
    d.dates(&id, 0, 1);
}

#[test]
fn the_j0_follows_the_course_to_the_past_or_to_another_future_day() {
    let d = Desk::new("date-both-ways");
    let (course, id) = d.followed("Cours", 30);
    for days in [-5, 12, 40] {
        d.correct(&course, days);
        d.dates(&id, days, days);
    }
}

#[test]
fn notion_cycles_follow_but_other_targets_stay() {
    let d = Desk::new("date-targets");
    let (course, id) = d.followed("Cours", 30);
    let notion = |title: &str| {
        let details = NotionDetails::new(title);
        courses::add_notion(&d.store, &d.owner, &course.id, details)
            .unwrap()
            .id
    };
    let same_day = d.open(Target::Notion(notion("Une")), 30);
    let other_day = d.open(Target::Notion(notion("Deux")), 33);
    // Le chapitre réunit plusieurs cours : son J0 n'est pas celui d'un seul.
    let chapter = d.open(Target::Chapter(d.chapter.id.clone()), 30);
    let (_, neighbour) = d.followed("Voisin", 30);
    d.correct(&course, 0);
    d.dates(&id, 0, 0);
    d.dates(&same_day, 0, 0);
    d.dates(&other_day, 33, 33);
    d.dates(&chapter, 30, 30);
    d.dates(&neighbour, 30, 30);
}

#[test]
fn a_validated_session_freezes_the_cycle_and_its_history() {
    let d = Desk::new("date-validated");
    let (course, id) = d.followed("Cours", 0);
    d.run(&id, 0);
    let before = d.cycle(&id);
    let history = engine::attempts(&d.store, &d.owner, &id).unwrap();
    d.correct(&course, -3);
    d.correct(&course, 20);
    assert_eq!(d.cycle(&id), before);
    assert_eq!(engine::attempts(&d.store, &d.owner, &id).unwrap(), history);
}

#[test]
fn a_cycle_resuming_a_finished_one_keeps_its_own_start() {
    let d = Desk::new("date-resumed");
    let (course, first) = d.followed("Cours", 0);
    while d.cycle(&first).state == CycleState::Active {
        let due = d.cycle(&first).due.unwrap();
        d.run(&first, (due - day(0)).num_days());
    }
    let again = d.open(Target::Course(course.id.clone()), 0);
    d.correct(&course, 5);
    d.dates(&again, 0, 0);
}

#[test]
fn a_day_chosen_by_the_student_is_kept_unless_it_precedes_the_new_j0() {
    let d = Desk::new("date-chosen");
    let (course, id) = d.followed("Cours", 30);
    d.choose(&id, 35);
    d.choose(&id, 36);
    d.correct(&course, 2);
    d.dates(&id, 2, 36);
    assert_eq!(d.postponed(&id), Some((day(2), day(36))));
    // Annuler le choix rend le nouveau J0.
    let version = d.cycle(&id).version;
    reschedule::undo(&d.store, &d.owner, &id, version).unwrap();
    d.dates(&id, 2, 2);
    // Une date choisie avant le nouveau J0 ne tient plus.
    d.choose(&id, 4);
    d.correct(&course, 10);
    d.dates(&id, 10, 10);
    assert_eq!(d.postponed(&id), None);
    // Choisie puis rattrapée par la correction : plus de déplacement.
    d.choose(&id, 12);
    d.correct(&course, 12);
    d.dates(&id, 12, 12);
    assert_eq!(d.postponed(&id), None);
}

#[test]
fn a_redistributed_j0_goes_back_to_the_corrected_day() {
    let d = Desk::new("date-redistributed");
    let (course, id) = d.followed("Cours", 1);
    let mut limits = Capacity::default();
    limits.set_weekly(Weekday::Tue, Some(Limit::new(0)));
    let version = capacity::settings(&d.store, &d.owner).unwrap().version;
    capacity::save(&d.store, &d.owner, version, &limits).unwrap();
    let proposal = redistribution::preview(&d.store, &d.owner, on(0)).unwrap();
    redistribution::accept(&d.store, &d.owner, &proposal, on(0)).unwrap();
    assert!(d.postponed(&id).is_some());
    d.correct(&course, 4);
    d.dates(&id, 4, 4);
    assert_eq!(d.postponed(&id), None);
    // Corrigé vers un jour plein : le plafond propose de nouveau de le déplacer.
    d.correct(&course, 1);
    let again = redistribution::preview(&d.store, &d.owner, on(0)).unwrap();
    assert!(again.moves.iter().any(|m| m.item.card.cycle_id == id));
}

#[test]
fn putting_the_old_date_back_undoes_the_correction() {
    let d = Desk::new("date-undone");
    let (course, id) = d.followed("Cours", 30);
    for chosen in [None, Some(35)] {
        if let Some(chosen) = chosen {
            d.choose(&id, chosen);
        }
        let before = (d.cycle(&id), d.postponed(&id));
        d.correct(&course, 2);
        d.correct(&course, 30);
        let after = d.cycle(&id);
        assert_eq!(
            (after.start, after.due, after.step, d.postponed(&id)),
            (before.0.start, before.0.due, before.0.step, before.1)
        );
    }
}

#[test]
fn a_started_session_keeps_its_score_and_its_boxes() {
    let d = Desk::new("date-started");
    let (course, id) = d.followed("Cours", 0);
    let notion = courses::add_notion(&d.store, &d.owner, &course.id, NotionDetails::new("Une"))
        .unwrap()
        .id;
    let session = review::open(&d.store, &d.owner, &id, on(0)).unwrap();
    let review_id = session.review.id.clone();
    let score = Score::new(70).unwrap();
    review::confirm_score(&d.store, &d.owner, &review_id, score).unwrap();
    let kept = review::check(&d.store, &d.owner, &review_id, &notion, true).unwrap();

    d.correct(&course, 1);
    // Reprise, mais pas validable avant le nouveau J0.
    let resumed = review::open(&d.store, &d.owner, &id, on(0)).unwrap();
    assert_eq!(resumed.review, kept);
    let early = review::finish(
        &d.store,
        &d.owner,
        &review_id,
        kept.version,
        &resumed.key,
        on(0),
    );
    assert_eq!(early.err(), Some(Error::Invalid(Invalid::EarlyReview)));

    d.correct(&course, -2);
    let resumed = review::open(&d.store, &d.owner, &id, on(0)).unwrap();
    assert_eq!(resumed.review, kept);
    let key = &resumed.key;
    review::finish(&d.store, &d.owner, &review_id, kept.version, key, on(0)).unwrap();
    d.dates(&id, -2, 1);
}

#[test]
fn a_corrected_j0_survives_a_backup_and_its_restoration() {
    let d = Desk::new("date-backup");
    let (course, id) = d.followed("Cours", 30);
    d.choose(&id, 35);
    d.correct(&course, 2);
    let file = d.db.path().with_extension("memora");
    let _ = std::fs::remove_file(&file);
    backup::export(&d.store, &d.owner, on(0), Pictures::Included, &file).unwrap();

    let other = TempDb::new("date-restored");
    let store = Store::open(other.path()).unwrap();
    let mut input = backup::open::<()>(&file).unwrap();
    let owner = backup::restore(&store, &mut input, OnDuplicate::Refuse)
        .unwrap()
        .id;
    let restored = courses::cycle(&store, &owner, &id).unwrap();
    assert_eq!(restored, d.cycle(&id));
    let chosen = reschedule::current(&store, &owner, &id).unwrap().unwrap();
    assert_eq!((chosen.engine, chosen.date), (day(2), day(35)));
}
