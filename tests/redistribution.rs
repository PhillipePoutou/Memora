//! Redistribution sur surcharge (MJ-ALGO-003). Données fictives seulement.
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
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        redistribution::{Blocker, Cause, HORIZON_DAYS, Origin, Proposal},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{
        Error, capacity, courses, engine, exams, group, history, priority, profiles,
        redistribution::{self, Outcome},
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

    /// Un cours du chapitre, à savoir pour `deadline`, dont le J0 est prévu dans
    /// `days` jours.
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

    /// `count` J ordinaires prévus dans `days` jours, chacun dans son chapitre.
    fn plain(&self, count: usize, days: i64) -> Vec<CycleId> {
        let existing = courses::chapters(&self.store, &self.owner, &self.subject).unwrap();
        let first = existing.len();
        (first..first + count)
            .map(|n| self.course(&self.chapter(&format!("Chapitre {n}")), "Cours", days, None))
            .collect()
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

    fn preview(&self, days: i64) -> Proposal {
        redistribution::preview(&self.store, &self.owner, on(days)).unwrap()
    }

    fn accept(&self, proposal: &Proposal, days: i64) -> Outcome {
        redistribution::accept(&self.store, &self.owner, proposal, on(days)).unwrap()
    }

    fn due(&self, cycle: &CycleId) -> NaiveDate {
        let cycle = courses::cycle(&self.store, &self.owner, cycle).unwrap();
        cycle.due.unwrap()
    }

    fn run(&self, cycle: &CycleId, days: i64, percent: i64) {
        let version = courses::cycle(&self.store, &self.owner, cycle)
            .unwrap()
            .version;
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
                 UNION ALL SELECT cycle_id || ' ' || from_day || ' ' || to_day FROM review_moves
                 UNION ALL SELECT id || ' ' || version FROM reviews
                 UNION ALL SELECT id FROM cycle_results ORDER BY 1",
            )
            .unwrap();
        let rows = statement.query_map([], |r| r.get(0)).unwrap();
        rows.map(|row| row.unwrap()).collect()
    }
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
    let subject = SubjectDetails::new("Maths", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    (owner, subject)
}

fn before(proposal: &Proposal) -> Vec<usize> {
    proposal.days.iter().map(|d| d.before).collect()
}

fn after(proposal: &Proposal) -> Vec<usize> {
    proposal.days.iter().map(|d| d.after).collect()
}

fn moved(proposal: &Proposal) -> Vec<&CycleId> {
    let moves = proposal.moves.iter();
    moves.map(|m| &m.item.card.cycle_id).collect()
}

fn blockers(proposal: &Proposal) -> Vec<Blocker> {
    let choices = proposal.conflicts.iter().flat_map(|c| &c.choices);
    choices.map(|c| c.blocker).collect()
}

/// T07. Les jours sans plafond n'attirent pas les J : les plus proches suffisent.
#[test]
fn ten_three_four_becomes_six_five_six_and_keeps_the_urgent_ones() {
    let desk = Desk::new("redistribution-t07");
    let tested = desk.chapter("Contrôle");
    // Prévus après les autres : seule leur priorité les retient.
    let exam = desk.course(&tested, "Cours", 0, None);
    desk.exam(&tested, 4);
    let retry = desk.plain(1, -2).remove(0);
    desk.run(&retry, -2, 100);
    desk.run(&retry, -1, 10);
    let late = desk.plain(1, -1).remove(0);
    desk.plain(7, 0);
    desk.plain(3, 1);
    desk.plain(4, 2);
    desk.limits(&[6, 6, 6]);

    let untouched = desk.written();
    let proposal = desk.preview(0);
    assert_eq!(before(&proposal)[..4], [10, 3, 4, 0]);
    assert_eq!(after(&proposal)[..4], [6, 5, 6, 0]);
    assert_eq!(proposal.days.len(), HORIZON_DAYS);
    let room: Vec<_> = proposal.days[..4].iter().map(|d| d.room()).collect();
    assert_eq!(room, [Some(0), Some(1), Some(0), None]);
    assert!(proposal.conflicts.is_empty());
    assert_eq!(proposal.moves.len(), 4);
    for change in &proposal.moves {
        assert_eq!((change.item.due, change.from), (day(0), day(0)));
        assert!([day(1), day(2)].contains(&change.to));
        let cause = Cause::OverLimit {
            planned: 10,
            preparations: 0,
            limit: 6,
        };
        assert_eq!(change.cause, cause);
    }
    let text = proposal.moves[0].to_string();
    for part in ["Maths, Chapitre ", "J0 : du 21/12/2026 au ", "plafond de 6"] {
        assert!(text.contains(part), "{text}");
    }
    for urgent in [&exam, &retry, &late] {
        assert!(!moved(&proposal).contains(&urgent));
    }

    // Refus : la proposition est abandonnée.
    assert_eq!(desk.written(), untouched);
    assert_eq!(desk.preview(0), proposal);

    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    for change in &proposal.moves {
        let id = &change.item.card.cycle_id;
        assert_eq!(desk.due(id), change.to);
        let moves = redistribution::moves(&desk.store, &desk.owner, id).unwrap();
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].origin, Origin::Redistribution);
        assert_eq!((moves[0].from, moves[0].to), (day(0), change.to));
    }
    let settled = desk.preview(0);
    assert!(settled.is_empty());
    assert_eq!(before(&settled)[..3], [6, 5, 6]);
    // Accepter deux fois ne déplace rien de plus.
    let written = desk.written();
    assert_eq!(desk.accept(&proposal, 0), Outcome::Outdated(settled));
    assert_eq!(desk.written(), written);
}

