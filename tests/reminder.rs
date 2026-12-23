//! Rappels facultatifs (MJ-NOTIF-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        backup::{OnDuplicate, Pictures},
        capacity::{Capacity, Limit, NaiveDate, Weekday},
        course::{ChapterDetails, ChapterId, CourseDetails},
        cycle::{CycleId, Target},
        engine::Score,
        exam::{Exam, ExamDetails, ExamKind, ExamState, Outcome as Received},
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        reminder::{Changes, Kind, Permission, Reminder, Setting, Settings},
        subject::{PALETTE, SubjectDetails, SubjectId},
        time_zone::TimeZone,
    },
    storage::{Store, StoreError},
    usecases::{
        Error, archives, backup, capacity, courses, engine, exams, maintenance, preparations,
        profiles, redistribution, reminders, reschedule, subjects,
    },
};

/// Midi UTC, le lundi 21 décembre 2026 : 13 h à Paris, avant l'heure des rappels.
const MONDAY: i64 = 1_797_854_400;
const DAY: i64 = 86_400;

/// Le même moment, `days` jours plus tard.
fn on(days: i64) -> i64 {
    MONDAY + days * DAY
}

/// `days` jours après le lundi 21 décembre.
fn day(days: i64) -> NaiveDate {
    "2026-12-21".parse::<NaiveDate>().unwrap() + chrono::TimeDelta::days(days)
}

/// 17 h à Paris en hiver, `days` jours après le lundi.
fn evening(days: i64) -> i64 {
    on(days) + 4 * 3_600
}

/// 17 h à Paris, hiver comme été, pour les dates lointaines.
fn paris_evening(days: i64) -> i64 {
    let paris: TimeZone = "Europe/Paris".parse().unwrap();
    paris.instant(day(days), "17:00".parse().unwrap()).unwrap()
}

struct Desk {
    _db: TempDb,
    store: Store,
    owner: ProfileId,
    subject: SubjectId,
    /// Ce qui est en attente sur l'appareil.
    device: Vec<Reminder>,
}

