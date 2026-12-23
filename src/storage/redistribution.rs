use super::{
    Result, Store, StoreError, capacity,
    courses::{day, lineage, read},
    history, preparations,
    priority::due_until,
};
use crate::{
    domain::{
        cycle::{Cycle, CycleId},
        exam::ExamId,
        history::History,
        profile::ProfileId,
        redistribution::{Candidate, HORIZON_DAYS, Moved, Origin, Proposal, Situation, propose},
        subject::SubjectId,
    },
    usecases::redistribution::{Outcome, Redistributions},
};
use chrono::NaiveDate;
use rusqlite::{Connection, params};
use std::collections::{HashMap, hash_map::Entry};

impl Redistributions for Store {
    type Error = StoreError;

    fn propose(&self, owner: &ProfileId, today: NaiveDate) -> Result<Proposal> {
        Ok(propose(situation(&*self.reading()?, owner, today, None)?))
    }

    fn apply(&self, owner: &ProfileId, proposal: &Proposal, today: NaiveDate) -> Result<Outcome> {
        let tx = self.writing()?;
        let current = propose(situation(&tx, owner, today, None)?);
        if current != *proposal {
            return Ok(Outcome::Outdated(current));
        }
        for change in &current.moves {
            let cycle = &change.item.card.cycle_id;
            let origin = Origin::Redistribution;
            if !shift(&tx, owner, cycle, change.version, change.to, origin)? {
                return Err(StoreError::Unreadable("cycle à déplacer"));
            }
        }
        tx.commit()?;
        Ok(Outcome::Applied)
    }

    fn list_moves(&self, owner: &ProfileId, cycle: &CycleId) -> Result<Option<Vec<Moved>>> {
        let tx = self.reading()?;
        if read::<Cycle>(&tx, owner, cycle.as_str())?.is_none() {
            return Ok(None);
        }
        moves_after(&tx, owner, cycle, 0).map(Some)
    }
}

/// Déplace la révision attendue d'un cycle et garde la date quittée, sans valider la
/// transaction. Faux, sans rien écrire, si `version` n'est plus celle du cycle ou
/// s'il est fini. Une séance ouverte sans score y devient périmée.
pub(super) fn shift(
    db: &Connection,
    owner: &ProfileId,
    cycle: &CycleId,
    version: i64,
    to: NaiveDate,
    origin: Origin,
) -> Result<bool> {
    let kept = db.execute(
        "INSERT INTO review_moves(profile_id, cycle_id, cycle_version, origin, from_day, to_day)
         SELECT profile_id, id, version, ?4, due_day, ?5 FROM cycles
         WHERE profile_id = ?1 AND id = ?2 AND version = ?3 AND state = 'active'",
        params![
            owner.as_str(),
            cycle.as_str(),
            version,
            match origin {
                Origin::Redistribution => "redistribution",
                Origin::Manual => "manual",
            },
            to.to_string()
        ],
    )?;
    if kept == 0 {
        return Ok(false);
    }
    db.execute(
        "UPDATE cycles SET due_day = ?, version = version + 1 WHERE profile_id = ? AND id = ?",
        params![to.to_string(), owner.as_str(), cycle.as_str()],
    )?;
    Ok(true)
}

/// Déplacements de la révision attendue : ceux qui suivent la dernière séance.
pub(super) fn pending_moves(
    db: &Connection,
    owner: &ProfileId,
    cycle: &CycleId,
) -> Result<Vec<Moved>> {
    let done = db.query_row(
        "SELECT coalesce(max(cycle_version), 0) FROM cycle_results
         WHERE profile_id = ? AND cycle_id = ?",
        [owner.as_str(), cycle.as_str()],
        |r| r.get(0),
    )?;
    moves_after(db, owner, cycle, done)
}

fn moves_after(
    db: &Connection,
    owner: &ProfileId,
    cycle: &CycleId,
    version: i64,
) -> Result<Vec<Moved>> {
    let mut statement = db.prepare(
        "SELECT cycle_version, origin, from_day, to_day FROM review_moves
         WHERE profile_id = ? AND cycle_id = ? AND cycle_version > ? ORDER BY cycle_version",
    )?;
    let mut rows = statement.query(params![owner.as_str(), cycle.as_str(), version])?;
    let mut moves = Vec::new();
    while let Some(row) = rows.next()? {
        moves.push(Moved {
            cycle_version: row.get(0)?,
            origin: match row.get::<_, String>(1)?.as_str() {
                "redistribution" => Origin::Redistribution,
                "manual" => Origin::Manual,
                _ => return Err(StoreError::Unreadable("origine d'un déplacement")),
            },
            from: day(row.get(2)?)?,
            to: day(row.get(3)?)?,
        });
    }
    Ok(moves)
}

/// Jours où iraient les J en trop si la redistribution était acceptée, sans compter
/// les préparations du contrôle `except`.
pub(super) fn destinations(
    db: &Connection,
    owner: &ProfileId,
    today: NaiveDate,
    except: &ExamId,
) -> Result<Vec<NaiveDate>> {
    let proposal = propose(situation(db, owner, today, Some(except))?);
    Ok(proposal.moves.into_iter().map(|change| change.to).collect())
}

