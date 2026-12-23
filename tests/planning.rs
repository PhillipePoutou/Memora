//! Planning et graphique (MJ-PLAN-002). Données fictives seulement.
mod common;

use chrono::NaiveDate;
use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, CourseDetails, NotionDetails},
        cycle::{CycleId, Target},
        engine::{Reason, Score},
        planning::{Day, Mark, View},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails},
    },
    storage::{Store, StoreError},
    usecases::{Error, courses, engine, planning, profiles, review, subjects},
};

/// Midi UTC, le 21 décembre 2026, un lundi.
const J0: i64 = 1_797_854_400;

fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

struct Lesson {
    owner: ProfileId,
    course: Target,
    cycle: CycleId,
}

/// Un profil avec un cours du 21 décembre et son J0 à cette date.
fn lesson(store: &Store, name: &str) -> Lesson {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Sixieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let maths = SubjectDetails::new("Maths", PALETTE[0]);
    let subject = subjects::create(store, &owner, maths).unwrap().id;
    let chapter = ChapterDetails::new("Fractions");
    let chapter = courses::create_chapter(store, &owner, &subject, chapter).unwrap();
    let mut details = CourseDetails::new(date("2026-12-21"));
    details.title = Some("Titre secret".into());
    let course = courses::create_course(store, &owner, &chapter.id, details).unwrap();
    let notion = NotionDetails::new("Notion secrète");
    courses::add_notion(store, &owner, &course.id, notion).unwrap();
    let course = Target::Course(course.id);
    let cycle = courses::open_cycle(store, &owner, &course, date("2026-12-21")).unwrap();
    Lesson {
        owner,
        course,
        cycle: cycle.id,
    }
}

impl Lesson {
    /// Valide la révision attendue le jour `days`.
    fn step(&self, store: &Store, days: i64, percent: i64) {
        let version = courses::cycle(store, &self.owner, &self.cycle)
            .unwrap()
            .version;
        let (owner, id) = (&self.owner, &self.cycle);
        engine::complete_step(store, owner, id, version, on(days), score(percent)).unwrap();
    }

    fn view(&self, store: &Store, view: View, day: &str, today: i64) -> Vec<Day> {
        planning::view(store, &self.owner, view, date(day), on(today)).unwrap()
    }

    fn text(&self, store: &Store, today: i64) -> String {
        planning::curve(store, &self.owner, &self.cycle, on(today))
            .unwrap()
            .to_string()
    }
}

/// (date, palier, repère) des J d'une vue.
fn entries(days: &[Day]) -> Vec<(String, u16, Mark)> {
    days.iter()
        .flat_map(|day| {
            day.entries
                .iter()
                .map(|e| (day.date.to_string(), e.step.day(), e.mark))
        })
        .collect()
}

#[test]
fn an_entered_score_is_found_again_after_reopening() {
    let db = TempDb::new("reopen");
    let l = {
        let store = Store::open(db.path()).unwrap();
        let l = lesson(&store, "A");
        l.step(&store, 0, 0);
        l.step(&store, 1, 73);
        l
    };
    let store = Store::open(db.path()).unwrap();

    let curve = planning::curve(&store, &l.owner, &l.cycle, on(1)).unwrap();
    let points: Vec<_> = curve
        .points
        .iter()
        .map(|p| {
            let a = p.attempt;
            (
                a.date.to_string(),
                a.step.day(),
                a.score.percent(),
                a.step.threshold().percent(),
                p.reason,
            )
        })
        .collect();
    assert_eq!(
        points,
        [
            ("2026-12-21".into(), 0, 0, 0, Reason::Learned),
            ("2026-12-22".into(), 1, 73, 50, Reason::Passed),
        ]
    );
    assert_eq!(curve.card.course_date, Some(date("2026-12-21")));
    assert_eq!(curve.card.target, l.course);
    let day = l.view(&store, View::Day, "2026-12-22", 1);
    assert_eq!(
        entries(&day),
        [("2026-12-22".into(), 1, Mark::Done { score: score(73) })]
    );
}

