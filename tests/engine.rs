//! Moteur des J (MJ-ALGO-001). Données fictives seulement.
//! Le module `pure` n'ouvre ni base, ni interface, ni connexion.
mod common;

use memora::domain::{
    capacity::NaiveDate,
    course::ChapterId,
    cycle::{Cycle, CycleId, CycleState, Target},
    engine::*,
    profile::Invalid,
};

const START: &str = "2026-12-21";

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

fn step(day: i64) -> Step {
    RuleVersion::V1.step(day).unwrap()
}

mod pure {
    use super::*;
    use memora::domain::capacity::{Capacity, Limit, Task, TaskKind};

    /// Cycle des règles 1, sans adaptation, qui vise le palier `at`, dû au jour réel `day`.
    fn cycle(at: i64, day: i64) -> Cycle {
        Cycle {
            id: CycleId::new("cycle"),
            target: Target::Chapter(ChapterId::new("chapitre")),
            start: date(START),
            state: CycleState::Active,
            step: step(at),
            lost: None,
            due: Some(real(day)),
            version: 1,
            created_utc: 0,
        }
    }

    /// Date du J chronologique `day`.
    fn real(day: i64) -> NaiveDate {
        date(START) + chrono::TimeDelta::days(day)
    }

    fn review(cycle: &Cycle, day: i64, percent: i64) -> Result<Transition, Invalid> {
        let neutral = &LearnerProfile::NEUTRAL;
        next_step(cycle, real(day), score(percent), neutral, &[])
    }

    /// Enchaîne des séances (jour réel, score). Rend pour chacune le jour réel de
    /// la suivante, son palier, son seuil et le palier perdu.
    fn play(mut cycle: Cycle, reviews: &[(i64, i64)]) -> Vec<(i64, u16, u8, Option<u16>)> {
        reviews
            .iter()
            .map(|&(day, percent)| {
                let next = review(&cycle, day, percent).unwrap().next.unwrap();
                (cycle.step, cycle.lost, cycle.due) = (next.step, next.lost, Some(next.due));
                (
                    cycle.days_since_start(next.due),
                    next.step.day(),
                    next.step.threshold().percent(),
                    next.lost.map(Step::day),
                )
            })
            .collect()
    }

    #[test]
    fn scores_outside_0_to_100_are_refused() {
        for percent in [i64::MIN, -1, 101, 256, 356, i64::MAX] {
            assert_eq!(Score::new(percent), Err(Invalid::RecallScore), "{percent}");
        }
        for percent in [0, 1, 99, 100] {
            assert_eq!(i64::from(score(percent).percent()), percent);
        }
    }

    #[test]
    fn t01_j0_leads_to_tomorrow_whatever_the_score() {
        for percent in [0, 1, 50, 100] {
            let done = review(&cycle(0, 0), 0, percent).unwrap();
            assert_eq!(done.reason, Reason::Learned);
            assert_eq!(play(cycle(0, 0), &[(0, percent)]), [(1, 1, 50, None)]);
        }
    }

    /// J0 fait en retard : demain part de la séance, le jour initial ne bouge pas.
    #[test]
    fn a_late_j0_still_leads_to_the_next_day() {
        assert_eq!(play(cycle(0, 0), &[(4, 0)]), [(5, 1, 50, None)]);
    }

    #[test]
    fn t02_j3_is_retried_daily_then_leaves_for_its_interval() {
        assert_eq!(
            play(cycle(3, 3), &[(3, 40), (4, 55), (5, 60)]),
            [(4, 3, 60, None), (5, 3, 60, None), (9, 7, 70, None)]
        );
    }

    #[test]
    fn t03_a_late_success_counts_from_the_real_day() {
        assert_eq!(play(cycle(3, 3), &[(6, 60)]), [(10, 7, 70, None)]);
    }

    #[test]
    fn t04_zero_at_j15_is_climbed_again_day_by_day() {
        assert_eq!(
            play(
                cycle(15, 15),
                &[(15, 0), (16, 55), (17, 65), (18, 70), (19, 80)]
            ),
            [
                (16, 1, 50, Some(15)),
                (17, 3, 60, Some(15)),
                (18, 7, 70, Some(15)),
                (19, 15, 80, Some(15)),
                // Palier reconquis : l'intervalle normal reprend.
                (34, 30, 90, None),
            ]
        );
        let lost = Cycle {
            lost: Some(step(15)),
            ..cycle(7, 18)
        };
        assert_eq!(review(&lost, 18, 70).unwrap().reason, Reason::Recovering);
    }