/// T08.
#[test]
fn no_capacity_and_an_exam_tomorrow_is_a_conflict_without_any_move() {
    let desk = Desk::new("redistribution-t08");
    let chapter = desk.chapter("Contrôle");
    let exam = desk.course(&chapter, "Cours", 0, None);
    desk.exam(&chapter, 1);
    desk.plain(2, 0);
    desk.limits(&[0; 7]);
    let untouched = desk.written();

    let proposal = desk.preview(0);
    assert!(!proposal.is_empty());
    assert!(proposal.moves.is_empty());
    let [conflict] = &proposal.conflicts[..] else {
        panic!("{:?}", proposal.conflicts)
    };
    assert_eq!((conflict.date, conflict.excess), (day(0), 3));
    assert_eq!(conflict.limit, Limit::UNAVAILABLE);
    assert_eq!(conflict.choices[0].item.card.cycle_id, exam);
    assert_eq!(
        blockers(&proposal),
        [Blocker::Exam(day(1)), Blocker::NoRoom, Blocker::NoRoom]
    );
    assert!(conflict.choices.iter().all(|c| c.first_free.is_none()));
    let text = conflict.choices[0].to_string();
    assert!(text.contains("contrôle le 22/12/2026"), "{text}");
    // Même acceptée, elle n'écrit rien.
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    assert_eq!(desk.written(), untouched);
}

#[test]
fn what_finds_no_room_stays_visible_for_the_student_to_decide() {
    let desk = Desk::new("redistribution-full");
    let mut all = desk.plain(5, 0);
    all.extend(desk.plain(1, 1));
    desk.limits(&[2, 2, 0, 0, 0, 0, 0]);
    let proposal = desk.preview(0);
    // Lundi garde 2 J, mardi n'a qu'une place, et lundi prochain deux.
    assert_eq!(after(&proposal)[..8], [2, 2, 0, 0, 0, 0, 0, 2]);
    assert!(proposal.conflicts.is_empty());

    desk.plain(3, 0);
    let proposal = desk.preview(0);
    let conflict = &proposal.conflicts[0];
    assert_eq!((conflict.excess, conflict.choices.len()), (3, 5));
    assert!(blockers(&proposal).iter().all(|b| *b == Blocker::NoRoom));
    // Aucun J du lundi n'est oublié.
    assert_eq!(proposal.moves.len() + conflict.choices.len(), 8);
    // Accepter ce qui trouve une place laisse le reste en conflit.
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    let rest = desk.preview(0);
    assert!(rest.moves.is_empty());
    assert_eq!(rest.conflicts[0].excess, 3);
    assert_eq!(
        priority::due(&desk.store, &desk.owner, on(0))
            .unwrap()
            .items
            .len(),
        5
    );
}