fn profile(store: &Store, name: &str) -> (ProfileId, SubjectId) {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Sixieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let subject = SubjectDetails::new("Matière fictive", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    (owner, subject)
}

impl Desk {
    fn new(test: &str) -> Self {
        let db = TempDb::new(test);
        let store = Store::open(db.path()).unwrap();
        let (owner, subject) = profile(&store, "Élève fictif");
        Self {
            _db: db,
            store,
            owner,
            subject,
            device: Vec::new(),
        }
    }

    fn enable(&self, kind: Kind) {
        self.set(kind, true, "17:00");
    }

    fn set(&self, kind: Kind, enabled: bool, at: &str) {
        let at = at.parse().unwrap();
        reminders::set(&self.store, &self.owner, kind, Setting { enabled, at }).unwrap();
    }

    fn plan(&self, permission: Permission, now: i64) -> Changes {
        let ids: Vec<_> = self.device.iter().map(|r| r.id.clone()).collect();
        reminders::plan(&self.store, permission, &ids, now).unwrap()
    }

    /// Applique la différence, comme le client. Les rappels passés sont partis.
    fn sync(&mut self, now: i64) -> Changes {
        self.device.retain(|r| r.at_utc > now);
        let changes = self.plan(Permission::Granted, now);
        self.device.retain(|r| !changes.cancel.contains(&r.id));
        self.device.extend(changes.schedule.clone());
        self.device.sort_by_key(|r| (r.at_utc, r.kind));
        let mut ids: Vec<_> = self.device.iter().map(|r| &r.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), self.device.len(), "doublon");
        // Appliquée une fois, il ne reste rien à faire.
        assert_eq!(self.plan(Permission::Granted, now), Changes::default());
        changes
    }

    /// Instants en attente d'un type.
    fn times(&self, kind: Kind) -> Vec<i64> {
        let of_kind = self.device.iter().filter(|r| r.kind == kind);
        of_kind.map(|r| r.at_utc).collect()
    }

    fn chapter(&self, title: &str) -> ChapterId {
        let details = ChapterDetails::new(title);
        courses::create_chapter(&self.store, &self.owner, &self.subject, details)
            .unwrap()
            .id
    }

    /// Un cours du chapitre, dont le J0 est prévu dans `days` jours.
    fn course(&self, chapter: &ChapterId, days: i64) -> CycleId {
        let details = CourseDetails::new(day(days));
        let course = courses::create_course(&self.store, &self.owner, chapter, details).unwrap();
        let target = Target::Course(course.id);
        courses::open_cycle(&self.store, &self.owner, &target, day(days))
            .unwrap()
            .id
    }

    fn run(&self, cycle: &CycleId, days: i64) {
        self.scored(cycle, days, 80);
    }

    fn scored(&self, cycle: &CycleId, days: i64, percent: i64) {
        let version = courses::cycle(&self.store, &self.owner, cycle)
            .unwrap()
            .version;
        let score = Score::new(percent).unwrap();
        engine::complete_step(&self.store, &self.owner, cycle, version, on(days), score).unwrap();
    }

    fn due(&self, cycle: &CycleId) -> Option<i64> {
        let cycle = courses::cycle(&self.store, &self.owner, cycle).unwrap();
        cycle.due.map(|due| (due - day(0)).num_days())
    }

    /// Réussit chaque palier à sa date, jusqu'au J fini. Rend le dernier jour.
    fn finish(&self, cycle: &CycleId) -> i64 {
        let mut last = 0;
        while let Some(due) = self.due(cycle) {
            self.scored(cycle, due, 100);
            last = due;
        }
        last
    }

    /// Réactive un J fini au jour `days` et rend le cycle d'entretien.
    fn reactivate(&self, finished: &CycleId, days: i64) -> CycleId {
        let request = archives::prepare_reactivation(&self.store, &self.owner, finished).unwrap();
        maintenance::reactivate(&self.store, &self.owner, &request, on(days))
            .unwrap()
            .id
    }

    fn exam(&self, chapters: &[&ChapterId], days: i64) -> Exam {
        let chapters = chapters.iter().map(|c| (*c).clone()).collect();
        let details = ExamDetails::new(self.subject.clone(), chapters, ExamKind::Test, day(days));
        exams::create(&self.store, &self.owner, details).unwrap()
    }

    fn correct(&self, exam: &Exam, change: impl FnOnce(&mut ExamDetails)) -> Exam {
        let mut details = exam.details.clone();
        change(&mut details);
        exams::update(&self.store, &self.owner, &exam.id, exam.version, details).unwrap()
    }
}

/// Critère : aucune notification désactivée.
#[test]
fn nothing_is_scheduled_until_the_student_enables_it() {
    let mut desk = Desk::new("reminder-off");
    let chapter = desk.chapter("Chapitre");
    desk.course(&chapter, 0);
    desk.exam(&[&chapter], 5);
    let settings = reminders::settings(&desk.store, &desk.owner).unwrap();
    assert_eq!(settings, Settings::default());
    assert!(!settings.any_enabled());
    for permission in [
        Permission::NeverAsked,
        Permission::Granted,
        Permission::Denied,
    ] {
        assert_eq!(desk.plan(permission, on(0)), Changes::default());
    }

    // Chaque type s'active et se coupe seul.
    for kind in [Kind::DueReviews, Kind::Exams] {
        desk.enable(kind);
        desk.sync(on(0));
        assert!(desk.device.iter().all(|r| r.kind == kind));
        assert!(!desk.device.is_empty());
        desk.set(kind, false, "17:00");
        desk.sync(on(0));
        assert_eq!(desk.device, []);
    }
}

#[test]
fn permission_is_asked_at_first_use_and_a_refusal_blocks_nothing_else() {
    let mut desk = Desk::new("reminder-permission");
    let cycle = desk.course(&desk.chapter("Chapitre"), 0);
    desk.enable(Kind::DueReviews);

    let first = desk.plan(Permission::NeverAsked, on(0));
    assert!(first.ask_permission);
    assert_eq!((first.cancel, first.schedule), (vec![], vec![]));
    desk.sync(on(0));
    assert!(!desk.device.is_empty());

    let refused = desk.plan(Permission::Denied, on(0));
    assert!(!refused.ask_permission);
    assert_eq!(refused.schedule, []);
    assert_eq!(refused.cancel.len(), desk.device.len());
    // Le refus ne touche ni au réglage ni au parcours.
    assert!(
        reminders::settings(&desk.store, &desk.owner)
            .unwrap()
            .due_reviews
            .enabled
    );
    desk.set(Kind::Exams, true, "08:00");
    desk.run(&cycle, 0);
}