#[test]
fn a_zero_simulation_shows_the_catch_up_and_writes_nothing() {
    let db = TempDb::new("simulate");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    l.step(&store, 0, 100);
    l.step(&store, 1, 60);
    let cycle = courses::cycle(&store, &l.owner, &l.cycle).unwrap();
    let curve = planning::curve(&store, &l.owner, &l.cycle, on(3)).unwrap();
    let saved = std::fs::read(db.path()).unwrap();

    let simulation = planning::simulate(&store, &l.owner, &l.cycle, None, score(0), on(3)).unwrap();
    let transition = simulation.transition;
    assert_eq!(transition.reason, Reason::Forgotten);
    assert_eq!(transition.attempt.date, date("2026-12-24"));
    let next = transition.next.unwrap();
    assert_eq!((next.step.day(), next.lost.unwrap().day()), (1, 3));
    assert_eq!(next.due, date("2026-12-25"));
    // Reprise quotidienne jusqu'au palier perdu, puis les intervalles normaux.
    let projected: Vec<_> = simulation
        .projection
        .iter()
        .take(2)
        .map(|p| (p.date.to_string(), p.step.day()))
        .collect();
    assert_eq!(
        projected,
        [("2026-12-26".into(), 3), ("2026-12-30".into(), 7)]
    );
    let text = simulation.to_string();
    assert!(
        text.starts_with("Simulation, rien n’est enregistré : "),
        "{text}"
    );
    assert!(text.contains("rattrapage depuis J1"), "{text}");

    drop(store);
    assert!(std::fs::read(db.path()).unwrap() == saved, "base modifiée");
    let store = Store::open(db.path()).unwrap();
    assert_eq!(courses::cycle(&store, &l.owner, &l.cycle), Ok(cycle));
    assert_eq!(
        planning::curve(&store, &l.owner, &l.cycle, on(3)),
        Ok(curve)
    );

    // Le même calcul que la validation.
    l.step(&store, 3, 0);
    let attempts = engine::attempts(&store, &l.owner, &l.cycle).unwrap();
    assert_eq!(attempts.last(), Some(&transition.attempt));
    let cycle = courses::cycle(&store, &l.owner, &l.cycle).unwrap();
    assert_eq!((cycle.step, cycle.due), (next.step, Some(next.due)));
}

#[test]
fn a_simulation_refuses_what_validation_refuses() {
    let db = TempDb::new("refused");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    l.step(&store, 0, 100);
    let run =
        |date, today| planning::simulate(&store, &l.owner, &l.cycle, date, score(80), on(today));
    assert_eq!(
        run(Some(date("2026-12-21")), 0),
        Err(Error::Invalid(Invalid::EarlyReview))
    );
    // La validation date la séance du jour : jamais dans le passé.
    assert_eq!(
        run(Some(date("2026-12-22")), 4),
        Err(Error::Invalid(Invalid::PastDate))
    );
    assert_eq!(
        Invalid::PastDate.to_string(),
        "la date choisie est déjà passée"
    );
    assert!(run(Some(date("2026-12-25")), 4).is_ok());
    // La suite sortirait du calendrier.
    assert_eq!(
        run(Some(date("9999-12-31")), 0),
        Err(Error::Invalid(Invalid::Date))
    );
    // Elle en sort plus loin : la projection s'arrête avant.
    let last = run(Some(date("9999-12-29")), 0).unwrap();
    assert!(last.projection.is_empty());
    // Avant l'échéance, sans date : supposé fait à l'échéance.
    let simulated = run(None, 0).unwrap();
    assert_eq!(simulated.transition.attempt.date, date("2026-12-22"));
    let late = date("+10000-01-01");
    assert_eq!(run(Some(late), 0), Err(Error::Invalid(Invalid::Date)));

    // Au seuil : les intervalles restent nominaux.
    for (days, percent) in [
        (1, 50),
        (3, 60),
        (7, 70),
        (15, 80),
        (30, 90),
        (60, 95),
        (100, 100),
    ] {
        if days == 100 {
            let last = planning::simulate(&store, &l.owner, &l.cycle, None, score(100), on(100));
            let last = last.unwrap().to_string();
            assert!(last.contains("Simulation : J terminé."), "{last}");
        }
        l.step(&store, days, percent);
    }
    // Les séances d'un cycle archivé restent au planning.
    let month = l.view(&store, View::Month, "2027-03-31", 100);
    assert_eq!(
        entries(&month),
        [("2027-03-31".into(), 100, Mark::Done { score: score(100) })]
    );
    assert_eq!(run(None, 100), Err(Error::Invalid(Invalid::FinishedCycle)));
    let curve = planning::curve(&store, &l.owner, &l.cycle, on(100)).unwrap();
    assert_eq!((curve.next, curve.projection.len()), (None, 0));
    assert_eq!(curve.points.last().unwrap().reason, Reason::Finished);
    assert!(curve.to_string().contains("Prévue : aucune, J terminé."));
}

