//! Déplacement volontaire d'un J (MJ-PLAN-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        capacity::{Capacity, Limit, NaiveDate, Weekday},
        course::{ChapterDetails, ChapterId, CourseDetails},
        cycle::{CycleId, Target},
        engine::Score,
        exam::{ExamDetails, ExamKind},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        redistribution::{Blocker, Origin},
        reschedule::{Conflict, Postponement, Preview},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{
        Error, capacity, courses, engine, exams, group, priority, profiles, redistribution,
        reschedule::{self, Outcome},
        review, subjects,
    },
};
use rusqlite::Connection;

/// Midi UTC, le lundi 21 décembre 2026.
const MONDAY: i64 = 1_797_854_400;

const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

/// Le même moment, `days` jours plus tard.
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
    subject: SubjectId,
}

impl Desk {
    fn new(test: &str) -> Self {
        let db = TempDb::new(test);
        let store = Store::open(db.path()).unwrap();
        let (owner, subject) = profile(&store, "A");
        Self {
            db,
            store,
            owner,
            subject,
        }
    }

    fn chapter(&self, title: &str) -> ChapterId {
        let details = ChapterDetails::new(title);
        courses::create_chapter(&self.store, &self.owner, &self.subject, details)
            .unwrap()
            .id
    }

    /// Un cours du chapitre dont le J0 est prévu dans `days` jours.
    fn course(
        &self,
        chapter: &ChapterId,
        title: &str,
        days: i64,
        deadline: Option<i64>,
    ) -> CycleId {
        let details = CourseDetails {
            title: Some(title.into()),
            deadline: deadline.map(day),
            ..CourseDetails::new(day(-30))
        };
        let course = courses::create_course(&self.store, &self.owner, chapter, details).unwrap();
        let target = Target::Course(course.id);
        courses::open_cycle(&self.store, &self.owner, &target, day(days))
            .unwrap()
            .id
    }

    /// Un J seul dans son chapitre.
    fn plain(&self, title: &str, days: i64) -> CycleId {
        self.course(&self.chapter(title), "Cours", days, None)
    }

    fn exam(&self, chapter: &ChapterId, days: i64) {
        let chapters = vec![chapter.clone()];
        let details = ExamDetails::new(self.subject.clone(), chapters, ExamKind::Test, day(days));
        exams::create(&self.store, &self.owner, details).unwrap();
    }

    /// Plafonds à partir du lundi. Les jours suivants restent sans limite.
    fn limits(&self, limits: &[u32]) {
        let mut capacity = Capacity::default();
        for (day, limit) in WEEK.into_iter().zip(limits) {
            capacity.set_weekly(day, Some(Limit::new(*limit)));
        }
        let version = capacity::settings(&self.store, &self.owner)
            .unwrap()
            .version;
        capacity::save(&self.store, &self.owner, version, &capacity).unwrap();
    }

    fn preview(&self, cycle: &CycleId, to: i64, now: i64) -> Result<Preview, Error<Failure>> {
        reschedule::preview(&self.store, &self.owner, cycle, day(to), on(now))
    }

    fn confirm(
        &self,
        preview: &Preview,
        overrule: bool,
        now: i64,
    ) -> Result<Outcome, Error<Failure>> {
        reschedule::confirm(&self.store, &self.owner, preview, overrule, on(now))
    }

    /// Déplace sans conflit à signaler.
    fn moved(&self, cycle: &CycleId, to: i64, now: i64) {
        let preview = self.preview(cycle, to, now).unwrap();
        assert_eq!(preview.conflicts, []);
        assert_eq!(self.confirm(&preview, false, now), Ok(Outcome::Moved));
    }

    fn undo(&self, cycle: &CycleId) -> Result<NaiveDate, Error<Failure>> {
        let version = self.version(cycle);
        let cycle = reschedule::undo(&self.store, &self.owner, cycle, version)?;
        Ok(cycle.due.unwrap())
    }