#[test]
fn two_overloaded_days_share_the_same_free_places() {
    let desk = Desk::new("redistribution-two-days");
    desk.plain(8, 0);
    desk.plain(8, 1);
    desk.limits(&[6, 6, 3, 0, 0, 0, 0]);
    let proposal = desk.preview(0);
    // Mercredi reçoit les deux J du lundi. Il n'a plus la place de ceux du mardi.
    assert_eq!(after(&proposal)[..8], [6, 6, 2, 0, 0, 0, 0, 2]);
    assert!(proposal.conflicts.is_empty());
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    assert!(desk.preview(0).is_empty());

    // La place que prend mardi n'est plus une piste pour le conflit du lundi.
    let desk = Desk::new("redistribution-two-days-hint");
    let tested = desk.chapter("Contrôle");
    desk.course(&tested, "Somme", 0, None);
    desk.course(&tested, "Produit", 0, None);
    desk.exam(&tested, 5);
    desk.limits(&[1, 1, 1, 0, 0, 0, 0]);
    let hints = |proposal: &Proposal| {
        let choices = proposal.conflicts[0].choices.iter();
        choices.map(|c| c.first_free).collect::<Vec<_>>()
    };
    desk.plain(1, 1);
    assert_eq!(hints(&desk.preview(0)), [Some(day(2)); 2]);
    desk.plain(1, 1);
    let proposal = desk.preview(0);
    assert_eq!(after(&proposal)[..3], [2, 1, 1]);
    assert_eq!(hints(&proposal), [None; 2]);
}

#[test]
fn an_unset_day_has_no_limit_and_zero_is_a_real_one() {
    let desk = Desk::new("redistribution-unset");
    desk.plain(12, 0);
    assert!(desk.preview(0).is_empty());
    // Lundi à zéro : tout part au mardi, jamais réglé.
    desk.limits(&[0]);
    let proposal = desk.preview(0);
    assert_eq!(after(&proposal)[..3], [0, 12, 0]);
    assert!(proposal.moves.iter().all(|m| m.cause == Cause::Unavailable));
    // Une date indisponible n'est jamais une destination.
    let mut settings = capacity::settings(&desk.store, &desk.owner).unwrap();
    settings.capacity.add_leave(day(1), day(1)).unwrap();
    capacity::save(
        &desk.store,
        &desk.owner,
        settings.version,
        &settings.capacity,
    )
    .unwrap();
    assert_eq!(after(&desk.preview(0))[..3], [0, 0, 12]);
}

#[test]
fn any_change_of_load_invalidates_and_recalculates_without_writing() {
    type Change = fn(&Desk);
    let changes: [(&str, Change); 5] = [
        ("un J de plus", |desk| {
            desk.plain(1, 1);
        }),
        ("un J terminé", |desk| {
            let cycle = desk.preview(0).cycles[0].0.clone();
            desk.run(&cycle, 0, 100);
        }),
        ("un plafond", |desk| desk.limits(&[2, 1])),
        ("un contrôle", |desk| {
            let chapter = desk.preview(0).moves[0].item.chapter.clone();
            desk.exam(&chapter, 5);
        }),
        ("un score confirmé", |desk| {
            let cycle = desk.preview(0).moves[0].item.card.cycle_id.clone();
            start(desk, &cycle);
        }),
    ];
    for (what, change) in changes {
        let desk = Desk::new("redistribution-stale");
        desk.plain(4, 0);
        desk.limits(&[2, 3]);
        let shown = desk.preview(0);
        assert_eq!(shown.moves.len(), 2);
        change(&desk);
        let written = desk.written();
        let fresh = desk.preview(0);
        assert_ne!(fresh, shown, "{what}");
        assert_eq!(desk.accept(&shown, 0), Outcome::Outdated(fresh), "{what}");
        assert_eq!(desk.written(), written, "{what}");
    }
    // Le lendemain, la proposition de la veille ne vaut plus.
    let desk = Desk::new("redistribution-tomorrow");
    desk.plain(4, 0);
    desk.limits(&[2, 3]);
    let shown = desk.preview(0);
    let fresh = desk.preview(1);
    assert_eq!(desk.accept(&shown, 1), Outcome::Outdated(fresh));
}

