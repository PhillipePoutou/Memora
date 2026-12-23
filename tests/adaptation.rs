//! Adaptation des intervalles (MJ-ALGO-005). Données fictives seulement.
//! Le module `pure` n'ouvre aucune base.
mod common;

use chrono::{NaiveDate, TimeDelta};
use memora::domain::engine::*;

/// Lundi 21 décembre 2026.
fn day(days: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 21).unwrap() + TimeDelta::days(days)
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

mod pure {
    use super::*;
    use memora::domain::{
        capacity::{Capacity, DayLoad, Task, TaskKind},
        course::ChapterId,
        cycle::{Cycle, CycleId, CycleState, Target},
    };

    /// (palier, seuil, délai nominal) des paliers dont l'intervalle s'adapte.
    const STEPS: [(i64, i64, i64); 6] = [
        (1, 50, 2),
        (3, 60, 4),
        (7, 70, 8),
        (15, 80, 15),
        (30, 90, 30),
        (60, 95, 40),
    ];

    fn step(at: i64) -> Step {
        RuleVersion::V2.step(at).unwrap()
    }

    /// Essais au palier `at`, du plus ancien au plus récent, tous avant le jour 0.
    fn tried(at: i64, scores: &[i64]) -> Vec<Attempt> {
        (-(scores.len() as i64)..)
            .zip(scores)
            .map(|(days, percent)| Attempt {
                date: day(days),
                step: step(at),
                score: score(*percent),
            })
            .collect()
    }

    /// `(jour, nombre de révisions)` des jours chargés.
    fn loaded(days: &[(i64, usize)]) -> Vec<DayLoad> {
        let tasks: Vec<_> = days
            .iter()
            .flat_map(|&(due, count)| {
                (0..count).map(move |n| Task {
                    id: format!("{due}-{n}"),
                    due: day(due),
                    kind: TaskKind::Review,
                })
            })
            .collect();
        Capacity::default().loads(&tasks, day(0))
    }

    /// Séance du jour 0 au palier `at`.
    fn review(at: i64, percent: i64, tried: Vec<Attempt>, load: &[DayLoad]) -> Transition {
        let cycle = Cycle {
            id: CycleId::new("cycle"),
            target: Target::Chapter(ChapterId::new("chapitre")),
            start: day(-at),
            state: CycleState::Active,
            step: step(at),
            lost: None,
            due: Some(day(0)),
            version: 1,
            created_utc: 0,
        };
        let profile = LearnerProfile::new(tried);
        next_step(&cycle, day(0), score(percent), &profile, load).unwrap()
    }

    /// Coefficient et délai d'un palier validé juste au seuil.
    fn at_threshold(at: i64, tried: Vec<Attempt>) -> (u8, i64) {
        let threshold = step(at).threshold().percent().into();
        let done = review(at, threshold, tried, &[]);
        let adjustment = done.adjustment.unwrap();
        let days = (done.next.unwrap().due - day(0)).num_days();
        assert_eq!(days, i64::from(adjustment.days));
        assert_eq!(adjustment.window, 0);
        (adjustment.percent, days)
    }

    #[test]
    fn a_cold_start_keeps_every_nominal_interval() {
        for (at, _, nominal) in STEPS {
            // Deux essais ne suffisent pas, qu'ils soient ratés ou excellents.
            for scores in [&[][..], &[0], &[0, 0], &[100, 100]] {
                let kept = at_threshold(at, tried(at, scores));
                assert_eq!(kept, (100, nominal), "J{at} {scores:?}");
            }
        }
    }

    #[test]
    fn the_coefficient_changes_exactly_at_its_limits() {
        for (at, threshold, nominal) in STEPS {
            let (pass, fail) = (threshold, threshold - 1);
            let (above, close) = (threshold + 3, threshold + 2);
            for (scores, percent) in [
                (vec![fail, pass, pass], 100),
                (vec![fail, fail, pass], 80),
                (vec![fail, fail, above, above, above], 80),
                (vec![above, above, above], 110),
                (vec![above, close, above], 100),
                (vec![fail, above, above], 100),
                // Seuls les cinq derniers comptent.
                (vec![fail, fail, above, above, above, above], 100),
                (vec![fail, fail, above, above, above, above, above], 110),
            ] {
                let days = (f64::from(percent) * nominal as f64 / 100.0).round() as i64;
                assert_eq!(
                    at_threshold(at, tried(at, &scores)),
                    (percent as u8, days),
                    "J{at} {scores:?}"
                );
            }
        }
    }