/// Critère : aucun rappel après réalisation.
#[test]
fn a_done_review_is_no_longer_reminded() {
    let mut desk = Desk::new("reminder-done");
    let cycle = desk.course(&desk.chapter("Chapitre"), 0);
    desk.enable(Kind::DueReviews);
    desk.sync(on(0));
    // En retard, il reste rappelé chaque jour de l'horizon.
    let fortnight: Vec<_> = (0..14).map(evening).collect();
    assert_eq!(desk.times(Kind::DueReviews), fortnight);

    desk.run(&cycle, 0);
    let changes = desk.sync(on(0));
    assert_eq!(
        changes.cancel,
        [Reminder::new(Kind::DueReviews, evening(0)).id]
    );
    assert_eq!(changes.schedule, []);
    // J1 : demain et les jours suivants tant qu'il n'est pas fait.
    assert_eq!(desk.times(Kind::DueReviews), fortnight[1..]);
    desk.run(&cycle, 1);
    desk.sync(on(1));
    let next = courses::cycle(&desk.store, &desk.owner, &cycle)
        .unwrap()
        .due
        .unwrap();
    let next = (next - day(0)).num_days();
    assert!(next > 2);
    assert_eq!(desk.times(Kind::DueReviews)[0], evening(next));
}

/// Un J d'entretien (#45) se rappelle comme un autre, plus après sa fin.
#[test]
fn a_maintenance_review_is_reminded_until_finished() {
    let mut desk = Desk::new("reminder-maintenance");
    let finished = desk.course(&desk.chapter("Chapitre"), 0);
    desk.enable(Kind::DueReviews);
    let end = desk.finish(&finished);
    desk.sync(on(end));
    assert_eq!(desk.device, []);

    let start = end + 30;
    let id = desk.reactivate(&finished, start);
    desk.sync(on(start));
    assert_eq!(desk.times(Kind::DueReviews)[0], paris_evening(start));

    // La sauvegarde rend la même file sur un autre appareil.
    let other = TempDb::new("reminder-maintenance-restored");
    let file = other.path().with_file_name("profil.memora");
    backup::export(
        &desk.store,
        &desk.owner,
        on(start),
        Pictures::Included,
        &file,
    )
    .unwrap();
    let restored = Store::open(other.path()).unwrap();
    let mut file = backup::open::<StoreError>(&file).unwrap();
    backup::restore(&restored, &mut file, OnDuplicate::Refuse).unwrap();
    let plan = reminders::plan(&restored, Permission::Granted, &[], on(start)).unwrap();
    assert_eq!(plan.schedule, desk.device);

    let end = desk.finish(&id);
    desk.sync(on(end));
    assert_eq!(desk.device, []);
}

/// Un entretien arrêté pour repartir en apprentissage (#45) ne rappelle plus rien.
#[test]
fn a_stopped_maintenance_is_no_longer_reminded() {
    let mut desk = Desk::new("reminder-relearning");
    let finished = desk.course(&desk.chapter("Chapitre"), 0);
    let start = desk.finish(&finished) + 30;
    let id = desk.reactivate(&finished, start);
    for (days, percent) in [(start, 0), (start + 1, 40), (start + 2, 40)] {
        desk.scored(&id, days, percent);
    }
    desk.enable(Kind::DueReviews);
    let now = start + 3;
    desk.sync(on(now));
    assert_eq!(desk.times(Kind::DueReviews)[0], paris_evening(now));

    let offer = maintenance::relearning(&desk.store, &desk.owner, &id)
        .unwrap()
        .unwrap();
    let new = maintenance::relearn(&desk.store, &desk.owner, &offer, on(now)).unwrap();
    desk.run(&new.id, now);
    desk.sync(on(now));
    // Seul le nouveau cycle compte : plus rien avant son J1.
    let next = desk.due(&new.id).unwrap();
    assert!(next > now);
    assert_eq!(desk.times(Kind::DueReviews)[0], paris_evening(next));
}