    fn current(&self, cycle: &CycleId) -> Option<Postponement> {
        reschedule::current(&self.store, &self.owner, cycle).unwrap()
    }

    fn version(&self, cycle: &CycleId) -> i64 {
        let cycle = courses::cycle(&self.store, &self.owner, cycle).unwrap();
        cycle.version
    }

    fn due(&self, cycle: &CycleId) -> NaiveDate {
        let cycle = courses::cycle(&self.store, &self.owner, cycle).unwrap();
        cycle.due.unwrap()
    }

    fn run(&self, cycle: &CycleId, days: i64, percent: i64) {
        let version = self.version(cycle);
        let score = Score::new(percent).unwrap();
        engine::complete_step(&self.store, &self.owner, cycle, version, on(days), score).unwrap();
    }

    fn sql(&self, sql: &str) {
        let db = Connection::open(self.db.path()).unwrap();
        db.execute_batch(sql).unwrap();
    }

    /// Tout ce qu'un déplacement pourrait changer.
    fn written(&self) -> Vec<String> {
        let db = Connection::open(self.db.path()).unwrap();
        let mut statement = db
            .prepare(
                "SELECT id || ' ' || version || ' ' || coalesce(due_day, '') FROM cycles
                 UNION ALL SELECT cycle_id || ' ' || origin || ' ' || from_day || ' ' || to_day
                     FROM review_moves
                 UNION ALL SELECT id || ' ' || version FROM reviews ORDER BY 1",
            )
            .unwrap();
        let rows = statement.query_map([], |r| r.get(0)).unwrap();
        rows.map(|row| row.unwrap()).collect()
    }
}

type Failure = memora::storage::StoreError;