/// Ouvre la séance d'un J et confirme son score.
fn start(desk: &Desk, cycle: &CycleId) {
    let session = review::open(&desk.store, &desk.owner, cycle, on(0)).unwrap();
    let score = Score::new(50).unwrap();
    review::confirm_score(&desk.store, &desk.owner, &session.review.id, score).unwrap();
}

#[test]
fn protected_reviews_never_move_and_get_a_free_day_as_a_hint() {
    let desk = Desk::new("redistribution-protected");
    let tested = desk.chapter("Contrôle");
    let exam = desk.course(&tested, "Cours", 0, None);
    desk.exam(&tested, 3);
    let soon = desk.chapter("Contrôle proche");
    let sooner = desk.course(&soon, "Cours", 0, None);
    desk.exam(&soon, 2);
    let retry = desk.plain(1, -2).remove(0);
    desk.run(&retry, -2, 100);
    desk.run(&retry, -1, 10);
    let started = desk.plain(1, 0).remove(0);
    start(&desk, &started);
    let manual = desk.plain(1, -3).remove(0);
    // Ce qu'écrira le déplacement volontaire (#18).
    desk.sql(&format!(
        "INSERT INTO review_moves(profile_id, cycle_id, cycle_version, origin, from_day, to_day)
         SELECT profile_id, id, version, 'manual', due_day, '2026-12-21' FROM cycles
         WHERE id = '{0}';
         UPDATE cycles SET due_day = '2026-12-21', version = version + 1 WHERE id = '{0}'",
        manual.as_str()
    ));
    let plain = desk.plain(1, 0).remove(0);
    // Mardi est plein : la première place est mercredi.
    desk.limits(&[0, 0, 9]);

    let proposal = desk.preview(0);
    assert_eq!(moved(&proposal), [&plain]);
    let conflict = &proposal.conflicts[0];
    assert_eq!(conflict.excess, 5);
    let choice = |id: &CycleId| {
        let found = conflict.choices.iter();
        let choice = found.clone().find(|c| c.item.card.cycle_id == *id).unwrap();
        (choice.blocker, choice.first_free)
    };
    let wednesday = Some(day(2));
    assert_eq!(choice(&exam), (Blocker::Exam(day(3)), wednesday));
    // Son contrôle a lieu mercredi : ce jour serait trop tard.
    assert_eq!(choice(&sooner), (Blocker::Exam(day(2)), None));
    assert_eq!(choice(&retry), (Blocker::Retry, wednesday));
    assert_eq!(choice(&started), (Blocker::Started, wednesday));
    assert_eq!(choice(&manual), (Blocker::Manual, wednesday));

    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    for id in [&exam, &sooner, &retry, &started, &manual] {
        assert_eq!(desk.due(id), day(0));
    }
    // Une fois sa séance faite, un J choisi redevient ordinaire.
    desk.run(&manual, 0, 100);
    desk.limits(&[9, 0, 9]);
    assert_eq!(moved(&desk.preview(0)), [&manual]);
}