/// Critère : un report annule le rappel précédent.
#[test]
fn a_moved_review_cancels_the_earlier_reminders() {
    let mut desk = Desk::new("reminder-moved");
    let cycle = desk.course(&desk.chapter("Chapitre"), 2);
    desk.enable(Kind::DueReviews);
    desk.sync(on(0));
    assert_eq!(desk.times(Kind::DueReviews)[0], evening(2));

    let preview = reschedule::preview(&desk.store, &desk.owner, &cycle, day(5), on(0)).unwrap();
    reschedule::confirm(&desk.store, &desk.owner, &preview, true, on(0)).unwrap();
    let changes = desk.sync(on(0));
    let cancelled = [2, 3, 4].map(|d| Reminder::new(Kind::DueReviews, evening(d)).id);
    assert_eq!(changes.cancel, cancelled);
    assert_eq!(changes.schedule, []);
    assert_eq!(desk.times(Kind::DueReviews)[0], evening(5));
}

#[test]
fn a_postponed_cancelled_or_marked_exam_drops_its_reminder() {
    let mut desk = Desk::new("reminder-exam");
    let chapter = desk.chapter("Chapitre");
    let exam = desk.exam(&[&chapter], 10);
    desk.enable(Kind::Exams);
    desk.sync(on(0));
    assert_eq!(desk.times(Kind::Exams), [evening(9)]);

    let exam = desk.correct(&exam, |d| d.date = day(12));
    let changes = desk.sync(on(0));
    assert_eq!(changes.cancel, [Reminder::new(Kind::Exams, evening(9)).id]);
    assert_eq!(desk.times(Kind::Exams), [evening(11)]);

    let exam = desk.correct(&exam, |d| d.state = ExamState::Cancelled);
    desk.sync(on(0));
    assert_eq!(desk.device, []);

    let exam = desk.correct(&exam, |d| d.state = ExamState::Planned);
    desk.sync(on(0));
    assert_eq!(desk.times(Kind::Exams), [evening(11)]);
    desk.correct(&exam, |d| d.outcome = Some(Received::Absent));
    desk.sync(on(0));
    assert_eq!(desk.device, []);
}

/// T15 : aucun rappel de préparation après le contrôle.
#[test]
fn preparations_are_reminded_until_done_and_never_after_the_exam() {
    let mut desk = Desk::new("reminder-preparation");
    let chapter = desk.chapter("Chapitre");
    let exam = desk.exam(&[&chapter], 10);
    let proposal = preparations::preview(&desk.store, &desk.owner, &exam.id, on(4)).unwrap();
    preparations::accept(&desk.store, &desk.owner, &proposal, on(4)).unwrap();
    let saved = preparations::for_exam(&desk.store, &desk.owner, &exam.id).unwrap();
    let [preparation] = &saved[..] else {
        panic!("une préparation attendue : {saved:?}");
    };
    let planned = (preparation.date - day(0)).num_days();
    desk.enable(Kind::Exams);

    desk.sync(on(4));
    // Du jour prévu à la veille, qui est aussi celle du contrôle.
    let expected: Vec<_> = (planned..10).map(evening).collect();
    assert_eq!(desk.times(Kind::Exams), expected);
    preparations::complete(&desk.store, &desk.owner, &preparation.id, on(4)).unwrap();
    desk.sync(on(4));
    assert_eq!(desk.times(Kind::Exams), [evening(9)]);
    desk.sync(on(10));
    assert_eq!(desk.device, []);
}

#[test]
fn a_reorganisation_is_reminded_until_it_is_accepted() {
    let mut desk = Desk::new("reminder-reorganisation");
    for n in 0..3 {
        desk.course(&desk.chapter(&format!("Chapitre {n}")), 0);
    }
    desk.enable(Kind::Reorganisation);
    desk.sync(on(0));
    assert_eq!(desk.device, [], "aucune surcharge");

    let mut limits = Capacity::default();
    limits.set_weekly(Weekday::Mon, Some(Limit::new(1)));
    let version = capacity::settings(&desk.store, &desk.owner)
        .unwrap()
        .version;
    capacity::save(&desk.store, &desk.owner, version, &limits).unwrap();
    desk.sync(on(0));
    assert_eq!(desk.times(Kind::Reorganisation), [evening(0)]);

    let proposal = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
    redistribution::accept(&desk.store, &desk.owner, &proposal, on(0)).unwrap();
    let changes = desk.sync(on(0));
    assert_eq!(changes.cancel.len(), 1);
    assert_eq!(desk.device, []);

    // Désactivé, une surcharge présente ne rappelle rien.
    for n in 3..6 {
        desk.course(&desk.chapter(&format!("Chapitre {n}")), 7);
    }
    desk.sync(on(7));
    assert_eq!(desk.times(Kind::Reorganisation), [evening(7)]);
    desk.set(Kind::Reorganisation, false, "17:00");
    desk.sync(on(7));
    assert_eq!(desk.device, []);
}