    #[test]
    fn a_failed_recovery_step_is_retried_without_losing_the_target() {
        assert_eq!(
            play(cycle(15, 15), &[(15, 0), (16, 49), (17, 50)]),
            [
                (16, 1, 50, Some(15)),
                (17, 1, 50, Some(15)),
                (18, 3, 60, Some(15)),
            ]
        );
    }

    #[test]
    fn a_second_zero_keeps_the_first_target() {
        assert_eq!(
            play(cycle(15, 15), &[(15, 0), (16, 50), (17, 0), (18, 0)]),
            [
                (16, 1, 50, Some(15)),
                (17, 3, 60, Some(15)),
                (18, 1, 50, Some(15)),
                (19, 1, 50, Some(15)),
            ]
        );
    }

    #[test]
    fn zero_at_j1_restarts_at_j1() {
        assert_eq!(
            play(cycle(1, 1), &[(1, 0), (2, 50)]),
            [(2, 1, 50, Some(1)), (4, 3, 60, None)]
        );
    }

    #[test]
    fn t05_j100_waits_for_its_threshold_then_finishes() {
        assert_eq!(
            play(cycle(100, 100), &[(100, 85), (101, 96)]),
            [(101, 100, 97, None), (102, 100, 97, None)]
        );
        // Le palier reste J100, même longtemps après le centième jour.
        assert_eq!(play(cycle(100, 100), &[(250, 85)]), [(251, 100, 97, None)]);
        let done = review(&cycle(100, 101), 101, 97).unwrap();
        assert_eq!((done.reason, done.next), (Reason::Finished, None));
    }

    #[test]
    fn j100_lost_at_zero_is_won_back_before_finishing() {
        let climb = [
            (100, 0),
            (101, 50),
            (102, 60),
            (103, 70),
            (104, 80),
            (105, 90),
            (106, 95),
        ];
        let last = *play(cycle(100, 100), &climb).last().unwrap();
        assert_eq!(last, (107, 100, 97, Some(100)));
        let regained = Cycle {
            lost: Some(step(100)),
            ..cycle(100, 107)
        };
        assert_eq!(review(&regained, 107, 97).unwrap().next, None);
    }

    /// Un point sous le seuil retente demain, le seuil exact valide.
    #[test]
    fn each_threshold_is_inclusive_and_no_step_is_skipped() {
        for (at, threshold, next, interval) in [
            (1, 50, 3, 2),
            (3, 60, 7, 4),
            (7, 70, 15, 8),
            (15, 80, 30, 15),
            (30, 90, 60, 30),
            (60, 95, 100, 40),
        ] {
            let planned = |percent| {
                let done = review(&cycle(at, at), at, percent).unwrap();
                let next = done.next.unwrap();
                (done.reason, i64::from(next.step.day()), next.due)
            };
            let retry = (Reason::BelowThreshold, at, real(at + 1));
            assert_eq!(planned(1), retry);
            assert_eq!(planned(threshold - 1), retry);
            let passed = (Reason::Passed, next, real(at + interval));
            assert_eq!(planned(threshold), passed);
            // Aucun bonus pour un excellent score.
            assert_eq!(planned(100), passed);
            assert_eq!(planned(0), (Reason::Forgotten, 1, real(at + 1)));
        }
    }

    #[test]
    fn early_and_finished_reviews_are_refused() {
        assert_eq!(review(&cycle(7, 9), 8, 100), Err(Invalid::EarlyReview));
        assert_eq!(review(&cycle(0, 0), -1, 100), Err(Invalid::EarlyReview));
        let finished = Cycle {
            state: CycleState::Archived,
            due: None,
            ..cycle(100, 100)
        };
        assert_eq!(review(&finished, 120, 97), Err(Invalid::FinishedCycle));
        let end = next_step(
            &cycle(3, 3),
            NaiveDate::MAX,
            score(60),
            &LearnerProfile::NEUTRAL,
            &[],
        );
        assert_eq!(end, Err(Invalid::Date));
    }

