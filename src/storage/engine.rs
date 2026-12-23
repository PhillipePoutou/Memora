use super::{
    Result, Store, StoreError, capacity,
    courses::{day, lineage, read, require},
    history, planning, preparations,
};
use crate::{
    domain::{
        capacity::{Task, TaskKind},
        cycle::{Cycle, CycleId, CycleState},
        engine::{Attempt, Context, LearnerProfile, Transition},
        profile::ProfileId,
    },
    usecases::{courses::Write, engine::Engine},
};
use chrono::NaiveDate;
use rusqlite::{Connection, params};

/// Ce dont dépend la suite d'un cycle : les essais de sa matière et les révisions
/// prévues des autres cycles du profil, avec les préparations à faire.
pub(super) fn context(
    db: &Connection,
    owner: &ProfileId,
    cycle: &Cycle,
    today: NaiveDate,
) -> Result<Context> {
    let (chapter, _) = lineage(db, owner, &cycle.target)?;
    let entries = history::entries(db, owner, &chapter.subject_id, None)?;
    let mut statement = db.prepare(
        "SELECT id, due_day FROM cycles
         WHERE profile_id = ? AND id <> ? AND state = 'active' AND due_day IS NOT NULL
         ORDER BY created_utc, rowid",
    )?;
    let mut rows = statement.query([owner.as_str(), cycle.id.as_str()])?;
    let mut tasks = Vec::new();
    while let Some(row) = rows.next()? {
        tasks.push(Task {
            id: row.get(0)?,
            due: day(row.get(1)?)?,
            kind: TaskKind::Review,
        });
    }
    for (due, preparation) in preparations::pending(db, owner, today)? {
        tasks.push(Task {
            id: preparation.id.as_str().into(),
            due,
            kind: TaskKind::Preparation,
        });
    }
    let settings = capacity::read(db, owner)?.ok_or(StoreError::Unreadable("plafonds"))?;
    Ok(Context {
        profile: LearnerProfile::new(entries.into_iter().map(|e| e.attempt).collect()),
        load: settings.capacity.loads(&tasks, today),
    })
}

/// Écrit le résultat d'une séance et place le cycle sur la suite, sans valider la
/// transaction. `cycle` vient d'être lu dans celle-ci.
pub(super) fn record(
    db: &Connection,
    owner: &ProfileId,
    cycle: &Cycle,
    transition: &Transition,
) -> Result<()> {
    let attempt = &transition.attempt;
    db.execute(
        "INSERT INTO cycle_results(profile_id, cycle_id, cycle_version, day,
             rule_version, step, threshold, score, due_day)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            owner.as_str(),
            cycle.id.as_str(),
            cycle.version,
            attempt.date.to_string(),
            attempt.step.rules().number(),
            attempt.step.day(),
            attempt.step.threshold().percent(),
            attempt.score.percent(),
            cycle.due.map(|d| d.to_string())
        ],
    )?;
    if let Some(adjustment) = &transition.adjustment {
        db.execute(
            "INSERT INTO interval_adjustments(profile_id, cycle_id, cycle_version,
                 observed, percent, window_days, days)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                owner.as_str(),
                cycle.id.as_str(),
                cycle.version,
                adjustment.observed,
                adjustment.percent,
                adjustment.window,
                adjustment.days
            ],
        )?;
    }
    // Un cycle fini garde son dernier palier, sans échéance.
    let (state, step, lost, due) = match &transition.next {
        Some(next) => (CycleState::Active, next.step, next.lost, Some(next.due)),
        None => (CycleState::Archived, attempt.step, None, None),
    };
    db.execute(
        "UPDATE cycles SET state = ?, rule_version = ?, step = ?, lost_step = ?,
             due_day = ?, version = version + 1
         WHERE profile_id = ? AND id = ?",
        params![
            match state {
                CycleState::Active => "active",
                CycleState::Archived => "archived",
            },
            step.rules().number(),
            step.day(),
            lost.map(|s| s.day()),
            due.map(|d| d.to_string()),
            owner.as_str(),
            cycle.id.as_str()
        ],
    )?;
    Ok(())
}

impl Engine for Store {
    type Error = StoreError;