    /// Valeurs écrites en toutes lettres : 16,5 jours donnent 17.
    #[test]
    fn adjusted_intervals_are_rounded_to_the_nearest_day() {
        for (at, shorter, longer) in [
            (1, 2, 2),
            (3, 3, 4),
            (7, 6, 9),
            (15, 12, 17),
            (30, 24, 33),
            (60, 32, 44),
        ] {
            assert_eq!(at_threshold(at, tried(at, &[1, 1, 1])), (80, shorter));
            assert_eq!(at_threshold(at, tried(at, &[100; 3])), (110, longer));
        }
    }

    #[test]
    fn another_step_or_a_later_attempt_does_not_count() {
        assert_eq!(at_threshold(7, tried(3, &[1; 5])), (100, 8));
        let mut later = tried(7, &[1; 5]);
        for attempt in &mut later[2..] {
            attempt.date = day(1);
        }
        assert_eq!(at_threshold(7, later), (100, 8));
        // La séance en cours n'est pas antérieure à elle-même.
        let done = review(7, 70, tried(7, &[1, 70]), &[]).adjustment.unwrap();
        assert_eq!((done.observed, done.percent), (2, 100));
    }

    /// Un cycle ouvert sous les règles 1 garde sa place dans le profil.
    #[test]
    fn attempts_under_the_first_rules_still_count() {
        let mut old = tried(3, &[40; 3]);
        for attempt in &mut old {
            attempt.step = RuleVersion::V1.step(3).unwrap();
        }
        assert_eq!(at_threshold(3, old), (80, 3));
    }

    /// Aucun intervalle ne part de J100 : ses échecs jugent celui de J60.
    #[test]
    fn j100_failures_shorten_the_interval_that_leads_to_it() {
        assert_eq!(at_threshold(60, tried(100, &[96, 85, 0])), (80, 32));
        // Les réussites à J100 ne sont pas des échecs à juger.
        assert_eq!(at_threshold(60, tried(100, &[100; 5])), (100, 40));
        // Réunis aux essais de J60, par date, cinq en tout.
        let mixed = |last: &[i64], sixty: &[i64]| {
            let mut all = tried(100, last);
            for attempt in &mut all {
                attempt.date -= TimeDelta::days(50);
            }
            all.extend(tried(60, sixty));
            at_threshold(60, all)
        };
        assert_eq!(mixed(&[96, 96], &[98]), (80, 32));
        assert_eq!(mixed(&[96], &[98, 98]), (100, 40));
        assert_eq!(mixed(&[96, 96], &[98, 98, 98, 98]), (100, 40));
        assert_eq!(mixed(&[96, 96], &[98; 5]), (110, 44));
        // Sans effet sur les autres intervalles.
        assert_eq!(at_threshold(30, tried(100, &[0; 5])), (100, 30));
    }

    #[test]
    fn t06_a_very_good_j3_goes_to_j8_unless_it_is_busier() {
        for (load, days) in [
            (loaded(&[]), 5),
            (loaded(&[(4, 1), (5, 1)]), 5),
            (loaded(&[(4, 2), (5, 1)]), 5),
            (loaded(&[(5, 1)]), 4),
            (loaded(&[(4, 1), (5, 2)]), 4),
        ] {
            // J3 fait au jour 0 : quatre jours mènent à J7, cinq à J8.
            for percent in [80, 100] {
                let done = review(3, percent, vec![], &load);
                let next = done.next.unwrap();
                assert_eq!((next.step.day(), next.due), (7, day(days)), "{load:?}");
                assert_eq!(done.adjustment.unwrap().window, 1);
            }
            let ordinary = review(3, 79, vec![], &load);
            assert_eq!(ordinary.next.unwrap().due, day(4));
            assert_eq!(ordinary.adjustment.unwrap().window, 0);
        }
    }

    #[test]
    fn the_window_opens_at_threshold_plus_20_and_never_above_100() {
        for (at, opens, window) in [
            (1, 70, 1),
            (3, 80, 1),
            (7, 90, 2),
            (15, 100, 4),
            (30, 100, 8),
            (60, 100, 10),
        ] {
            let found = |percent| review(at, percent, vec![], &[]).adjustment.unwrap();
            let nominal = found(opens - 1);
            assert_eq!(nominal.window, 0, "J{at}");
            assert_eq!(found(opens).window, window, "J{at}");
            // Sans charge, le jour le plus tardif.
            assert_eq!(found(opens).days, nominal.days + window, "J{at}");
        }
    }

