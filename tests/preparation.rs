//! Préparations ciblées avant un contrôle (MJ-EXAM-002). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        capacity::{Capacity, Limit, NaiveDate, TaskKind, Weekday},
        course::{ChapterDetails, ChapterId, CourseDetails, NotionDetails},
        cycle::{CycleId, Target},
        engine::Score,
        exam::{Exam, ExamDetails, ExamKind, ExamState, Outcome as Received},
        history::Ratio,
        planning::{Day, View},
        preferences::Preferences,
        preparation::{ChapterPlan, Preparation, PreparationId, Proposal},
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        redistribution::Cause,
        reschedule::Conflict,
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{
        Error, capacity, courses,
        engine::{self, Engine},
        exams, history, planning,
        preparations::{self, Outcome},
        priority, profiles, redistribution, reschedule, subjects,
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

    /// Un cours du chapitre, dont le J0 est prévu dans `days` jours.
    fn course(&self, chapter: &ChapterId, days: i64) -> CycleId {
        let details = CourseDetails::new(day(days));
        let course = courses::create_course(&self.store, &self.owner, chapter, details).unwrap();
        let target = Target::Course(course.id);
        courses::open_cycle(&self.store, &self.owner, &target, day(days))
            .unwrap()
            .id
    }

    /// `count` J sans rapport avec un contrôle, dans `days` jours.
    fn plain(&self, count: usize, days: i64) {
        for n in 0..count {
            self.course(&self.chapter(&format!("Autre {days} {n}")), days);
        }
    }

    fn difficult(&self, chapter: &ChapterId) {
        let details = CourseDetails::new(day(-30));
        let course = courses::create_course(&self.store, &self.owner, chapter, details).unwrap();
        let details = NotionDetails {
            difficult: true,
            ..NotionDetails::new("Notion")
        };
        courses::add_notion(&self.store, &self.owner, &course.id, details).unwrap();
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

    fn preview(&self, exam: &Exam, days: i64) -> Proposal {
        preparations::preview(&self.store, &self.owner, &exam.id, on(days)).unwrap()
    }

    fn accept(&self, exam: &Exam, days: i64) -> Vec<Preparation> {
        let proposal = self.preview(exam, days);
        match preparations::accept(&self.store, &self.owner, &proposal, on(days)).unwrap() {
            Outcome::Applied(saved) => saved,
            Outcome::Outdated(other) => panic!("proposition changée : {other:?}"),
        }
    }

    fn saved(&self, exam: &Exam) -> Vec<Preparation> {
        preparations::for_exam(&self.store, &self.owner, &exam.id).unwrap()
    }

    fn complete(&self, id: &PreparationId, days: i64) -> Result<Preparation, Invalid> {
        match preparations::complete(&self.store, &self.owner, id, on(days)) {
            Ok(done) => Ok(done),
            Err(Error::Invalid(cause)) => Err(cause),
            Err(other) => panic!("{other:?}"),
        }
    }

    fn run(&self, cycle: &CycleId, days: i64, percent: i64) {
        let version = courses::cycle(&self.store, &self.owner, cycle)
            .unwrap()
            .version;
        let score = Score::new(percent).unwrap();
        engine::complete_step(&self.store, &self.owner, cycle, version, on(days), score).unwrap();
    }

    /// Le jour `days`, vu le jour `today`.
    fn planned(&self, days: i64, today: i64) -> Day {
        let view = planning::view(&self.store, &self.owner, View::Day, day(days), on(today));
        view.unwrap().remove(0)
    }

    /// Préparations montrées de J0 à J30, vues le jour `today`.
    fn shown(&self, today: i64) -> Vec<NaiveDate> {
        (0..=30)
            .flat_map(|days| {
                let day = self.planned(days, today);
                vec![day.date; day.preparations.len()]
            })
            .collect()
    }

    /// Cours, cycles et résultats : rien de ce qu'une préparation peut changer.
    fn learning(&self) -> Vec<String> {
        let db = Connection::open(self.db.path()).unwrap();
        let mut statement = db
            .prepare(
                "SELECT id || ' ' || version || ' ' || step || ' ' || coalesce(due_day, '')
                 FROM cycles
                 UNION ALL SELECT id || ' ' || version FROM courses
                 UNION ALL SELECT id || ' ' || version FROM chapters
                 UNION ALL SELECT id || ' ' || version FROM notions
                 UNION ALL SELECT id || ' ' || version FROM reviews
                 UNION ALL SELECT cycle_id || ' ' || to_day FROM review_moves
                 UNION ALL SELECT cycle_id || ' ' || score FROM cycle_results ORDER BY 1",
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

fn days_of(plan: &ChapterPlan) -> Vec<NaiveDate> {
    plan.slots.iter().map(|slot| slot.date).collect()
}

fn dates(preparations: &[Preparation]) -> Vec<NaiveDate> {
    preparations.iter().map(|p| p.date).collect()
}

/// T15 : contrôle J10, préparation J9, prochain palier J15.
#[test]
fn a_preparation_on_day_9_leaves_the_j15_untouched() {
    let desk = Desk::new("prep-t15");
    let chapter = desk.chapter("Fractions");
    let cycle = desk.course(&chapter, 0);
    let exam = desk.exam(&[&chapter], 10);
    for (days, score) in [(0, 0), (1, 50), (3, 60), (7, 70)] {
        desk.run(&cycle, days, score);
    }
    let read = || courses::cycle(&desk.store, &desk.owner, &cycle).unwrap();
    assert_eq!((read().due, read().step.day()), (Some(day(15)), 15));
    let history = || history::read(&desk.store, &desk.owner, &desk.subject, None).unwrap();
    let (before, results) = (desk.learning(), history());

    let saved = desk.accept(&exam, 7);
    assert_eq!(dates(&saved), [day(9)]);
    assert_eq!(desk.shown(7), [day(9)]);
    let done = desk.complete(&saved[0].id, 9).unwrap();
    assert_eq!(done.done, Some(day(9)));

    // Ni palier, ni résultat, ni date : le cycle continue après le contrôle.
    assert_eq!(desk.learning(), before);
    assert_eq!(history(), results);
    let nine = desk.planned(9, 9);
    assert_eq!((nine.entries.len(), nine.preparations.len()), (0, 1));
    assert_eq!(desk.planned(15, 11).entries.len(), 1);
    assert!(desk.preview(&exam, 11).chapters.is_empty());
    desk.run(&cycle, 15, 80);
    assert_eq!(read().step.day(), 30);
}

/// T15 : seules les préparations du contrôle déplacé changent.
#[test]
fn a_new_date_recomputes_only_the_preparations_of_that_exam() {
    let desk = Desk::new("prep-date");
    let (a, b) = (desk.chapter("Fractions"), desk.chapter("Angles"));
    desk.course(&a, 0);
    let (first, other) = (desk.exam(&[&a], 10), desk.exam(&[&b], 12));
    let kept = desk.accept(&other, 0);
    assert_eq!(dates(&kept), [day(11)]);
    assert_eq!(dates(&desk.accept(&first, 0)), [day(9)]);
    let before = desk.learning();

    // Avancé : la préparation impossible part aussitôt, la nouvelle est proposée.
    let earlier = desk.correct(&first, |d| d.date = day(5));
    assert_eq!(desk.saved(&earlier), []);
    assert_eq!(desk.shown(0), [day(11)]);
    assert_eq!(dates(&desk.accept(&earlier, 0)), [day(4)]);

    // Un peu reculé : elle convient encore.
    let near = desk.correct(&earlier, |d| d.date = day(11));
    assert_eq!(dates(&desk.saved(&near)), [day(4)]);
    assert!(desk.preview(&near, 0).is_empty());

    // Très reculé : trop tôt, elle part. Rien n'est écrit avant l'accord.
    let later = desk.correct(&near, |d| d.date = day(20));
    assert_eq!(desk.saved(&later), []);
    let proposal = desk.preview(&later, 0);
    assert_eq!(days_of(&proposal.chapters[0]), [day(19)]);
    assert_eq!(dates(&desk.accept(&later, 0)), [day(19)]);

    // Un changement sans effet sur les jours ne touche à rien.
    let saved = desk.saved(&later);
    let named = desk.correct(&later, |d| d.teacher = Some("Enseignant".into()));
    assert_eq!(desk.saved(&named), saved);
    assert!(desk.preview(&named, 0).is_empty());

    assert_eq!(desk.saved(&other), kept);
    assert_eq!(desk.learning(), before);
}

#[test]
fn a_cancelled_or_deleted_exam_loses_its_preparations_and_no_course() {
    let desk = Desk::new("prep-cancel");
    let chapter = desk.chapter("Fractions");
    desk.course(&chapter, 0);
    desk.difficult(&chapter);
    let before = desk.learning();
    let exam = desk.exam(&[&chapter], 6);
    let saved = desk.accept(&exam, 0);
    assert_eq!(saved.len(), 2);
    desk.complete(&saved[0].id, 1).unwrap();
    let cancelled = desk.correct(&exam, |d| d.state = ExamState::Cancelled);
    assert_eq!(desk.saved(&cancelled), []);
    assert_eq!(desk.shown(1), []);
    let proposal = desk.preview(&cancelled, 1);
    assert!(proposal.is_empty() && proposal.chapters.is_empty());

    let exam = desk.exam(&[&chapter], 6);
    assert_eq!(desk.accept(&exam, 0).len(), 2);
    exams::delete(&desk.store, &desk.owner, &exam.id, exam.version).unwrap();
    assert_eq!(desk.shown(0), []);
    assert_eq!(desk.learning(), before);
}

#[test]
fn the_preparations_an_update_would_remove_are_told_without_writing() {
    let desk = Desk::new("effets");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 9);
    let accepted = desk.accept(&exam, 0);
    assert_eq!(accepted.len(), 1);
    let ask = |version, change: &dyn Fn(&mut ExamDetails)| {
        let mut details = exam.details.clone();
        change(&mut details);
        exams::removed_by_update(&desk.store, &desk.owner, &exam.id, version, details)
    };
    // Rien ne part : contrôle inchangé, ou seulement son type.
    assert_eq!(ask(exam.version, &|_| {}), Ok(vec![]));
    let quiz = ask(exam.version, &|d| d.kind = ExamKind::Quiz);
    assert_eq!(quiz, Ok(vec![]));
    let cancelled = ask(exam.version, &|d| d.state = ExamState::Cancelled);
    assert_eq!(cancelled, Ok(accepted.clone()));
    // Décalé d'un jour, il garde sa préparation.
    assert_eq!(ask(exam.version, &|d| d.date = day(10)), Ok(vec![]));
    let later = ask(exam.version, &|d| d.date = day(40));
    assert_eq!(later, Ok(accepted.clone()));
    // Ni le contrôle ni ses préparations n'ont changé.
    assert_eq!(
        exams::exam(&desk.store, &desk.owner, &exam.id),
        Ok(exam.clone())
    );
    let left = preparations::for_exam(&desk.store, &desk.owner, &exam.id);
    assert_eq!(left, Ok(accepted.clone()));
    assert_eq!(ask(exam.version + 1, &|_| {}), Err(Error::Conflict));
}

#[test]
fn difficulty_and_mastery_add_preparations_on_other_days() {
    let desk = Desk::new("prep-need");
    let easy = desk.chapter("Facile");
    let hard = desk.chapter("Difficile");
    let weak = desk.chapter("Fragile");
    desk.difficult(&hard);
    desk.difficult(&weak);
    let failed = desk.course(&weak, 0);
    desk.run(&failed, 0, 0);
    // J0 seul ne mesure rien.
    let exam = desk.exam(&[&easy, &hard, &weak], 10);
    let wanted = |days| -> Vec<_> {
        let plans = desk.preview(&exam, days).chapters;
        plans
            .iter()
            .map(|p| (p.title.clone(), p.slots.len()))
            .collect()
    };
    assert!(wanted(0).contains(&("Fragile".into(), 2)));
    desk.run(&failed, 1, 10);
    assert_eq!(
        wanted(1),
        [
            ("Fragile".into(), 3),
            ("Difficile".into(), 2),
            ("Facile".into(), 1)
        ]
    );
    let proposal = desk.preview(&exam, 1);
    let plan = &proposal.chapters[0];
    assert_eq!(plan.need.difficult, Ratio { count: 1, total: 1 });
    assert_eq!(plan.need.fragile, Ratio { count: 1, total: 1 });
    for plan in &proposal.chapters {
        let mut days = days_of(plan);
        assert!(days.iter().all(|d| (day(3)..day(10)).contains(d)));
        days.dedup();
        assert_eq!((days.len(), plan.missing), (plan.slots.len(), 0));
    }
    let text = plan.to_string();
    for part in ["3 préparation(s)", "1 notion(s)", "1 J sous son seuil"] {
        assert!(text.contains(part), "{text}");
    }

    // La réussite suivante retire le besoin, sans toucher aux séances faites.
    desk.run(&failed, 2, 90);
    assert_eq!(wanted(2)[0].1, 2);
}

/// Les J gardent leurs places, un plafond à zéro est une limite, un jour jamais réglé
/// n'en a pas.
#[test]
fn preparations_only_take_free_places() {
    let desk = Desk::new("prep-room");
    let chapters: Vec<_> = ["Un", "Deux", "Trois"].map(|t| desk.chapter(t)).into();
    let exam = desk.exam(&chapters.iter().collect::<Vec<_>>(), 4);
    desk.plain(2, 0);
    desk.plain(1, 1);
    desk.limits(&[2, 2, 0, 1]);
    let before = desk.learning();
    let proposal = desk.preview(&exam, 0);
    let mut placed: Vec<_> = proposal.chapters.iter().flat_map(days_of).collect();
    placed.sort();
    assert_eq!(placed, [day(1), day(3)]);
    let missing: usize = proposal.chapters.iter().map(|c| c.missing).sum();
    assert_eq!(missing, 1);
    let text: String = proposal.chapters.iter().map(|c| c.to_string()).collect();
    assert!(text.contains("Sans place avant le contrôle : 1."), "{text}");
    desk.accept(&exam, 0);
    assert_eq!(desk.learning(), before);

    // Tous les jours indisponibles : rien n'est écrit, tout est signalé.
    desk.limits(&[0; 7]);
    let proposal = desk.preview(&exam, 0);
    assert!(proposal.chapters.iter().all(|c| c.slots.is_empty()));
    assert_eq!(
        proposal.chapters.iter().map(|c| c.missing).sum::<usize>(),
        3
    );

    desk.limits(&[]);
    let proposal = desk.preview(&exam, 0);
    assert!(proposal.chapters.iter().all(|c| c.missing == 0));
}

#[test]
fn an_overlap_names_the_review_that_advances_the_cycle() {
    let desk = Desk::new("prep-overlap");
    let chapter = desk.chapter("Fractions");
    let cycle = desk.course(&chapter, 3);
    // Un J d'un autre chapitre le même jour n'est pas un chevauchement.
    desk.plain(1, 3);
    let exam = desk.exam(&[&chapter], 4);
    // Un autre jour est libre, même plus chargé : le chevauchement est évité.
    for days in 0..3 {
        desk.plain(3, days);
    }
    assert_eq!(days_of(&desk.preview(&exam, 0).chapters[0]), [day(2)]);

    let proposal = desk.preview(&exam, 3);
    let slot = &proposal.chapters[0].slots[0];
    assert_eq!(slot.date, day(3));
    let named: Vec<_> = slot.advancing.iter().map(|(c, _)| &c.cycle_id).collect();
    assert_eq!(named, [&cycle]);
    let text = slot.to_string();
    assert!(
        text.contains("Le J0 prévu ce jour fait seul avancer"),
        "{text}"
    );

    let saved = desk.accept(&exam, 3);
    let advancing = |day: &Day| -> Vec<_> {
        let entries = day.advancing(&day.preparations[0]);
        entries.map(|e| e.card.cycle_id.clone()).collect()
    };
    let today = desk.planned(3, 3);
    assert_eq!(today.entries.len(), 11);
    assert_eq!(advancing(&today), std::slice::from_ref(&cycle));
    let text = today.preparations[0].to_string();
    assert!(text.contains("Elle ne fait avancer aucun J."), "{text}");

    // La préparation faite, le J reste à faire. Lui seul avance le cycle.
    desk.complete(&saved[0].id, 3).unwrap();
    let due = priority::due(&desk.store, &desk.owner, on(3)).unwrap();
    assert!(due.items.iter().any(|i| i.card.cycle_id == cycle));
    desk.run(&cycle, 3, 50);
    assert_eq!(advancing(&desk.planned(3, 3)), [cycle]);
}

#[test]
fn nothing_is_written_before_an_agreement_on_current_data() {
    let desk = Desk::new("prep-accept");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 5);
    let proposal = desk.preview(&exam, 0);
    assert_eq!(desk.saved(&exam), []);
    let accept = |days| preparations::accept(&desk.store, &desk.owner, &proposal, on(days));

    // Un J est arrivé sur le jour choisi, puis le contrôle a changé.
    desk.plain(1, 4);
    let Ok(Outcome::Outdated(current)) = accept(0) else {
        panic!("la charge a changé");
    };
    assert_eq!(days_of(&current.chapters[0]), [day(3)]);
    assert_eq!(desk.saved(&exam), []);
    let exam = desk.correct(&exam, |d| d.kind = ExamKind::Oral);
    let stale = preparations::accept(&desk.store, &desk.owner, &current, on(0));
    assert!(matches!(stale, Ok(Outcome::Outdated(_))));

    // Accepter deux fois n'ajoute rien.
    let current = desk.preview(&exam, 0);
    let twice = || preparations::accept(&desk.store, &desk.owner, &current, on(0)).unwrap();
    assert!(matches!(twice(), Outcome::Applied(_)));
    let saved = desk.saved(&exam);
    assert!(matches!(twice(), Outcome::Outdated(next) if next.is_empty()));
    assert_eq!((desk.saved(&exam), saved.len()), (saved, 1));
}

#[test]
fn a_late_preparation_waits_until_the_exam_and_never_after() {
    let desk = Desk::new("prep-late");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 5);
    desk.limits(&[1, 1, 1, 1, 0]);
    let saved = desk.accept(&exam, 0);
    assert_eq!(dates(&saved), [day(3)]);
    let id = &saved[0].id;
    // Le jeudi manqué, elle attend le vendredi. Le plafond du jour la fait signaler.
    assert_eq!(desk.shown(4), [day(4)]);
    let redistribution = redistribution::preview(&desk.store, &desk.owner, on(4)).unwrap();
    assert_eq!(redistribution.conflicts[0].preparations, 1);
    assert!(redistribution.conflicts[0].choices.is_empty());
    for days in [5, 6, 30] {
        assert_eq!(desk.shown(days), []);
        assert_eq!(desk.complete(id, days), Err(Invalid::PastExam));
        let days = redistribution::preview(&desk.store, &desk.owner, on(days)).unwrap();
        assert!(days.days.iter().all(|d| d.before == 0));
    }
    let done = desk.complete(id, 4).unwrap();
    // Une seconde validation, même plus tard, ne change pas le jour.
    assert_eq!(desk.complete(id, 6), Ok(done));
    assert_eq!(desk.shown(30), [day(4)]);
}

#[test]
fn a_result_or_a_removed_chapter_drops_only_what_was_left_to_do() {
    let desk = Desk::new("prep-result");
    let (a, b) = (desk.chapter("Fractions"), desk.chapter("Angles"));
    let exam = desk.exam(&[&a, &b], 5);
    let saved = desk.accept(&exam, 0);
    assert_eq!(saved.len(), 2);
    let exam = desk.correct(&exam, |d| d.chapters = vec![a.clone()]);
    let left = desk.saved(&exam);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].chapter, a);

    desk.difficult(&a);
    let two = desk.accept(&exam, 0);
    assert_eq!(two.len(), 2);
    let done = desk.complete(&two[0].id, 0).unwrap();
    // Faite en avance : elle compte, rien n'est ajouté.
    let proposal = desk.preview(&exam, 0);
    assert!(proposal.is_empty());
    assert_eq!(
        (proposal.chapters[0].done, proposal.chapters[0].missing),
        (1, 0)
    );
    let graded = desk.correct(&exam, |d| d.outcome = Some(Received::NotGraded));
    assert_eq!(desk.saved(&graded), [done]);
    assert!(desk.preview(&graded, 0).chapters.is_empty());
}