    fn save_transition(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        version: i64,
        transition: &Transition,
    ) -> Result<Write<Cycle>> {
        self.committed(|db| {
            let Some(current) = read::<Cycle>(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            record(db, owner, &current, transition)?;
            require(db, owner, id.as_str()).map(Write::Done)
        })
    }

    fn list_attempts(&self, owner: &ProfileId, id: &CycleId) -> Result<Option<Vec<Attempt>>> {
        let tx = self.reading()?;
        if read::<Cycle>(&tx, owner, id.as_str())?.is_none() {
            return Ok(None);
        }
        let attempts = planning::attempts(&tx, owner, id)?;
        Ok(Some(attempts.into_iter().map(|(a, _)| a).collect()))
    }

    fn load_context(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        today: NaiveDate,
    ) -> Result<Option<Context>> {
        let tx = self.reading()?;
        let Some(cycle) = read::<Cycle>(&tx, owner, id.as_str())? else {
            return Ok(None);
        };
        context(&tx, owner, &cycle, today).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::{
        domain::engine::{RuleVersion, Score},
        usecases::{
            Error,
            courses::cycle,
            engine::{attempts, complete_step},
        },
    };
    use rusqlite::Connection;

    /// Base du schéma précédent, avec un cycle en cours et un cycle archivé.
    fn upgraded() -> (Store, ProfileId) {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 7).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name, time_zone) VALUES ('a', 'A', 'Europe/Paris'),
                 ('b', 'B', 'Europe/Paris');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO cycles(id, profile_id, chapter_id, start_day, state)
             VALUES ('old', 'a', 'c', '2026-11-02', 'archived'),
                    ('open', 'a', 'c', '2026-12-21', 'active')",
        )
        .unwrap();
        (Store::prepare(db).unwrap(), ProfileId::new("a"))
    }

    #[test]
    fn cycles_from_the_previous_schema_wait_for_their_j0() {
        let (store, a) = upgraded();
        let open = cycle(&store, &a, &CycleId::new("open")).unwrap();
        assert_eq!(open.step, RuleVersion::V1.first());
        assert_eq!((open.lost, open.due), (None, Some(open.start)));
        let old = cycle(&store, &a, &CycleId::new("old")).unwrap();
        assert_eq!((old.state, old.due), (CycleState::Archived, None));
    }

    /// Un cycle ouvert avant l'adaptation garde ses intervalles nominaux.
    #[test]
    fn cycles_opened_under_the_first_rules_are_never_adapted() {
        let (store, a) = upgraded();
        let id = CycleId::new("open");
        // Midi UTC, le 21 décembre 2026.
        let mut now = 1_797_854_400;
        for (days, due) in [(1, "2026-12-22"), (2, "2026-12-24"), (4, "2026-12-28")] {
            let version = cycle(&store, &a, &id).unwrap().version;
            let score = Score::new(100).unwrap();
            let done = complete_step(&store, &a, &id, version, now, score).unwrap();
            assert_eq!(done.cycle.due, Some(due.parse().unwrap()));
            assert_eq!(done.cycle.step.rules(), RuleVersion::V1);
            assert_eq!(done.adjustment, None);
            now += days * 86_400;
        }
    }

    #[test]
    fn the_database_refuses_impossible_adjustments() {
        let (store, _) = upgraded();
        let run = |sql: &str| store.0.execute(sql, []).map_err(|e| e.to_string());
        run(
            "INSERT INTO cycle_results(profile_id, cycle_id, cycle_version, day,
                 rule_version, step, threshold, score)
             VALUES ('a', 'open', 1, '2026-12-24', 2, 3, 60, 80)",
        )
        .unwrap();
        for (values, constraint) in [
            ("'a', 'open', 1, -1, 100, 0, 4", "CHECK"),
            ("'a', 'open', 1, 0, 0, 0, 4", "CHECK"),
            ("'a', 'open', 1, 0, 100, -1, 4", "CHECK"),
            ("'a', 'open', 1, 0, 100, 0, 0", "CHECK"),
            ("'a', 'open', 1, 0, 100, 0, 4.5", "CHECK"),
            ("'a', 'open', 1, 0, NULL, 0, 4", "NOT NULL"),
            ("'a', 'open', 2, 0, 100, 0, 4", "FOREIGN KEY"),
            ("'b', 'open', 1, 0, 100, 0, 4", "FOREIGN KEY"),
        ] {
            let error = run(&format!(
                "INSERT INTO interval_adjustments(profile_id, cycle_id, cycle_version,
                     observed, percent, window_days, days) VALUES ({values})"
            ))
            .expect_err(values);
            assert!(error.contains(constraint), "{values} : {error}");
        }
    }

    /// Les contraintes tiennent sans passer par les cas d'usage.
    #[test]
    fn the_database_refuses_impossible_results() {
        let (store, _) = upgraded();
        let insert = |profile: &str, version: i64, day: &str, score: &str| {
            let sql = format!(
                "INSERT INTO cycle_results(profile_id, cycle_id, cycle_version, day,
                     rule_version, step, threshold, score)
                 VALUES ('{profile}', 'open', {version}, '{day}', 1, 3, 60, {score})"
            );
            store.0.execute(&sql, []).map_err(|e| e.to_string())
        };
        let day = "2026-12-24";
        for (attempt, constraint) in [
            (insert("a", 1, day, "-1"), "CHECK"),
            (insert("a", 1, day, "101"), "CHECK"),
            (insert("a", 1, day, "59.5"), "CHECK"),
            (insert("a", 1, day, "NULL"), "NOT NULL"),
            (insert("a", 1, "2026-02-30", "60"), "CHECK"),
            (insert("b", 1, day, "60"), "FOREIGN KEY"),
        ] {
            let error = attempt.unwrap_err();
            assert!(error.contains(constraint), "{error}");
        }
        insert("a", 1, day, "60").unwrap();
        assert!(insert("a", 1, day, "60").unwrap_err().contains("UNIQUE"));
        insert("a", 2, day, "60").unwrap();
    }

    /// Un cycle écrit par des règles plus récentes n'est pas interprété de travers.
    #[test]
    fn unknown_rules_steps_and_missing_dates_are_unreadable() {
        for (change, what) in [
            ("rule_version = 3", "version des règles"),
            ("step = 2", "palier"),
            ("lost_step = 160", "palier"),
            ("due_day = NULL", "échéance du cycle"),
        ] {
            let (store, a) = upgraded();
            store
                .0
                .execute(&format!("UPDATE cycles SET {change} WHERE id = 'open'"), [])
                .unwrap();
            assert_eq!(
                cycle(&store, &a, &CycleId::new("open")),
                Err(Error::Storage(StoreError::Unreadable(what)))
            );
        }
        let (store, a) = upgraded();
        assert_eq!(attempts(&store, &a, &CycleId::new("open")), Ok(vec![]));
    }
}