    /// Les règles 1 gardent l'intervalle nominal, quelle que soit la charge.
    #[test]
    fn the_first_rules_ignore_the_load() {
        let mut full = Capacity::default();
        full.add_leave(real(0), real(30)).unwrap();
        let tasks = [Task {
            id: "autre".into(),
            due: real(9),
            kind: TaskKind::Review,
        }];
        let load = full.loads(&tasks, real(5));
        assert_eq!(load[0].capacity, Some(Limit::UNAVAILABLE));
        let cycle = cycle(3, 5);
        let loaded = next_step(&cycle, real(5), score(60), &LearnerProfile::NEUTRAL, &load);
        assert_eq!(loaded, review(&cycle, 5, 60));
        assert_eq!(loaded.unwrap().next.unwrap().due, real(9));
    }
}

mod recorded {
    use super::{common::TempDb, *};
    use memora::{
        domain::{
            course::CourseDetails,
            new_course::{ChapterChoice, NewCourse},
            preferences::Preferences,
            profile::{ProfileDetails, ProfileId},
            program::{CollegeGrade, Program},
            subject::{PALETTE, SubjectDetails},
        },
        storage::Store,
        usecases::{
            Error,
            courses::{self, Write},
            engine::*,
            new_course, profiles, subjects,
        },
    };
    use rusqlite::Connection;

    const DAY: i64 = 86_400;
    /// Lundi 21 décembre 2026 à midi UTC.
    const NOON: i64 = 1_797_854_400;

    fn student(store: &Store, zone: &str) -> ProfileId {
        let details = ProfileDetails {
            name: "Élève".into(),
            program: Some(Program::College(CollegeGrade::Troisieme)),
            establishment: None,
            time_zone: zone.parse().unwrap(),
            preferences: Preferences::default(),
        };
        profiles::create(store, details).unwrap().id
    }

    /// Un cours daté de `start`, avec son J0.
    fn started(store: &Store, owner: &ProfileId, start: &str) -> Cycle {
        let subject = SubjectDetails::new("Mathématiques", PALETTE[0]);
        let subject = subjects::create(store, owner, subject).unwrap().id;
        let form = NewCourse {
            subject: Some(subject),
            chapter: ChapterChoice::Titled("Fractions".into()),
            course: CourseDetails::new(date(start)),
            ..new_course::draft(store, owner, NOON).unwrap()
        };
        new_course::submit(store, owner, form).unwrap().cycle
    }

    /// Fait la séance le jour réel `day`.
    fn review(store: &Store, owner: &ProfileId, cycle: &Cycle, day: i64, percent: i64) -> Cycle {
        let now = NOON + day * DAY;
        complete_step(store, owner, &cycle.id, cycle.version, now, score(percent))
            .unwrap()
            .cycle
    }

    fn position(cycle: &Cycle) -> (i64, u16, Option<u16>) {
        let due = cycle.days_since_start(cycle.due.unwrap());
        (due, cycle.step.day(), cycle.lost.map(Step::day))
    }