fn profile(store: &Store, name: &str) -> (ProfileId, SubjectId) {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Sixieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let subject = SubjectDetails::new("Maths", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    (owner, subject)
}

/// T09. J0, J1 puis J3 à leurs dates amènent le J7 au jour 7. Reporté au jour 10 et
/// réussi au seuil, il donne le J15 huit jours après la séance : au jour 18.
#[test]
fn a_j7_postponed_to_day_10_and_passed_gives_day_18() {
    let desk = Desk::new("reschedule-t09");
    let id = desk.plain("Fractions", 0);
    for (days, score) in [(0, 0), (1, 50), (3, 60)] {
        desk.run(&id, days, score);
    }
    assert_eq!(desk.due(&id), day(7));
    desk.moved(&id, 10, 3);
    let postponed = desk.current(&id).unwrap();
    assert_eq!(
        (postponed.engine, postponed.date, postponed.origin),
        (day(7), day(10), Origin::Manual)
    );
    // Trop tôt à la date du moteur : la date choisie pilote.
    assert_eq!(
        review::open(&desk.store, &desk.owner, &id, on(7)).unwrap_err(),
        Error::Invalid(Invalid::EarlyReview)
    );
    desk.run(&id, 10, 70);
    let cycle = courses::cycle(&desk.store, &desk.owner, &id).unwrap();
    assert_eq!((cycle.step.day(), cycle.due), (15, Some(day(18))));
    // La séance faite, plus rien à annuler. Le report reste au dossier.
    assert_eq!(desk.current(&id), None);
    assert_eq!(desk.undo(&id), Err(Error::Invalid(Invalid::NothingToUndo)));
    let journal = redistribution::moves(&desk.store, &desk.owner, &id).unwrap();
    assert_eq!(journal.len(), 1);
    assert_eq!((journal[0].from, journal[0].to), (day(7), day(10)));
}

#[test]
fn conflicts_with_the_limit_and_the_exam_need_an_explicit_agreement() {
    let desk = Desk::new("reschedule-conflicts");
    let chapter = desk.chapter("Contrôle");
    let id = desk.course(&chapter, "Cours", 0, Some(2));
    desk.exam(&chapter, 2);
    desk.plain("Autre", 2);
    desk.limits(&[5, 5, 1, 0, 5]);
    let untouched = desk.written();

    let preview = desk.preview(&id, 2, 0).unwrap();
    assert_eq!((preview.from, preview.to), (day(0), day(2)));
    assert_eq!((preview.planned, preview.limit), (1, Some(Limit::new(1))));
    let over = Conflict::OverLimit {
        planned: 2,
        preparations: 0,
        limit: 1,
    };
    assert_eq!(
        preview.conflicts,
        [over, Conflict::Exam(day(2)), Conflict::Deadline(day(2))]
    );
    // Rien de libre avant le contrôle.
    assert_eq!(preview.first_free, None);
    let warning = preview.to_string();
    for part in ["2 J prévus pour un plafond de 1", "contrôle le 23/12/2026"] {
        assert!(warning.contains(part), "{warning}");
    }
    assert_eq!(desk.written(), untouched);
    assert_eq!(
        desk.confirm(&preview, false, 0),
        Err(Error::Invalid(Invalid::UnconfirmedConflicts))
    );
    assert_eq!(desk.written(), untouched);
    assert_eq!(desk.confirm(&preview, true, 0), Ok(Outcome::Moved));
    assert_eq!(desk.due(&id), day(2));

    // Jour à zéro : la première date libre est proposée, sans être imposée.
    let other = desk.plain("Libre", 0);
    let preview = desk.preview(&other, 3, 0).unwrap();
    assert_eq!(preview.conflicts, [Conflict::Unavailable]);
    assert_eq!(preview.first_free, Some(day(4)));
    assert_eq!(desk.confirm(&preview, true, 0), Ok(Outcome::Moved));
    assert_eq!(desk.due(&other), day(3));
}

#[test]
fn a_day_never_set_has_no_limit() {
    let desk = Desk::new("reschedule-unset");
    let id = desk.plain("Seul", 0);
    for n in 0..9 {
        desk.plain(&format!("Autre {n}"), 4);
    }
    let preview = desk.preview(&id, 4, 0).unwrap();
    assert_eq!((preview.limit, preview.planned), (None, 9));
    assert_eq!(preview.conflicts, []);
}

#[test]
fn refused_dates_and_reviews_write_nothing() {
    let desk = Desk::new("reschedule-refused");
    let id = desk.plain("Refus", 0);
    desk.run(&id, 0, 0);
    let refused = |to, now| match desk.preview(&id, to, now) {
        Err(Error::Invalid(cause)) => cause,
        other => panic!("{other:?}"),
    };
    let untouched = desk.written();
    assert_eq!(refused(-1, 0), Invalid::Date);
    assert_eq!(refused(1, 0), Invalid::SameDate);
    // Avancer au jour de la dernière séance enchaînerait deux paliers.
    assert_eq!(refused(0, 0), Invalid::ReviewedThatDay);
    assert_eq!(desk.written(), untouched);

    let session = review::open(&desk.store, &desk.owner, &id, on(1)).unwrap();
    let shown = desk.preview(&id, 3, 1).unwrap();
    let score = Score::new(80).unwrap();
    review::confirm_score(&desk.store, &desk.owner, &session.review.id, score).unwrap();
    assert_eq!(refused(3, 1), Invalid::StartedReview);
    let untouched = desk.written();
    assert_eq!(
        desk.confirm(&shown, false, 1),
        Err(Error::Invalid(Invalid::StartedReview))
    );
    assert_eq!(desk.written(), untouched);

    // Un J terminé ne se déplace pas.
    desk.sql("UPDATE cycles SET state = 'archived', due_day = NULL");
    assert_eq!(refused(3, 1), Invalid::FinishedCycle);
    assert_eq!(desk.undo_error(&id), Invalid::FinishedCycle);
}

impl Desk {
    fn undo_error(&self, cycle: &CycleId) -> Invalid {
        let version = self.version(cycle);
        match reschedule::undo(&self.store, &self.owner, cycle, version) {
            Err(Error::Invalid(cause)) => cause,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_started_review_cannot_be_moved_back_either() {
    let desk = Desk::new("reschedule-started-undo");
    let id = desk.plain("Commencée", 0);
    desk.moved(&id, 1, 0);
    let session = review::open(&desk.store, &desk.owner, &id, on(1)).unwrap();
    let score = Score::new(80).unwrap();
    review::confirm_score(&desk.store, &desk.owner, &session.review.id, score).unwrap();
    let untouched = desk.written();
    assert_eq!(desk.undo_error(&id), Invalid::StartedReview);
    assert_eq!(desk.written(), untouched);
}

#[test]
fn undo_restores_the_date_the_load_and_the_protection() {
    let desk = Desk::new("reschedule-undo");
    let id = desk.plain("Déplacé", 0);
    desk.plain("Resté", 0);
    desk.limits(&[2, 2, 2]);
    let loads = |desk: &Desk| {
        let proposal = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
        proposal.days.iter().map(|d| d.before).collect::<Vec<_>>()
    };
    let before = loads(&desk);
    desk.moved(&id, 1, 0);
    desk.moved(&id, 2, 0);
    assert_eq!(loads(&desk)[..3], [1, 0, 1]);
    let postponed = desk.current(&id).unwrap();
    assert_eq!((postponed.engine, postponed.previous), (day(0), day(1)));

    // Un aperçu d'avant l'annulation ne vaut plus, sa version non plus.
    let stale = postponed.version;
    assert_eq!(desk.undo(&id), Ok(day(1)));
    assert_eq!(
        reschedule::undo(&desk.store, &desk.owner, &id, stale),
        Err(Error::Conflict)
    );
    assert_eq!(desk.undo(&id), Ok(day(0)));
    assert_eq!(loads(&desk), before);
    assert_eq!(desk.current(&id), None);
    let journal = redistribution::moves(&desk.store, &desk.owner, &id).unwrap();
    assert_eq!(journal, []);
    // Redevenu ordinaire : la redistribution peut de nouveau le déplacer.
    desk.limits(&[0]);
    let proposal = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
    assert_eq!(proposal.moves.len(), 2);
}

#[test]
fn redistribution_never_undoes_a_personal_appointment() {
    let desk = Desk::new("reschedule-redistribution");
    let chosen = desk.plain("Rendez-vous", 0);
    desk.plain("Déjà là", 1);
    desk.limits(&[9, 9]);
    let shown = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
    desk.moved(&chosen, 1, 0);
    // La proposition d'avant le déplacement ne s'applique plus.
    assert!(matches!(
        redistribution::accept(&desk.store, &desk.owner, &shown, on(0)),
        Ok(redistribution::Outcome::Outdated(_))
    ));
    desk.limits(&[9, 0]);
    let proposal = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
    let kept = &proposal.conflicts[0].choices;
    let kept = kept.iter().find(|c| c.item.card.cycle_id == chosen);
    assert_eq!(kept.unwrap().blocker, Blocker::Manual);
    assert!(
        proposal
            .moves
            .iter()
            .all(|m| m.item.card.cycle_id != chosen)
    );
    redistribution::accept(&desk.store, &desk.owner, &proposal, on(0)).unwrap();
    assert_eq!(desk.due(&chosen), day(1));
}

#[test]
fn a_move_reorders_the_day_splits_the_bubble_and_retires_the_open_session() {
    let desk = Desk::new("reschedule-group");
    let chapter = desk.chapter("Fractions");
    let first = desk.course(&chapter, "Somme", 0, None);
    let second = desk.course(&chapter, "Produit", 0, None);
    let opened = group::open(&desk.store, &desk.owner, &chapter, on(0)).unwrap();
    let ids = |days| {
        let ranked = priority::due(&desk.store, &desk.owner, on(days)).unwrap();
        let ids = ranked.items.into_iter().map(|i| i.card.cycle_id);
        ids.collect::<Vec<_>>()
    };
    let gone = ids(0)[0].clone();
    let kept = if gone == first { second } else { first };
    desk.moved(&gone, 1, 0);
    assert_eq!(ids(0), std::slice::from_ref(&kept));
    let groups = group::due(&desk.store, &desk.owner, on(0)).unwrap().groups;
    assert_eq!(groups[0].cycles(), 1);
    let stale = opened.sections.iter().find(|s| s.review.cycle_id == gone);
    let score = Score::new(80).unwrap();
    assert_eq!(
        review::confirm_score(&desk.store, &desk.owner, &stale.unwrap().review.id, score),
        Err(Error::Conflict)
    );
    // Le lendemain ils se retrouvent, le J reporté classé à sa date du moteur.
    assert_eq!(ids(1).len(), 2);
    let groups = group::due(&desk.store, &desk.owner, on(1)).unwrap().groups;
    assert_eq!(groups[0].cycles(), 2);
    let rival = desk.plain("Plus récent", 1);
    assert_eq!(ids(1)[2], rival);
    let reopened = review::open(&desk.store, &desk.owner, &gone, on(1)).unwrap();
    assert_eq!(reopened.review.score, None);
}

#[test]
fn a_changed_situation_or_a_failure_writes_nothing() {
    let desk = Desk::new("reschedule-atomic");
    let id = desk.plain("Déplacé", 0);
    desk.limits(&[9, 9]);
    let shown = desk.preview(&id, 1, 0).unwrap();
    desk.plain("Arrivé entre-temps", 1);
    let fresh = desk.preview(&id, 1, 0).unwrap();
    let untouched = desk.written();
    assert_eq!(
        desk.confirm(&shown, true, 0),
        Ok(Outcome::Outdated(fresh.clone()))
    );
    // Le lendemain, l'aperçu de la veille ne vaut plus non plus.
    assert!(matches!(
        desk.confirm(&fresh, true, 1),
        Ok(Outcome::Outdated(_))
    ));
    assert_eq!(desk.written(), untouched);
    // Un plafond ou un contrôle ajouté le périme aussi.
    desk.limits(&[9, 8]);
    let limited = desk.preview(&id, 1, 0).unwrap();
    assert_eq!(
        desk.confirm(&fresh, true, 0),
        Ok(Outcome::Outdated(limited.clone()))
    );
    let chapter = group::due(&desk.store, &desk.owner, on(0)).unwrap().groups[0]
        .chapter
        .clone();
    desk.exam(&chapter, 1);
    let examined = desk.preview(&id, 1, 0).unwrap();
    assert_eq!(examined.conflicts, [Conflict::Exam(day(1))]);
    assert_eq!(
        desk.confirm(&limited, true, 0),
        Ok(Outcome::Outdated(examined))
    );
    assert_eq!(desk.written(), untouched);
    let fresh = desk.preview(&id, 1, 0).unwrap();

    desk.sql(
        "CREATE TRIGGER panne BEFORE UPDATE ON cycles BEGIN SELECT RAISE(ABORT, 'panne'); END",
    );
    assert!(matches!(
        desk.confirm(&fresh, true, 0),
        Err(Error::Storage(_))
    ));
    assert_eq!(desk.written(), untouched);
    desk.sql("DROP TRIGGER panne");
    assert_eq!(desk.confirm(&fresh, true, 0), Ok(Outcome::Moved));
    // Confirmer deux fois ne déplace rien de plus.
    let written = desk.written();
    assert_eq!(desk.confirm(&fresh, false, 0), Err(Error::Conflict));
    desk.sql(
        "CREATE TRIGGER panne BEFORE UPDATE ON cycles BEGIN SELECT RAISE(ABORT, 'panne'); END",
    );
    let refused = reschedule::undo(&desk.store, &desk.owner, &id, desk.version(&id));
    assert!(matches!(refused, Err(Error::Storage(_))));
    assert_eq!(desk.written(), written);
}

#[test]
fn profiles_do_not_see_each_other() {
    let desk = Desk::new("reschedule-owner");
    let mine = desk.plain("À moi", 0);
    let shown = desk.preview(&mine, 1, 0).unwrap();
    let (other, _) = profile(&desk.store, "B");
    let untouched = desk.written();
    let store = &desk.store;
    assert_eq!(
        reschedule::preview(store, &other, &mine, day(1), on(0)),
        Err(Error::NotFound)
    );
    assert_eq!(
        reschedule::confirm(store, &other, &shown, true, on(0)),
        Err(Error::NotFound)
    );
    assert_eq!(
        reschedule::undo(store, &other, &mine, shown.version),
        Err(Error::NotFound)
    );
    assert_eq!(
        reschedule::current(store, &other, &mine),
        Err(Error::NotFound)
    );
    assert_eq!(desk.written(), untouched);
}

#[test]
fn only_the_exams_the_planned_date_still_precedes_are_reported() {
    let desk = Desk::new("reschedule-exams");
    let chapter = desk.chapter("Deux contrôles");
    let id = desk.course(&chapter, "Cours", 5, None);
    desk.exam(&chapter, 2);
    desk.exam(&chapter, 10);
    assert_eq!(desk.preview(&id, 4, 0).unwrap().conflicts, []);
    let later = desk.preview(&id, 12, 0).unwrap();
    assert_eq!(later.conflicts, [Conflict::Exam(day(10))]);
    // Le contrôle passé avant la date prévue ne prive pas d'un jour libre.
    desk.limits(&[9, 9, 9, 9, 0]);
    let full = desk.preview(&id, 4, 0).unwrap();
    assert_eq!(full.conflicts, [Conflict::Unavailable]);
    // Le jour 5 est la date actuelle du J : ce n'est pas une autre date à proposer.
    assert_eq!(full.first_free, Some(day(6)));
    // Une échéance antérieure à la date prévue est ignorée ; un contrôle le jour
    // prévu reste signalé si le J passe après.
    let same_day = desk.chapter("Le jour même");
    let id = desk.course(&same_day, "Cours", 5, Some(3));
    desk.exam(&same_day, 5);
    let after = desk.preview(&id, 6, 0).unwrap();
    assert_eq!(after.conflicts, [Conflict::Exam(day(5))]);
}

#[test]
fn every_pending_move_can_be_seen_and_undone() {
    let desk = Desk::new("reschedule-back");
    let id = desk.plain("Retour", 0);
    desk.limits(&[0]);
    let proposal = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
    redistribution::accept(&desk.store, &desk.owner, &proposal, on(0)).unwrap();
    let accepted = desk.current(&id).unwrap();
    assert_eq!(accepted.origin, Origin::Redistribution);
    // Revenu à la date du moteur par choix : toujours protégé et annulable.
    let back = desk.preview(&id, 0, 0).unwrap();
    assert_eq!(desk.confirm(&back, true, 0), Ok(Outcome::Moved));
    let chosen = desk.current(&id).unwrap();
    assert_eq!((chosen.engine, chosen.date), (day(0), day(0)));
    assert_eq!(chosen.origin, Origin::Manual);
    assert_eq!(desk.undo(&id), Ok(accepted.date));
    // Une proposition acceptée s'annule aussi.
    assert_eq!(desk.undo(&id), Ok(day(0)));
    assert_eq!(desk.current(&id), None);
}

#[test]
fn the_first_free_day_is_never_the_date_the_review_already_has() {
    let desk = Desk::new("reschedule-first-free");
    let id = desk.plain("Seul", 1);
    desk.limits(&[0]);
    let preview = desk.preview(&id, 0, 0).unwrap();
    assert_eq!((preview.from, preview.to), (day(1), day(0)));
    assert_eq!(preview.conflicts, [Conflict::Unavailable]);
    assert_eq!(preview.first_free, Some(day(2)));
}