fn situation(
    db: &Connection,
    owner: &ProfileId,
    today: NaiveDate,
    except: Option<&ExamId>,
) -> Result<Situation> {
    let settings = capacity::read(db, owner)?.ok_or(StoreError::Unreadable("plafonds"))?;
    let last = today.iter_days().nth(HORIZON_DAYS - 1).unwrap_or(today);
    let mut subjects: HashMap<SubjectId, History> = HashMap::new();
    let mut candidates = Vec::new();
    for due in due_until(db, owner, today, last)? {
        let history = match subjects.entry(due.subject.clone()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(unknown) => {
                let entries = history::entries(db, owner, unknown.key(), None)?;
                unknown.insert(History { entries })
            }
        };
        let Some(on) = due.day(today) else { continue };
        let cycle = &due.cycle;
        let version = cycle.version;
        let started = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM reviews WHERE profile_id = ? AND cycle_id = ?
                 AND cycle_version = ? AND score IS NOT NULL)",
            params![owner.as_str(), cycle.id.as_str(), version],
            |r| r.get(0),
        )?;
        let moves = pending_moves(db, owner, &cycle.id)?;
        let deadline = deadline(db, owner, cycle, on)?;
        candidates.extend(due.item(today, history).map(|item| Candidate {
            item,
            version,
            started,
            manual: moves.iter().any(|m| m.origin == Origin::Manual),
            deadline,
        }));
    }
    Ok(Situation {
        today,
        capacity: settings.capacity,
        capacity_version: settings.version,
        candidates,
        preparations: preparations::pending(db, owner, today)?
            .into_iter()
            .filter(|(_, p)| except != Some(&p.exam))
            .map(|(day, _)| day)
            .collect(),
    })
}

/// Prochaine échéance saisie, à partir de `from`, du cours suivi ou de ceux du
/// chapitre suivi.
pub(super) fn deadline(
    db: &Connection,
    owner: &ProfileId,
    cycle: &Cycle,
    from: NaiveDate,
) -> Result<Option<NaiveDate>> {
    let (chapter, course) = lineage(db, owner, &cycle.target)?;
    let found: Option<String> = db.query_row(
        "SELECT min(deadline) FROM courses
         WHERE profile_id = ?1 AND chapter_id = ?2 AND (?3 IS NULL OR id = ?3)
             AND deadline >= ?4",
        params![
            owner.as_str(),
            chapter.id.as_str(),
            course.as_ref().map(|c| c.id.as_str()),
            from.to_string()
        ],
        |r| r.get(0),
    )?;
    found.map(day).transpose()
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, redistribution::moves};

    /// Base du schéma précédent, avec un J en cours et un J fini.
    fn upgraded() -> (Store, ProfileId) {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 14).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO cycles(id, profile_id, chapter_id, start_day, state, due_day)
             VALUES ('old', 'a', 'c', '2026-11-02', 'archived', NULL),
                    ('open', 'a', 'c', '2026-12-21', 'active', '2026-12-21')",
        )
        .unwrap();
        (Store::prepare(db).unwrap(), ProfileId::new("a"))
    }

    #[test]
    fn a_shift_needs_the_current_version_of_an_active_cycle() {
        let (store, a) = upgraded();
        let to = "2026-12-23".parse().unwrap();
        let try_shift = |owner: &str, id: &str, version| {
            let owner = ProfileId::new(owner);
            shift(
                &store.0,
                &owner,
                &CycleId::new(id),
                version,
                to,
                Origin::Manual,
            )
            .unwrap()
        };
        assert!(!try_shift("a", "open", 2));
        assert!(!try_shift("a", "old", 1));
        assert!(!try_shift("b", "open", 1));
        assert_eq!(moves(&store, &a, &CycleId::new("open")), Ok(vec![]));
        assert!(try_shift("a", "open", 1));
        assert!(!try_shift("a", "open", 1));
        let kept = Moved {
            cycle_version: 1,
            origin: Origin::Manual,
            from: "2026-12-21".parse().unwrap(),
            to,
        };
        assert_eq!(moves(&store, &a, &CycleId::new("open")), Ok(vec![kept]));
    }

    #[test]
    fn the_database_refuses_impossible_moves() {
        let (store, a) = upgraded();
        for (values, constraint) in [
            (
                "'a', 'open', 0, 'manual', '2026-12-21', '2026-12-22'",
                "CHECK",
            ),
            (
                "'a', 'open', 1, 'autre', '2026-12-21', '2026-12-22'",
                "CHECK",
            ),
            (
                "'a', 'open', 1, 'manual', '2026-12-21', '2026-12-21'",
                "CHECK",
            ),
            (
                "'a', 'open', 1, 'manual', '2026-12-21', '2026-02-30'",
                "CHECK",
            ),
            ("'a', 'open', 1, 'manual', NULL, '2026-12-22'", "NOT NULL"),
            (
                "'b', 'open', 1, 'manual', '2026-12-21', '2026-12-22'",
                "FOREIGN KEY",
            ),
        ] {
            let sql = format!(
                "INSERT INTO review_moves(profile_id, cycle_id, cycle_version, origin,
                     from_day, to_day) VALUES ({values})"
            );
            let error = store.0.execute(&sql, []).expect_err(values).to_string();
            assert!(error.contains(constraint), "{values} : {error}");
        }
        let sql = "PRAGMA ignore_check_constraints = ON;
             INSERT INTO review_moves(profile_id, cycle_id, cycle_version, origin, from_day, to_day)
             VALUES ('a', 'open', 1, 'autre', '2026-12-21', '2026-12-22')";
        store.0.execute_batch(sql).unwrap();
        assert_eq!(
            moves(&store, &a, &CycleId::new("open")),
            Err(Error::Storage(StoreError::Unreadable(
                "origine d'un déplacement"
            )))
        );
    }
}