#[test]
fn preparations_count_in_the_load_without_being_reviews() {
    let desk = Desk::new("prep-load");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 2);
    let saved = desk.accept(&exam, 0);
    assert_eq!(dates(&saved), [day(1)]);
    desk.plain(2, 1);
    desk.limits(&[5, 2, 5]);
    let redistribution = |days| redistribution::preview(&desk.store, &desk.owner, on(days));
    let proposal = redistribution(0).unwrap();
    let tuesday = proposal.days[1];
    assert_eq!(
        (tuesday.before, tuesday.after, tuesday.preparations),
        (3, 2, 1)
    );
    assert_eq!(proposal.moves.len(), 1);
    let cause = Cause::OverLimit {
        planned: 3,
        preparations: 1,
        limit: 2,
    };
    assert_eq!(proposal.moves[0].cause, cause);
    let text = proposal.moves[0].to_string();
    assert!(text.contains("2 J et 1 préparation(s) prévus"), "{text}");

    // La même place compte pour les autres contrôles et pour l'adaptation.
    let other = desk.exam(&[&desk.chapter("Angles")], 2);
    desk.limits(&[0, 3, 5]);
    let proposal = desk.preview(&other, 0);
    assert_eq!(
        (
            proposal.chapters[0].slots.len(),
            proposal.chapters[0].missing
        ),
        (0, 1)
    );
    desk.limits(&[0, 4, 5]);
    assert_eq!(days_of(&desk.preview(&other, 0).chapters[0]), [day(1)]);
    let open = desk.course(&chapter, 0);
    let context = desk.store.load_context(&desk.owner, &open, day(0));
    let load = context.unwrap().unwrap().load;
    let tasks = load.iter().flat_map(|l| &l.tasks);
    let kinds: Vec<_> = tasks
        .filter(|t| t.kind == TaskKind::Preparation)
        .map(|t| (t.id.as_str(), t.due))
        .collect();
    assert_eq!(kinds, [(saved[0].id.as_str(), day(1))]);

    // Un déplacement volontaire (#18) vers ce jour la compte et la nomme.
    desk.limits(&[5, 3, 5]);
    let moved = reschedule::preview(&desk.store, &desk.owner, &open, day(1), on(0)).unwrap();
    assert_eq!(moved.planned, 3);
    let conflict = Conflict::OverLimit {
        planned: 4,
        preparations: 1,
        limit: 3,
    };
    assert_eq!(moved.conflicts, [conflict]);
    let text = conflict.to_string();
    assert_eq!(text, "3 J et 1 préparation(s) prévus pour un plafond de 3");

    // Faite, elle rend sa place comme un J terminé.
    desk.complete(&saved[0].id, 0).unwrap();
    assert_eq!(redistribution(0).unwrap().days[1].before, 2);
}

