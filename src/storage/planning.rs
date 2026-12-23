use super::{
    Result, Store, StoreError,
    courses::{Record, day, lineage, read, step},
    engine::context,
    preparations, subjects,
};
use crate::{
    domain::{
        cycle::{Cycle, CycleId},
        engine::{Adjustment, Attempt, Score},
        planning::Card,
        profile::ProfileId,
    },
    usecases::planning::{History, Planning, Records},
};
use chrono::NaiveDate;
use rusqlite::{Connection, params};

impl Planning for Store {
    type Error = StoreError;

    fn load_records(
        &self,
        owner: &ProfileId,
        first: NaiveDate,
        last: NaiveDate,
    ) -> Result<Records> {
        let tx = self.reading()?;
        let mut statement = tx.prepare(
            "SELECT cycle_id, day, rule_version, step, score FROM cycle_results
             WHERE profile_id = ? AND day BETWEEN ? AND ?
             ORDER BY day, created_utc, rowid",
        )?;
        let mut rows =
            statement.query(params![owner.as_str(), first.to_string(), last.to_string()])?;
        let mut done = Vec::new();
        while let Some(row) = rows.next()? {
            let cycle = read::<Cycle>(&tx, owner, &row.get::<_, String>(0)?)?
                .ok_or(StoreError::Unreadable("cycle"))?;
            done.push((card(&tx, owner, &cycle)?, attempt(row, 1)?));
        }
        Ok(Records {
            done,
            open: open(&tx, owner)?,
            preparations: preparations::scheduled(&tx, owner, first, last)?,
        })
    }

    fn load_history(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        today: NaiveDate,
    ) -> Result<Option<History>> {
        let tx = self.reading()?;
        let Some(cycle) = read::<Cycle>(&tx, owner, id.as_str())? else {
            return Ok(None);
        };
        Ok(Some(History {
            card: card(&tx, owner, &cycle)?,
            attempts: attempts(&tx, owner, id)?,
            context: context(&tx, owner, &cycle, today)?,
            cycle,
        }))
    }
}

/// Cycles actifs du profil, du plus ancien au plus récent.
pub(super) fn open(db: &Connection, owner: &ProfileId) -> Result<Vec<(Card, Cycle)>> {
    let mut statement = db.prepare(&format!(
        "SELECT {} FROM cycles WHERE profile_id = ? AND state = 'active'
         ORDER BY created_utc, rowid",
        Cycle::COLUMNS
    ))?;
    let mut rows = statement.query([owner.as_str()])?;
    let mut open = Vec::new();
    while let Some(row) = rows.next()? {
        let cycle = Cycle::decode(row)?;
        open.push((card(db, owner, &cycle)?, cycle));
    }
    Ok(open)
}

/// Résultats d'un cycle, du plus ancien au plus récent, avec l'ajustement décidé
/// alors.
pub(super) fn attempts(
    db: &Connection,
    owner: &ProfileId,
    id: &CycleId,
) -> Result<Vec<(Attempt, Option<Adjustment>)>> {
    let mut statement = db.prepare(
        "SELECT r.day, r.rule_version, r.step, r.score,
             a.observed, a.percent, a.window_days, a.days
         FROM cycle_results r
         LEFT JOIN interval_adjustments a ON a.profile_id = r.profile_id
             AND a.cycle_id = r.cycle_id AND a.cycle_version = r.cycle_version
         WHERE r.profile_id = ? AND r.cycle_id = ? ORDER BY r.cycle_version",
    )?;
    let mut rows = statement.query([owner.as_str(), id.as_str()])?;
    let mut attempts = Vec::new();
    while let Some(row) = rows.next()? {
        attempts.push((attempt(row, 0)?, adjustment(row, 4)?));
    }
    Ok(attempts)
}

/// Lit `day, rule_version, step, score` à partir de la colonne `from`.
pub(super) fn attempt(row: &rusqlite::Row<'_>, from: usize) -> Result<Attempt> {
    Ok(Attempt {
        date: day(row.get(from)?)?,
        step: step(row.get(from + 1)?, row.get(from + 2)?)?,
        score: Score::new(row.get(from + 3)?).map_err(|_| StoreError::Unreadable("score"))?,
    })
}

/// Lit `observed, percent, window_days, days` à partir de la colonne `from`, absents
/// ensemble.
pub(super) fn adjustment(
    row: &rusqlite::Row<'_>,
    from: usize,
) -> rusqlite::Result<Option<Adjustment>> {
    let Some(observed) = row.get(from)? else {
        return Ok(None);
    };
    Ok(Some(Adjustment {
        observed,
        percent: row.get(from + 1)?,
        window: row.get(from + 2)?,
        days: row.get(from + 3)?,
    }))
}

pub(super) fn card(db: &Connection, owner: &ProfileId, cycle: &Cycle) -> Result<Card> {
    let (chapter, course) = lineage(db, owner, &cycle.target)?;
    let subject = subjects::require(db, owner, &chapter.subject_id)?.details;
    Ok(Card {
        cycle_id: cycle.id.clone(),
        target: cycle.target.clone(),
        subject_name: subject.name,
        subject_icon: subject.icon,
        subject_color: subject.color,
        chapter_title: chapter.details.title,
        course_date: course.map(|c| c.details.date),
    })
}