    #[test]
    fn a_whole_cycle_is_kept_after_restart_and_archived_with_its_results() {
        let db = TempDb::new("engine-cycle");
        let mut store = Store::open(db.path()).unwrap();
        let owner = student(&store, "Europe/Paris");
        let mut cycle = started(&store, &owner, START);
        assert_eq!(position(&cycle), (0, 0, None));
        assert_eq!(cycle.step.rules(), RuleVersion::CURRENT);
        let reviews = [
            (0, 0, (1, 1, None)),
            (1, 50, (3, 3, None)),
            (3, 60, (7, 7, None)),
            (7, 70, (15, 15, None)),
            // Zéro au J15, puis reconquête.
            (15, 0, (16, 1, Some(15))),
            (16, 55, (17, 3, Some(15))),
            (17, 65, (18, 7, Some(15))),
            (18, 70, (19, 15, Some(15))),
            (19, 80, (34, 30, None)),
            (34, 90, (64, 60, None)),
            (64, 95, (104, 100, None)),
            (104, 85, (105, 100, None)),
        ];
        for (day, percent, next) in reviews {
            let done = review(&store, &owner, &cycle, day, percent);
            assert_eq!(position(&done), next, "J{day}");
            assert_eq!(done.version, cycle.version + 1);
            assert_eq!((&done.id, done.start), (&cycle.id, cycle.start));
            // Chaque séance survit à une fermeture.
            drop(store);
            store = Store::open(db.path()).unwrap();
            cycle = courses::cycle(&store, &owner, &cycle.id).unwrap();
            assert_eq!(cycle, done);
        }
        let last = cycle.due.unwrap();
        let done = review(&store, &owner, &cycle, 105, 97);
        assert_eq!((done.state, done.due), (CycleState::Archived, None));
        assert_eq!((done.step.day(), done.lost), (100, None));

        let history = attempts(&store, &owner, &cycle.id).unwrap();
        let kept: Vec<_> = history
            .iter()
            .map(|a| (cycle.days_since_start(a.date), i64::from(a.score.percent())))
            .collect();
        let mut played: Vec<_> = reviews.iter().map(|r| (r.0, r.1)).collect();
        played.push((105, 97));
        assert_eq!(kept, played);
        let end = Attempt {
            date: last,
            step: RuleVersion::CURRENT.step(100).unwrap(),
            score: score(97),
        };
        assert_eq!(history.last(), Some(&end));

        // Le seuil et la version sont écrits, pas seulement recalculés.
        let raw = Connection::open(db.path()).unwrap();
        let zero: (i64, i64, i64) = raw
            .query_row(
                "SELECT rule_version, step, threshold FROM cycle_results WHERE cycle_version = 5",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(zero, (2, 15, 80));

        // Fini : plus rien à réviser, et la cible peut être suivie à nouveau.
        let after = NOON + 200 * DAY;
        assert_eq!(
            complete_step(&store, &owner, &done.id, done.version, after, score(100)),
            Err(Error::Invalid(Invalid::FinishedCycle))
        );
        let again = courses::open_cycle(&store, &owner, &done.target, date("2027-07-01")).unwrap();
        assert_eq!(attempts(&store, &owner, &again.id), Ok(vec![]));
        assert_eq!(attempts(&store, &owner, &done.id), Ok(history));
    }

    /// T19 : jours de 23 et 25 heures à Paris, et décalage avec l'UTC.
    #[test]
    fn t19_tomorrow_is_the_next_civil_date_of_the_profile() {
        let db = TempDb::new("engine-dst");
        let store = Store::open(db.path()).unwrap();
        for (zone, now, today, tomorrow) in [
            // 27 mars 2027 à 23 h 30, veille du passage à l'heure d'été.
            ("Europe/Paris", 1_806_186_600, "2027-03-27", "2027-03-28"),
            // 28 mars à 0 h 30 : vingt-quatre heures plus tard, il est 1 h 30 le 29.
            ("Europe/Paris", 1_806_190_200, "2027-03-28", "2027-03-29"),
            // 31 octobre 2027 à 0 h 30 : vingt-quatre heures plus tard, encore le 31.
            ("Europe/Paris", 1_824_935_400, "2027-10-31", "2027-11-01"),
            // Même instant, encore la veille en Guadeloupe.
            (
                "America/Guadeloupe",
                1_824_935_400,
                "2027-10-30",
                "2027-10-31",
            ),
        ] {
            let owner = student(&store, zone);
            let cycle = started(&store, &owner, today);
            let version = cycle.version;
            let done = complete_step(&store, &owner, &cycle.id, version, now, score(0)).unwrap();
            assert_eq!(done.reason, Reason::Learned);
            assert_eq!(done.cycle.due, Some(date(tomorrow)), "{zone} {today}");
            let attempts = attempts(&store, &owner, &cycle.id).unwrap();
            assert_eq!(attempts[0].date, date(today));
        }
    }

    #[test]
    fn a_refused_review_writes_nothing() {
        let db = TempDb::new("engine-refused");
        let store = Store::open(db.path()).unwrap();
        let owner = student(&store, "Europe/Paris");
        let cycle = started(&store, &owner, START);
        let done = review(&store, &owner, &cycle, 0, 80);
        let submit = |owner: &ProfileId, id: &CycleId, version, now| {
            complete_step(&store, owner, id, version, now, score(80)).unwrap_err()
        };
        let other = student(&store, "Europe/Paris");
        let tomorrow = NOON + DAY;
        for (error, expected) in [
            // Double validation : la première a changé la version.
            (
                submit(&owner, &done.id, cycle.version, NOON),
                Error::Conflict,
            ),
            (
                submit(&owner, &done.id, done.version, NOON),
                Error::Invalid(Invalid::EarlyReview),
            ),
            (
                submit(&owner, &done.id, done.version, i64::MAX),
                Error::Invalid(Invalid::Date),
            ),
            (
                submit(&owner, &CycleId::new("inconnu"), 1, tomorrow),
                Error::NotFound,
            ),
            // T16 : le cycle d'un autre profil est introuvable.
            (
                submit(&other, &done.id, done.version, tomorrow),
                Error::NotFound,
            ),
        ] {
            assert_eq!(error, expected);
        }
        assert_eq!(attempts(&store, &other, &done.id), Err(Error::NotFound));
        assert_eq!(courses::cycle(&store, &owner, &done.id), Ok(done.clone()));
        assert_eq!(attempts(&store, &owner, &done.id).unwrap().len(), 1);
    }

    /// La base ne sait pas écrire l'an 10000 : la séance entière est refusée.
    #[test]
    fn a_next_date_out_of_range_is_refused() {
        let db = TempDb::new("engine-range");
        let store = Store::open(db.path()).unwrap();
        let owner = student(&store, "Europe/Paris");
        let cycle = started(&store, &owner, "9999-12-31");
        // 31 décembre 9999 à midi UTC.
        let now = 253_402_257_600;
        assert_eq!(
            complete_step(&store, &owner, &cycle.id, cycle.version, now, score(80)),
            Err(Error::Invalid(Invalid::Date))
        );
        assert_eq!(attempts(&store, &owner, &cycle.id), Ok(vec![]));
    }

    #[test]
    fn a_failure_leaves_neither_the_result_nor_the_new_position() {
        // La panne frappe le résultat, puis le cycle, dernière écriture.
        for event in ["INSERT ON cycle_results", "UPDATE ON cycles"] {
            let db = TempDb::new("engine-failure");
            let store = Store::open(db.path()).unwrap();
            let owner = student(&store, "Europe/Paris");
            let cycle = started(&store, &owner, START);
            let damaged = Connection::open(db.path()).unwrap();
            damaged
                .execute_batch(&format!(
                    "CREATE TRIGGER panne BEFORE {event}
                     BEGIN SELECT RAISE(ABORT, 'panne'); END"
                ))
                .unwrap();
            let failed = complete_step(&store, &owner, &cycle.id, cycle.version, NOON, score(80));
            assert!(matches!(failed, Err(Error::Storage(_))), "{failed:?}");
            assert_eq!(attempts(&store, &owner, &cycle.id), Ok(vec![]));
            assert_eq!(courses::cycle(&store, &owner, &cycle.id), Ok(cycle.clone()));

            damaged.execute_batch("DROP TRIGGER panne").unwrap();
            review(&store, &owner, &cycle, 0, 80);
        }
    }

    /// Le stockage vérifie lui-même la version, sous son verrou.
    #[test]
    fn the_store_refuses_a_stale_transition() {
        let db = TempDb::new("engine-stale");
        let store = Store::open(db.path()).unwrap();
        let owner = student(&store, "Europe/Paris");
        let cycle = started(&store, &owner, START);
        let neutral = &LearnerProfile::NEUTRAL;
        let transition = next_step(&cycle, date(START), score(80), neutral, &[]).unwrap();
        let save = || store.save_transition(&owner, &cycle.id, cycle.version, &transition);
        assert!(matches!(save(), Ok(Write::Done(_))));
        assert_eq!(save(), Ok(Write::Stale));
        assert_eq!(attempts(&store, &owner, &cycle.id).unwrap().len(), 1);
    }

    #[test]
    fn simultaneous_validations_advance_once() {
        let db = TempDb::new("engine-race");
        let store = Store::open(db.path()).unwrap();
        let owner = student(&store, "Europe/Paris");
        let cycle = started(&store, &owner, START);
        // Deux fenêtres, chacune avec sa connexion.
        let windows = [store, Store::open(db.path()).unwrap()];
        let start = std::sync::Barrier::new(windows.len());
        let results: Vec<_> = std::thread::scope(|scope| {
            windows
                .into_iter()
                .map(|window| {
                    let (owner, cycle, start) = (&owner, &cycle, &start);
                    scope.spawn(move || {
                        start.wait();
                        complete_step(&window, owner, &cycle.id, cycle.version, NOON, score(80))
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .collect()
        });
        let accepted = results.iter().filter(|r| r.is_ok()).count();
        let conflicts = results.iter().filter(|r| **r == Err(Error::Conflict));
        assert_eq!((accepted, conflicts.count()), (1, 1), "{results:?}");
        let store = Store::open(db.path()).unwrap();
        assert_eq!(attempts(&store, &owner, &cycle.id).unwrap().len(), 1);
    }
}