    /// La fenêtre s'ajoute à l'intervalle ajusté et garde sa taille nominale.
    #[test]
    fn the_window_follows_the_adjusted_interval() {
        let best = |scores: &[i64], load: &[(i64, usize)]| {
            let done = review(7, 100, tried(7, scores), &loaded(load));
            let found = done.adjustment.unwrap();
            (found.percent, found.window, found.days)
        };
        assert_eq!(best(&[1, 1, 1], &[]), (80, 2, 8));
        assert_eq!(best(&[1, 1, 1], &[(7, 1), (8, 1)]), (80, 2, 6));
        assert_eq!(best(&[100; 3], &[(10, 1), (11, 3)]), (110, 2, 9));
        // Un jour vide hors de la fenêtre n'est jamais choisi.
        let full = [(8, 3), (9, 2), (10, 2)];
        assert_eq!(best(&[], &full), (100, 2, 10));
    }

    #[test]
    fn only_a_passed_step_is_adjusted() {
        let failures = || tried(15, &[1; 5]);
        for (percent, reason) in [(0, Reason::Forgotten), (79, Reason::BelowThreshold)] {
            let done = review(15, percent, failures(), &[]);
            assert_eq!((done.reason, done.adjustment), (reason, None));
            assert_eq!(done.next.unwrap().due, day(1));
        }
        assert_eq!(review(0, 100, vec![], &[]).adjustment, None);
        assert_eq!(review(100, 100, vec![], &[]).adjustment, None);
    }
}

mod recorded {
    use super::{common::TempDb, *};
    use memora::{
        domain::{
            course::ChapterDetails,
            cycle::{Cycle, CycleId, CycleState, Target},
            preferences::Preferences,
            profile::{ProfileDetails, ProfileId},
            program::{CollegeGrade, Program},
            review::Finished,
            subject::{PALETTE, SubjectDetails, SubjectId},
        },
        storage::Store,
        usecases::{Error, courses, engine, planning, profiles, review, subjects},
    };
    use rusqlite::{Connection, types::Value};