/// Une préparation acceptée ne bouge que si son jour ne convient plus.
#[test]
fn an_accepted_day_is_kept_until_it_is_overloaded() {
    let desk = Desk::new("prep-keep");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 4);
    let saved = desk.accept(&exam, 0);
    assert_eq!(dates(&saved), [day(3)]);
    desk.plain(2, 3);
    let proposal = desk.preview(&exam, 0);
    assert!(proposal.is_empty());
    assert_eq!(
        proposal.chapters[0].slots[0].kept.as_ref(),
        Some(&saved[0].id)
    );
    desk.limits(&[5, 5, 5, 2]);
    let proposal = desk.preview(&exam, 0);
    assert_eq!(dates(&proposal.chapters[0].removed), [day(3)]);
    assert_eq!(days_of(&proposal.chapters[0]), [day(2)]);
}

#[test]
fn another_profile_reaches_no_preparation() {
    let desk = Desk::new("prep-owner");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 5);
    let proposal = desk.preview(&exam, 0);
    let saved = desk.accept(&exam, 0);
    let (store, now) = (&desk.store, on(0));
    let (b, _) = profile(store, "B");
    assert_eq!(
        preparations::preview(store, &b, &exam.id, now),
        Err(Error::NotFound)
    );
    assert_eq!(
        preparations::accept(store, &b, &proposal, now),
        Err(Error::NotFound)
    );
    assert_eq!(
        preparations::for_exam(store, &b, &exam.id),
        Err(Error::NotFound)
    );
    assert_eq!(
        preparations::complete(store, &b, &saved[0].id, now),
        Err(Error::NotFound)
    );
    let view = planning::view(store, &b, View::Month, day(0), now).unwrap();
    assert!(view.iter().all(|d| d.preparations.is_empty()));
    let load = redistribution::preview(store, &b, now).unwrap();
    assert!(load.days.iter().all(|d| d.before == 0));
    assert_eq!(desk.saved(&exam), saved);
}