/// L'échéance d'un cours ne protège pas son J, mais n'est jamais franchie. Le J le
/// plus contraint prend la place la plus proche.
#[test]
fn a_move_stays_before_the_deadline_and_serves_the_tightest_first() {
    let desk = Desk::new("redistribution-deadline");
    let chapter = desk.chapter("Échéances");
    let tight = desk.course(&chapter, "Mardi", 0, Some(2));
    let same_day = desk.course(&chapter, "Aujourd'hui", 0, Some(0));
    let passed = desk.course(&chapter, "Passée", 0, Some(-5));
    let free = desk.course(&chapter, "Libre", 0, None);
    desk.limits(&[0, 1, 1, 1, 0, 0, 0]);
    let proposal = desk.preview(0);
    let to = |id: &CycleId| {
        let found = proposal.moves.iter().find(|m| m.item.card.cycle_id == *id);
        found.map(|m| m.to)
    };
    assert_eq!(to(&tight), Some(day(1)));
    let mut others = [to(&passed), to(&free)];
    others.sort();
    assert_eq!(others, [Some(day(2)), Some(day(3))]);
    assert_eq!(to(&same_day), None);
    assert_eq!(blockers(&proposal), [Blocker::NoRoom]);
}

/// La mesure part du jour examiné : un contrôle passé d'ici là ne compte plus, un
/// contrôle proche de ce jour protège.
#[test]
fn a_later_day_is_measured_at_its_own_date() {
    let desk = Desk::new("redistribution-later");
    let near = desk.chapter("Ensuite");
    let protected = desk.course(&near, "Cours", 5, None);
    desk.exam(&near, 15);
    let past = desk.chapter("Avant");
    let movable = desk.course(&past, "Cours", 5, None);
    desk.exam(&past, 3);
    // Samedi à un seul J ; lundi prochain hors de la période examinée.
    desk.limits(&[9, 9, 9, 9, 9, 1, 9]);
    desk.plain(10, 7);
    let proposal = desk.preview(0);
    assert_eq!(moved(&proposal), [&movable]);
    assert_eq!(
        (proposal.moves[0].from, proposal.moves[0].to),
        (day(5), day(6))
    );
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    assert_eq!(desk.due(&protected), day(5));
}