    /// Midi UTC, le jour `days`.
    fn on(days: i64) -> i64 {
        1_797_854_400 + days * 86_400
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

    /// Un cycle sur un nouveau chapitre, dont le J0 est au jour `start`.
    fn opened(store: &Store, owner: &ProfileId, subject: &SubjectId, start: i64) -> CycleId {
        let title = format!(
            "Chapitre {}",
            courses::chapters(store, owner, subject).unwrap().len()
        );
        let chapter = ChapterDetails::new(title);
        let chapter = courses::create_chapter(store, owner, subject, chapter).unwrap();
        let target = Target::Chapter(chapter.id);
        courses::open_cycle(store, owner, &target, day(start))
            .unwrap()
            .id
    }

    fn cycle(store: &Store, owner: &ProfileId, id: &CycleId) -> Cycle {
        courses::cycle(store, owner, id).unwrap()
    }

    /// Fait la révision attendue, par une séance, au jour `days`.
    fn finish(store: &Store, owner: &ProfileId, id: &CycleId, days: i64, percent: i64) -> Finished {
        let session = review::open(store, owner, id, on(days)).unwrap();
        let ready = review::confirm_score(store, owner, &session.review.id, score(percent));
        let ready = ready.unwrap();
        let done = review::finish(
            store,
            owner,
            &ready.id,
            ready.version,
            &session.key,
            on(days),
        );
        let done = done.unwrap();
        // Rejouer la même validation rend la même décision.
        let again = review::finish(store, owner, &ready.id, 0, &session.key, on(days + 9));
        assert_eq!(again.unwrap(), done);
        done
    }

    /// Mène un nouveau cycle du jour `start` à J3 : dû au jour `start + 3`.
    fn at_j3(store: &Store, owner: &ProfileId, subject: &SubjectId, start: i64) -> CycleId {
        let id = opened(store, owner, subject, start);
        finish(store, owner, &id, start, 0);
        finish(store, owner, &id, start + 1, 50);
        id
    }

    /// Trois échecs à J3 dans la matière, terminés au jour 5.
    fn failures(store: &Store, owner: &ProfileId, subject: &SubjectId) -> CycleId {
        let id = at_j3(store, owner, subject, 0);
        for days in 3..6 {
            finish(store, owner, &id, days, 40);
        }
        id
    }

    /// Tout le contenu d'une table, dans l'ordre d'écriture.
    fn rows(db: &TempDb, table: &str) -> Vec<Vec<Value>> {
        let db = Connection::open(db.path()).unwrap();
        let sql = format!("SELECT * FROM {table} ORDER BY rowid");
        let mut statement = db.prepare(&sql).unwrap();
        let columns = statement.column_count();
        let rows = statement.query_map([], |r| (0..columns).map(|i| r.get(i)).collect());
        rows.unwrap().map(|row| row.unwrap()).collect()
    }

    #[test]
    fn t06_the_planned_reviews_of_other_cycles_choose_the_day() {
        for (busy, due) in [(None, 8), (Some(8), 7), (Some(7), 8)] {
            let db = TempDb::new("adaptation-t06");
            let store = Store::open(db.path()).unwrap();
            let a = profile(&store, "A");
            let maths = subject(&store, &a, "Maths");
            let id = at_j3(&store, &a, &maths, 0);
            // La charge vient de toutes les matières, mais pas des autres profils.
            let art = subject(&store, &a, "Arts");
            busy.map(|busy| opened(&store, &a, &art, busy));
            let b = profile(&store, "B");
            let other = subject(&store, &b, "Maths");
            opened(&store, &b, &other, 8);
            opened(&store, &b, &other, 8);

            let simulated = planning::simulate(&store, &a, &id, None, score(100), on(3)).unwrap();
            let done = finish(&store, &a, &id, 3, 100);
            assert_eq!(done.next.unwrap().due, day(due), "{busy:?}");
            assert_eq!(cycle(&store, &a, &id).due, Some(day(due)));
            let expected = Adjustment {
                observed: 0,
                percent: 100,
                window: 1,
                days: (due - 3) as u16,
            };
            assert_eq!(done.adjustment, Some(expected));
            // La simulation avait annoncé la même date et le même motif.
            assert_eq!(simulated.transition.next, done.next);
            assert_eq!(simulated.transition.adjustment, done.adjustment);
        }
    }

    #[test]
    fn past_failures_shorten_the_next_interval_and_the_reason_is_kept() {
        let db = TempDb::new("adaptation-kept");
        let a;
        let id;
        {
            let store = Store::open(db.path()).unwrap();
            a = profile(&store, "A");
            let maths = subject(&store, &a, "Maths");
            failures(&store, &a, &maths);
            id = at_j3(&store, &a, &maths, 6);
            let before = planning::curve(&store, &a, &id, on(9)).unwrap();
            // La projection suit déjà le profil : 3 jours au lieu de 4.
            assert_eq!(before.projection[0].date, day(12));
            let done = finish(&store, &a, &id, 9, 60);
            assert_eq!(done.next.unwrap().due, day(12));
        }
        let store = Store::open(db.path()).unwrap();
        let kept = Adjustment {
            observed: 3,
            percent: 80,
            window: 0,
            days: 3,
        };
        let curve = planning::curve(&store, &a, &id, on(9)).unwrap();
        let point = curve.points.last().unwrap();
        assert_eq!(point.adjustment, Some(kept));
        assert_eq!(point.attempt.step.rules(), RuleVersion::V2);
        let text = curve.to_string();
        assert!(
            text.contains("(règles 2, 3 j, coefficient 80 % d’après 3 essais antérieurs)."),
            "{text}"
        );
    }

    #[test]
    fn t22_other_subjects_profiles_and_simulations_have_no_effect() {
        let db = TempDb::new("adaptation-t22");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let maths = subject(&store, &a, "Maths");
        let art = subject(&store, &a, "Arts");
        let b = profile(&store, "B");
        let other = subject(&store, &b, "Maths");
        failures(&store, &a, &art);
        failures(&store, &b, &other);
        let id = at_j3(&store, &a, &maths, 6);
        for _ in 0..5 {
            planning::simulate(&store, &a, &id, None, score(10), on(9)).unwrap();
        }
        let done = finish(&store, &a, &id, 9, 60);
        let neutral = Adjustment {
            observed: 0,
            percent: 100,
            window: 0,
            days: 4,
        };
        assert_eq!(done.adjustment, Some(neutral));
        assert_eq!(done.next.unwrap().due, day(13));

        // Les mêmes échecs comptent bien dans leur propre matière.
        let id = at_j3(&store, &a, &art, 10);
        let done = finish(&store, &a, &id, 13, 60);
        assert_eq!(done.adjustment.unwrap().percent, 80);
        let missing = engine::Engine::load_context(&store, &b, &id, day(13));
        assert_eq!(missing, Ok(None));
    }

    /// Les échecs à J100 viennent surtout de J finis : l'archivage ne les efface pas
    /// du profil.
    #[test]
    fn a_finished_cycle_still_shapes_the_interval_to_j100() {
        let db = TempDb::new("adaptation-archived");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let maths = subject(&store, &a, "Maths");
        let up_to_j30 = [(0, 0), (1, 50), (3, 60), (7, 70), (15, 80), (30, 90)];
        let old = opened(&store, &a, &maths, 0);
        let end = [(60, 95), (100, 85), (101, 96), (102, 97)];
        for (days, percent) in up_to_j30.into_iter().chain(end) {
            finish(&store, &a, &old, days, percent);
        }
        assert_eq!(cycle(&store, &a, &old).state, CycleState::Archived);

        let start = 103;
        let id = opened(&store, &a, &maths, start);
        for (days, percent) in up_to_j30 {
            finish(&store, &a, &id, start + days, percent);
        }
        let done = finish(&store, &a, &id, start + 60, 95);
        // Un essai à J60 et deux échecs à J100.
        let adjustment = done.adjustment.unwrap();
        assert_eq!((adjustment.observed, adjustment.percent), (3, 80));
        assert_eq!(done.next.unwrap().due, day(start + 60 + 32));
    }

    #[test]
    fn a_simulation_with_a_profile_and_a_load_writes_nothing() {
        let db = TempDb::new("adaptation-simulation");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let maths = subject(&store, &a, "Maths");
        failures(&store, &a, &maths);
        let id = at_j3(&store, &a, &maths, 6);
        let saved = std::fs::read(db.path()).unwrap();
        for percent in [0, 40, 60, 100] {
            let simulated = planning::simulate(&store, &a, &id, None, score(percent), on(9));
            simulated.unwrap();
        }
        planning::curve(&store, &a, &id, on(9)).unwrap();
        assert!(std::fs::read(db.path()).unwrap() == saved, "base modifiée");
    }

    #[test]
    fn an_adapted_review_rewrites_no_past_session_and_no_other_cycle() {
        let db = TempDb::new("adaptation-past");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let maths = subject(&store, &a, "Maths");
        let failed = failures(&store, &a, &maths);
        let id = at_j3(&store, &a, &maths, 6);
        let tables = ["cycle_results", "interval_adjustments", "reviews"];
        let before = tables.map(|table| rows(&db, table));
        let other = cycle(&store, &a, &failed);

        let done = finish(&store, &a, &id, 9, 100);
        assert_eq!(done.adjustment.unwrap().percent, 80);
        for (table, before) in tables.into_iter().zip(before) {
            let after = rows(&db, table);
            assert_eq!(after.len(), before.len() + 1, "{table}");
            assert_eq!(after[..before.len()], before, "{table}");
        }
        assert_eq!(cycle(&store, &a, &failed), other);
    }

    /// Sans séance, le moteur décide et enregistre la même chose.
    #[test]
    fn completing_a_step_directly_is_adapted_too() {
        let db = TempDb::new("adaptation-direct");
        let store = Store::open(db.path()).unwrap();
        let a = profile(&store, "A");
        let maths = subject(&store, &a, "Maths");
        failures(&store, &a, &maths);
        let id = at_j3(&store, &a, &maths, 6);
        let complete = || {
            let version = cycle(&store, &a, &id).version;
            engine::complete_step(&store, &a, &id, version, on(9), score(60))
        };

        // Une panne à l'écriture du motif annule toute la séance.
        let raw = Connection::open(db.path()).unwrap();
        raw.execute_batch(
            "CREATE TRIGGER panne BEFORE INSERT ON interval_adjustments
             BEGIN SELECT RAISE(ABORT, 'panne'); END",
        )
        .unwrap();
        let before = (cycle(&store, &a, &id), rows(&db, "cycle_results"));
        assert!(matches!(complete(), Err(Error::Storage(_))));
        assert_eq!((cycle(&store, &a, &id), rows(&db, "cycle_results")), before);
        raw.execute_batch("DROP TRIGGER panne").unwrap();

        let done = complete().unwrap();
        assert_eq!(done.cycle.due, Some(day(12)));
        let curve = planning::curve(&store, &a, &id, on(9)).unwrap();
        assert!(done.adjustment.is_some());
        assert_eq!(curve.points.last().unwrap().adjustment, done.adjustment);
    }
}