/// La place où un J en surcharge peut aller ne revient pas à une préparation.
#[test]
fn a_place_needed_by_an_overloaded_day_is_left_to_its_reviews() {
    let desk = Desk::new("prep-reserved");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 2);
    desk.limits(&[1, 1, 0, 0, 0, 0, 0]);
    let saved = desk.accept(&exam, 0);
    assert_eq!(dates(&saved), [day(1)]);
    desk.plain(2, 0);
    desk.plain(1, 7);
    // Acceptée avant la surcharge, elle est proposée au retrait.
    let proposal = desk.preview(&exam, 0);
    assert_eq!(dates(&proposal.chapters[0].removed), [day(1)]);
    assert_eq!(proposal.chapters[0].missing, 1);
    assert_eq!(desk.accept(&exam, 0), []);
    let relief = redistribution::preview(&desk.store, &desk.owner, on(0)).unwrap();
    assert_eq!((relief.moves.len(), relief.conflicts.len()), (1, 0));
    assert_eq!(relief.moves[0].to, day(1));
}

#[test]
fn scarce_places_are_shared_between_chapters() {
    let desk = Desk::new("prep-share");
    let (easy, hard) = (desk.chapter("Facile"), desk.chapter("Difficile"));
    desk.difficult(&hard);
    let exam = desk.exam(&[&easy, &hard], 2);
    desk.limits(&[1, 1]);
    let proposal = desk.preview(&exam, 0);
    let slots: Vec<_> = proposal.chapters.iter().map(|c| c.slots.len()).collect();
    assert_eq!(slots, [1, 1]);
    assert_eq!(proposal.chapters[0].missing, 1);
}