#[test]
fn a_moved_review_leaves_its_bubble_and_drives_the_cycle_from_its_real_date() {
    let desk = Desk::new("redistribution-bubble");
    let chapter = desk.chapter("Fractions");
    let first = desk.course(&chapter, "Somme", -1, None);
    let second = desk.course(&chapter, "Produit", -1, None);
    for id in [&first, &second] {
        desk.run(id, -1, 100);
    }
    desk.limits(&[1]);
    // Une séance ouverte sans score ne retient pas son J.
    let opened = group::open(&desk.store, &desk.owner, &chapter, on(0)).unwrap();
    assert_eq!(opened.cycles(), 2);
    let proposal = desk.preview(0);
    let gone = moved(&proposal)[0].clone();
    let kept = if gone == first { second } else { first };
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);

    let bubble = |days| {
        let groups = group::due(&desk.store, &desk.owner, on(days))
            .unwrap()
            .groups;
        let ids = groups.iter().flat_map(|g| &g.items);
        ids.map(|i| i.card.cycle_id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(bubble(0), std::slice::from_ref(&kept));
    // Trop tôt pour le J reporté, et sa séance d'avant ne s'écrit plus.
    assert!(review::open(&desk.store, &desk.owner, &gone, on(0)).is_err());
    let stale = opened.sections.iter().find(|s| s.review.cycle_id == gone);
    let score = Score::new(80).unwrap();
    let id = &stale.unwrap().review.id;
    assert_eq!(
        review::confirm_score(&desk.store, &desk.owner, id, score),
        Err(Error::Conflict)
    );
    // Non fait, l'autre le rejoint le lendemain : une bulle, deux J.
    assert_eq!(bubble(1).len(), 2);

    // J1 fait mardi au lieu de lundi, donc J3 jeudi et non mercredi.
    let session = review::open(&desk.store, &desk.owner, &gone, on(1)).unwrap();
    let scored = Score::new(50).unwrap();
    let scored =
        review::confirm_score(&desk.store, &desk.owner, &session.review.id, scored).unwrap();
    review::finish(
        &desk.store,
        &desk.owner,
        &scored.id,
        scored.version,
        &session.key,
        on(1),
    )
    .unwrap();
    assert_eq!(desk.due(&gone), day(3));
    // Un report accepté n'est pas un oubli.
    let read = history::read(&desk.store, &desk.owner, &desk.subject, None).unwrap();
    let last = read.entries.iter().rfind(|e| e.cycle == gone).unwrap();
    assert_eq!((last.due, last.days_late()), (Some(day(1)), Some(0)));
}

/// Un J reporté garde son tour : il n'est pas repoussé jour après jour.
#[test]
fn a_moved_review_keeps_its_place_in_the_ranking() {
    let desk = Desk::new("redistribution-turn");
    desk.plain(2, 0);
    desk.limits(&[1, 2, 9]);
    let proposal = desk.preview(0);
    let waited = moved(&proposal)[0].clone();
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
    let done = desk.preview(0).cycles;
    let done = done.iter().find(|(id, _)| *id != waited).unwrap();
    desk.run(&done.0, 0, 100);
    let rival = desk.plain(2, 1);
    desk.limits(&[1, 1, 9]);

    let items = priority::due(&desk.store, &desk.owner, on(1))
        .unwrap()
        .items;
    assert_eq!(items[0].card.cycle_id, waited);
    assert_eq!((items[0].initial, items[0].due), (day(0), day(1)));
    assert_eq!(items[0].measures.days_late, 0);
    let text = items[0].to_string();
    assert!(text.contains("Prévu le 21/12/2026, déplacé au 22/12/2026."));
    let next = desk.preview(1);
    assert!(!moved(&next).contains(&&waited));
    assert!(rival.iter().any(|id| moved(&next).contains(&id)));
}

#[test]
fn a_failure_in_the_middle_moves_nothing() {
    let desk = Desk::new("redistribution-atomic");
    desk.plain(4, 0);
    desk.limits(&[1]);
    let proposal = desk.preview(0);
    assert_eq!(proposal.moves.len(), 3);
    desk.sql(
        "CREATE TRIGGER panne BEFORE INSERT ON review_moves
         WHEN (SELECT count(*) FROM review_moves) = 2
         BEGIN SELECT RAISE(ABORT, 'panne'); END",
    );
    let untouched = desk.written();
    let refused = redistribution::accept(&desk.store, &desk.owner, &proposal, on(0));
    assert!(matches!(refused, Err(Error::Storage(_))));
    assert_eq!(desk.written(), untouched);
    desk.sql("DROP TRIGGER panne");
    assert_eq!(desk.accept(&proposal, 0), Outcome::Applied);
}

#[test]
fn profiles_do_not_see_each_other() {
    let desk = Desk::new("redistribution-owner");
    let mine = desk.plain(3, 0).remove(0);
    desk.limits(&[1]);
    let proposal = desk.preview(0);
    let (other, _) = profile(&desk.store, "B");
    let theirs = redistribution::preview(&desk.store, &other, on(0)).unwrap();
    assert!(theirs.is_empty() && theirs.cycles.is_empty());
    let untouched = desk.written();
    assert_eq!(
        redistribution::accept(&desk.store, &other, &proposal, on(0)),
        Ok(Outcome::Outdated(theirs))
    );
    assert_eq!(desk.written(), untouched);
    assert_eq!(
        redistribution::moves(&desk.store, &other, &mine),
        Err(Error::NotFound)
    );
    let nobody = ProfileId::new("inconnu");
    assert_eq!(
        redistribution::preview(&desk.store, &nobody, on(0)),
        Err(Error::NotFound)
    );
}