#[test]
fn passing_days_only_extend_the_queue() {
    let mut desk = Desk::new("reminder-days");
    desk.course(&desk.chapter("Chapitre"), 0);
    desk.enable(Kind::DueReviews);
    desk.sync(on(0));

    let changes = desk.sync(on(3));
    assert_eq!(changes.cancel, [""; 0]);
    let added: Vec<_> = changes.schedule.iter().map(|r| r.at_utc).collect();
    assert_eq!(added, [14, 15, 16].map(evening));
    // Après l'heure, le rappel du jour n'est pas reprogrammé.
    desk.sync(evening(3) + 60);
    assert_eq!(desk.times(Kind::DueReviews)[0], evening(4));
    // Une longue absence repart d'une file complète.
    desk.sync(on(60));
    assert_eq!(desk.times(Kind::DueReviews).len(), 14);
}

#[test]
fn a_new_hour_or_time_zone_replaces_the_queue() {
    let mut desk = Desk::new("reminder-zone");
    desk.course(&desk.chapter("Chapitre"), 0);
    desk.enable(Kind::DueReviews);
    desk.sync(on(0));

    desk.set(Kind::DueReviews, true, "18:00");
    let changes = desk.sync(on(0));
    assert_eq!((changes.cancel.len(), changes.schedule.len()), (14, 14));

    let profile = profiles::Profiles::load(&desk.store, &desk.owner)
        .unwrap()
        .unwrap();
    let details = ProfileDetails {
        time_zone: "Indian/Reunion".parse().unwrap(),
        ..profile.details
    };
    profiles::update(&desk.store, &desk.owner, profile.version, details).unwrap();
    let changes = desk.sync(on(0));
    assert_eq!(changes.cancel.len(), 14);
    // 18 h à La Réunion, soit 14 h UTC.
    let times: Vec<_> = (0..14).map(|d| on(d) + 2 * 3_600).collect();
    assert_eq!(desk.times(Kind::DueReviews), times);
}

/// Une heure ou un fuseau changé après l'envoi ne rappelle pas deux fois le jour même.
#[test]
fn a_sent_reminder_is_not_repeated_the_same_day() {
    let mut desk = Desk::new("reminder-sent");
    let cycle = desk.course(&desk.chapter("Chapitre"), 0);
    desk.enable(Kind::DueReviews);
    desk.sync(on(0));
    let sent = Reminder::new(Kind::DueReviews, evening(0)).id;
    let after = evening(0) + 1_800;

    // En attente de livraison, il n'est pas annulé tant que le J reste à faire.
    let waiting = desk.plan(Permission::Granted, after);
    assert_eq!(waiting.cancel, [""; 0]);

    desk.set(Kind::DueReviews, true, "18:00");
    let ids: Vec<_> = desk.device.iter().map(|r| r.id.clone()).collect();
    let changes = reminders::plan(&desk.store, Permission::Granted, &ids, after).unwrap();
    assert_eq!(changes.schedule[0].at_utc, evening(1) + 3_600);
    assert!(changes.cancel.contains(&sent));

    // Le J fait avant la livraison l'annule.
    desk.set(Kind::DueReviews, true, "17:00");
    desk.run(&cycle, 0);
    assert_eq!(desk.plan(Permission::Granted, after).cancel, [sent]);
}