#[test]
fn two_exams_never_prepare_the_same_chapter_twice_a_day() {
    let desk = Desk::new("prep-two");
    let chapter = desk.chapter("Fractions");
    let (first, second) = (desk.exam(&[&chapter], 2), desk.exam(&[&chapter], 2));
    desk.plain(3, 0);
    assert_eq!(dates(&desk.accept(&first, 0)), [day(1)]);
    assert_eq!(dates(&desk.accept(&second, 0)), [day(0)]);

    // Faite pour l'un, elle occupe encore ce jour pour l'autre.
    let done = desk.saved(&second).remove(0);
    desk.complete(&done.id, 0).unwrap();
    let third = desk.exam(&[&chapter], 1);
    assert_eq!(desk.preview(&third, 0).chapters[0].missing, 1);
}

/// Un chapitre qui laisse son jour évite encore ses propres J.
#[test]
fn an_exchange_still_avoids_an_overlap() {
    let desk = Desk::new("prep-swap");
    let (easy, hard) = (desk.chapter("Facile"), desk.chapter("Difficile"));
    desk.difficult(&hard);
    let failed = desk.course(&hard, -1);
    desk.run(&failed, -1, 0);
    desk.run(&failed, 0, 10);
    desk.course(&easy, 4);
    let exam = desk.exam(&[&easy, &hard], 5);
    desk.limits(&[0, 0, 2, 4, 4]);
    // Le J fragile est repris le 22, avant ces trois jours.
    let plans = desk.preview(&exam, 1).chapters;
    assert_eq!(days_of(&plans[0]), [day(2), day(3), day(4)]);
    assert_eq!((plans[1].slots.len(), plans[1].missing), (1, 0));
    assert!(plans[1].slots[0].advancing.is_empty());
}