#[test]
fn missing_values_stay_missing_and_projections_are_named() {
    let db = TempDb::new("text");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");

    let curve = planning::curve(&store, &l.owner, &l.cycle, on(0)).unwrap();
    assert!(curve.points.is_empty());
    let text = curve.to_string();
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("Courbe : Maths, Fractions, cours du 21/12/2026.")
    );
    assert_eq!(
        lines.next(),
        Some("Historique : aucune séance enregistrée.")
    );
    assert_eq!(
        lines.next(),
        Some("Prévue : le 21/12/2026, J0, seuil 0 %, pas encore faite.")
    );
    assert_eq!(
        lines.next(),
        Some("Projection : le 22/12/2026, J1, seuil 50 %, pas encore faite.")
    );
    assert!(lines.all(|line| line.starts_with("Projection : ")));
    assert!(!text.contains("score"), "{text}");
    assert!(!text.contains("secr"), "{text}");

    l.step(&store, 0, 40);
    let text = l.text(&store, 0);
    assert!(
        text.contains("Historique : le 21/12/2026, J0, score 40 %, seuil 0 %,"),
        "{text}"
    );
    let scored: Vec<_> = text.lines().filter(|l| l.contains("score")).collect();
    assert_eq!(scored.len(), 1, "{text}");
}

#[test]
fn a_late_review_is_shown_today_and_projected_from_today() {
    let db = TempDb::new("late");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");

    let month = l.view(&store, View::Month, "2026-12-01", 4);
    assert_eq!(month.len(), 31);
    let late = Mark::Late {
        due: date("2026-12-21"),
        days: 4,
        recovering: false,
    };
    assert_eq!(entries(&month), [("2026-12-25".into(), 0, late)]);
    assert!(entries(&l.view(&store, View::Day, "2026-12-21", 4)).is_empty());

    let curve = planning::curve(&store, &l.owner, &l.cycle, on(4)).unwrap();
    assert_eq!(curve.next.unwrap().due, date("2026-12-21"));
    assert_eq!(curve.late_days, 4);
    let text = curve.to_string();
    assert!(text.contains("Prévue : en retard de 4 j,"), "{text}");
    assert_eq!(curve.projection[0].date, date("2026-12-26"));
    // Une séance en retard ne change pas le numéro du J.
    l.step(&store, 4, 100);
    let curve = planning::curve(&store, &l.owner, &l.cycle, on(4)).unwrap();
    assert_eq!(curve.points[0].attempt.step.day(), 0);
    assert_eq!(curve.next.unwrap().due, date("2026-12-26"));
}

#[test]
fn day_week_and_month_views_agree() {
    let db = TempDb::new("views");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let chapter = {
        let course = match &l.course {
            Target::Course(id) => courses::course(&store, &l.owner, id).unwrap(),
            _ => unreachable!(),
        };
        Target::Chapter(course.chapter_id)
    };
    courses::open_cycle(&store, &l.owner, &chapter, date("2026-12-27")).unwrap();
    l.step(&store, 0, 100);
    l.step(&store, 1, 0);

    let month = l.view(&store, View::Month, "2026-12-15", 2);
    for week in ["2026-12-21", "2026-12-28"] {
        let week = l.view(&store, View::Week, week, 2);
        assert_eq!(week.len(), 7);
        for day in week {
            let alone = l.view(&store, View::Day, &day.date.to_string(), 2);
            assert_eq!(alone, std::slice::from_ref(&day));
            if let Some(of_month) = month.iter().find(|d| d.date == day.date) {
                assert_eq!(*of_month, day);
            }
        }
    }
    let recovering = Mark::Planned { recovering: true };
    assert_eq!(
        entries(&month),
        [
            ("2026-12-21".into(), 0, Mark::Done { score: score(100) }),
            ("2026-12-22".into(), 1, Mark::Done { score: score(0) }),
            ("2026-12-23".into(), 1, recovering),
            ("2026-12-27".into(), 0, Mark::Planned { recovering: false }),
        ]
    );
    let chapter_entry = &month[26].entries[0];
    assert_eq!(chapter_entry.card.course_date, None);
    assert_eq!(chapter_entry.card.target, chapter);
}