/// Le rappel écarté du jour même ne fait pas perdre celui du lendemain.
#[test]
fn a_reorganisation_sent_today_is_reminded_again_tomorrow() {
    let mut desk = Desk::new("reminder-reorganisation-sent");
    for n in 0..3 {
        desk.course(&desk.chapter(&format!("Chapitre {n}")), 0);
    }
    let mut limits = Capacity::default();
    limits.set_weekly(Weekday::Mon, Some(Limit::new(1)));
    limits.set_weekly(Weekday::Tue, Some(Limit::new(1)));
    let version = capacity::settings(&desk.store, &desk.owner)
        .unwrap()
        .version;
    capacity::save(&desk.store, &desk.owner, version, &limits).unwrap();
    desk.enable(Kind::Reorganisation);
    desk.sync(on(0));
    assert_eq!(desk.times(Kind::Reorganisation), [evening(0)]);

    desk.set(Kind::Reorganisation, true, "18:00");
    let sent = [desk.device[0].id.clone()];
    let after = evening(0) + 1_800;
    let changes = reminders::plan(&desk.store, Permission::Granted, &sent, after).unwrap();
    let tomorrow = Reminder::new(Kind::Reorganisation, evening(1) + 3_600);
    assert_eq!(changes.schedule, [tomorrow]);
}

/// Passages à l'heure d'été et d'hiver : un rappel par jour, à la même heure locale.
#[test]
fn a_time_change_loses_and_repeats_no_day() {
    for (start, first_hour, then_hour) in [("2027-03-26", 16, 15), ("2027-10-29", 15, 16)] {
        let mut desk = Desk::new("reminder-dst");
        desk.course(&desk.chapter("Chapitre"), 0);
        desk.enable(Kind::DueReviews);
        let start: NaiveDate = start.parse().unwrap();
        let midnight = start.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        desk.sync(midnight + 8 * 3_600);
        let times = desk.times(Kind::DueReviews);
        assert_eq!(times.len(), 14);
        for (at, instant) in (0..).zip(&times) {
            // Le changement a lieu le surlendemain.
            let hour = if at < 2 { first_hour } else { then_hour };
            assert_eq!(*instant, midnight + at * DAY + hour * 3_600, "jour {at}");
        }
        // Le jour du changement, rien n'est à reprendre.
        let changes = desk.sync(midnight + 2 * DAY + 8 * 3_600);
        assert_eq!(changes.cancel, [""; 0]);
        assert_eq!(changes.schedule.len(), 2);
    }
}

#[test]
fn profiles_share_one_queue_and_nothing_scholar_is_shown() {
    let mut desk = Desk::new("reminder-profiles");
    desk.course(&desk.chapter("Chapitre secret"), 0);
    desk.enable(Kind::DueReviews);
    let (other, subject) = profile(&desk.store, "Autre élève");
    let details = ChapterDetails::new("Chapitre");
    let chapter = courses::create_chapter(&desk.store, &other, &subject, details).unwrap();
    let details = CourseDetails::new(day(0));
    let course = courses::create_course(&desk.store, &other, &chapter.id, details).unwrap();
    courses::open_cycle(&desk.store, &other, &Target::Course(course.id), day(0)).unwrap();
    let setting = reminders::settings(&desk.store, &desk.owner)
        .unwrap()
        .due_reviews;
    reminders::set(&desk.store, &other, Kind::DueReviews, setting).unwrap();

    // Même heure : un seul texte, qui ne dit pas de qui il s'agit.
    desk.sync(on(0));
    assert_eq!(desk.device.len(), 14);
    for reminder in &desk.device {
        let expected = format!("memora.rappel.reviews.{}", reminder.at_utc);
        assert_eq!(reminder.id, expected);
    }
    for kind in Kind::ALL {
        let message = kind.message();
        for secret in ["secret", "Matière", "élève", "Chapitre"] {
            assert!(!message.contains(secret), "{message}");
        }
    }

    // Couper l'un laisse les rappels de l'autre.
    desk.set(Kind::DueReviews, false, "17:00");
    assert_eq!(desk.sync(on(0)), Changes::default());

    let unknown = ProfileId::new("inconnu");
    assert_eq!(
        reminders::settings(&desk.store, &unknown),
        Err(Error::NotFound)
    );
    assert_eq!(
        reminders::set(&desk.store, &unknown, Kind::Exams, setting),
        Err(Error::NotFound)
    );
}