/// Comparé à toutes les répartitions possibles de deux chapitres, dont un demande
/// deux préparations, sur trois jours.
#[test]
fn no_useful_place_is_left_when_places_are_scarce() {
    let desk = Desk::new("prep-exchange");
    let (easy, hard) = (desk.chapter("Facile"), desk.chapter("Difficile"));
    desk.difficult(&hard);
    let exam = desk.exam(&[&easy, &hard], 3);
    for code in 0..27_u32 {
        let limits = [code % 3, code / 3 % 3, code / 9];
        desk.limits(&limits);
        let used = |days: u32, d: usize| (days >> d) & 1;
        let best = (0..8_u32)
            .filter(|two| two.count_ones() <= 2)
            .flat_map(|two| [0, 1, 2, 4].map(|one: u32| (two, one)))
            .filter(|(two, one)| (0..3).all(|d| used(*two, d) + used(*one, d) <= limits[d]))
            .map(|(two, one)| (two.count_ones() + one.count_ones()) as usize)
            .max();
        let plans = desk.preview(&exam, 0).chapters;
        let placed: Vec<_> = plans.iter().flat_map(days_of).collect();
        let missing: usize = plans.iter().map(|p| p.missing).sum();
        assert_eq!(Some(placed.len()), best, "{limits:?}");
        assert_eq!(placed.len() + missing, 3, "{limits:?}");
        for plan in &plans {
            let mut days = days_of(plan);
            days.dedup();
            assert_eq!(days.len(), plan.slots.len(), "{limits:?}");
        }
        for (date, limit) in [day(0), day(1), day(2)].iter().zip(limits) {
            let count = placed.iter().filter(|placed| *placed == date).count();
            assert!(count <= limit as usize, "{limits:?}");
        }
    }
}