#[test]
fn a_session_score_and_reason_match_the_curve() {
    let db = TempDb::new("session");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let mut finished = Vec::new();
    for (days, percent) in [(0, 0), (1, 60), (3, 0), (4, 20), (5, 100), (6, 0), (7, 100)] {
        let session = review::open(&store, &l.owner, &l.cycle, on(days)).unwrap();
        let id = &session.review.id;
        let ready = review::confirm_score(&store, &l.owner, id, score(percent)).unwrap();
        let done = review::finish(&store, &l.owner, id, ready.version, &session.key, on(days));
        let done = done.unwrap();
        finished.push((done.attempt, done.reason));
    }
    let curve = planning::curve(&store, &l.owner, &l.cycle, on(7)).unwrap();
    let points: Vec<_> = curve.points.iter().map(|p| (p.attempt, p.reason)).collect();
    assert_eq!(points, finished);
}

#[test]
fn a_notion_cycle_never_shows_its_name() {
    let db = TempDb::new("notion");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let course = match &l.course {
        Target::Course(id) => id,
        _ => unreachable!(),
    };
    let notion = courses::notions(&store, &l.owner, course)
        .unwrap()
        .remove(0);
    let target = Target::Notion(notion.id);
    let start = date("2026-12-21");
    let id = courses::open_cycle(&store, &l.owner, &target, start)
        .unwrap()
        .id;

    let curve = planning::curve(&store, &l.owner, &id, on(0)).unwrap();
    assert_eq!(curve.card.course_date, Some(start));
    let shown = format!("{curve:?}{:?}", l.view(&store, View::Day, "2026-12-21", 0));
    assert!(!shown.contains("secr"), "{shown}");
}

#[test]
fn another_profile_sees_nothing() {
    let db = TempDb::new("isolation");
    let store = Store::open(db.path()).unwrap();
    let a = lesson(&store, "A");
    let b = lesson(&store, "B");
    a.step(&store, 0, 80);

    let day = b.view(&store, View::Day, "2026-12-21", 0);
    assert_eq!(entries(&day).len(), 1);
    assert_eq!(day[0].entries[0].card.cycle_id, b.cycle);
    let not_found = Some(Error::<StoreError>::NotFound);
    let curve = planning::curve(&store, &b.owner, &a.cycle, on(0));
    assert_eq!(curve.err(), not_found);
    let simulation = planning::simulate(&store, &b.owner, &a.cycle, None, score(0), on(0));
    assert_eq!(simulation.err(), not_found);
    let forged = ProfileId::new("inconnu");
    let view = planning::view(&store, &forged, View::Month, date("2026-12-21"), on(0));
    assert_eq!(view.err(), not_found);
}

#[test]
fn upcoming_reviews_leave_out_today_late_ones_and_other_profiles() {
    let store = Store::open(":memory:").unwrap();
    let (a, b) = (lesson(&store, "A"), lesson(&store, "B"));
    let upcoming = |l: &Lesson, today| planning::upcoming(&store, &l.owner, on(today)).unwrap();
    // J0 prévu le jour même, puis en retard.
    assert_eq!(entries(&upcoming(&a, 0)), []);
    assert_eq!(entries(&upcoming(&a, 1)), []);

    // Un cours plus lointain, saisi avant que le premier n'avance.
    let Target::Course(course) = &a.course else {
        unreachable!()
    };
    let chapter = courses::course(&store, &a.owner, course)
        .unwrap()
        .chapter_id;
    let far = CourseDetails::new(date("2027-06-01"));
    let far = courses::create_course(&store, &a.owner, &chapter, far).unwrap();
    let target = Target::Course(far.id);
    courses::open_cycle(&store, &a.owner, &target, date("2027-06-01")).unwrap();
    a.step(&store, 0, 40);
    let planned = Mark::Planned { recovering: false };
    assert_eq!(
        entries(&upcoming(&a, 0)),
        [
            ("2026-12-22".into(), 1, planned),
            ("2027-06-01".into(), 0, planned),
        ]
    );
    assert_eq!(entries(&upcoming(&b, 0)), []);

    // Un zéro sur J1 : reprise le lendemain, annoncée comme telle.
    a.step(&store, 1, 0);
    let recovering = Mark::Planned { recovering: true };
    let next = entries(&upcoming(&a, 1));
    assert_eq!(next[0], ("2026-12-23".into(), 1, recovering));
}