#[test]
fn a_postponed_exam_forgets_what_was_done_or_missed_too_early() {
    let desk = Desk::new("prep-postponed");
    let chapter = desk.chapter("Fractions");
    desk.difficult(&chapter);
    let exam = desk.exam(&[&chapter], 5);
    let saved = desk.accept(&exam, 0);
    assert_eq!(dates(&saved), [day(3), day(4)]);
    let done = desk.complete(&saved[0].id, 3).unwrap();
    // L'autre est manquée. Le contrôle, passé, est reporté.
    let exam = desk.correct(&exam, |d| d.date = day(30));
    let left = desk.saved(&exam);
    assert_eq!((left.len(), &left[0].id), (1, &done.id));
    assert_eq!(desk.shown(6), [day(3)]);
    let plan = desk.preview(&exam, 6).chapters.remove(0);
    assert_eq!((plan.done, plan.slots.len()), (0, 2));
}

#[test]
fn upcoming_days_show_preparations_after_today() {
    let desk = Desk::new("prep-upcoming");
    let chapter = desk.chapter("Fractions");
    let exam = desk.exam(&[&chapter], 5);
    desk.plain(1, 2);
    desk.accept(&exam, 0);
    let ahead = |days| -> Vec<_> {
        let found = planning::upcoming(&desk.store, &desk.owner, on(days)).unwrap();
        found
            .iter()
            .map(|d| (d.date, d.entries.len(), d.preparations.len()))
            .collect()
    };
    assert_eq!(ahead(0), [(day(2), 1, 0), (day(4), 0, 1)]);
    assert_eq!(ahead(4), []);
}
