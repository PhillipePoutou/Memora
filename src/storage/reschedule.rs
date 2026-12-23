use super::{
    Result, Store, StoreError, capacity,
    courses::{day, lineage, read, require},
    engine::context,
    priority::next_exam,
    redistribution::{deadline, pending_moves, shift},
};
use crate::{
    domain::{
        cycle::{Cycle, CycleId, CycleState},
        profile::{Invalid, ProfileId},
        redistribution::Origin,
        reschedule::{Postponement, Preview, Request, preview},
    },
    usecases::{
        courses::Write,
        reschedule::{Outcome, Reschedules},
    },
};
use chrono::NaiveDate;
use rusqlite::{Connection, params};

impl Reschedules for Store {
    type Error = StoreError;

    fn preview_move(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        to: NaiveDate,
        today: NaiveDate,
    ) -> Result<Write<Preview>> {
        let tx = self.reading()?;
        let Some(cycle) = read::<Cycle>(&tx, owner, cycle.as_str())? else {
            return Ok(Write::Missing);
        };
        looked(&tx, owner, cycle, to, today)
    }

    fn move_review(
        &self,
        owner: &ProfileId,
        shown: &Preview,
        overrule: bool,
        today: NaiveDate,
    ) -> Result<Write<Outcome>> {
        self.committed(|db| {
            let id = &shown.cycle_id;
            let Some(cycle) = read::<Cycle>(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if cycle.version != shown.version {
                return Ok(Write::Stale);
            }
            let current = done!(looked(db, owner, cycle, shown.to, today));
            if current != *shown {
                return Ok(Write::Done(Outcome::Outdated(current)));
            }
            if !current.conflicts.is_empty() && !overrule {
                return Ok(Write::Refused(Invalid::UnconfirmedConflicts));
            }
            let origin = Origin::Manual;
            if !shift(db, owner, id, current.version, current.to, origin)? {
                return Err(StoreError::Unreadable("cycle à déplacer"));
            }
            Ok(Write::Done(Outcome::Moved))
        })
    }

    fn undo_move(&self, owner: &ProfileId, id: &CycleId, version: i64) -> Result<Write<Cycle>> {
        self.committed(|db| {
            let Some(cycle) = read::<Cycle>(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if cycle.version != version {
                return Ok(Write::Stale);
            }
            if cycle.state != CycleState::Active {
                return Ok(Write::Refused(Invalid::FinishedCycle));
            }
            let Some(last) = pending_moves(db, owner, id)?.pop() else {
                return Ok(Write::Refused(Invalid::NothingToUndo));
            };
            if started(db, owner, &cycle)? {
                return Ok(Write::Refused(Invalid::StartedReview));
            }
            db.execute(
                "DELETE FROM review_moves
                 WHERE profile_id = ? AND cycle_id = ? AND cycle_version = ?",
                params![owner.as_str(), id.as_str(), last.cycle_version],
            )?;
            db.execute(
                "UPDATE cycles SET due_day = ?, version = version + 1
                 WHERE profile_id = ? AND id = ?",
                params![last.from.to_string(), owner.as_str(), id.as_str()],
            )?;
            require(db, owner, id.as_str()).map(Write::Done)
        })
    }

    fn load_postponement(
        &self,
        owner: &ProfileId,
        id: &CycleId,
    ) -> Result<Option<Option<Postponement>>> {
        let tx = self.reading()?;
        let Some(cycle) = read::<Cycle>(&tx, owner, id.as_str())? else {
            return Ok(None);
        };
        let moves = pending_moves(&tx, owner, id)?;
        let found = cycle.due.zip(moves.first().zip(moves.last()));
        Ok(Some(found.map(|(date, (first, last))| Postponement {
            version: cycle.version,
            engine: first.from,
            date,
            origin: last.origin,
            previous: last.from,
        })))
    }
}

/// Le score de la séance attendue est confirmé : la déplacer le perdrait.
fn started(db: &Connection, owner: &ProfileId, cycle: &Cycle) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM reviews WHERE profile_id = ? AND cycle_id = ?
             AND cycle_version = ? AND score IS NOT NULL)",
        params![owner.as_str(), cycle.id.as_str(), cycle.version],
        |r| r.get(0),
    )?)
}

/// L'aperçu, lu dans la transaction `db`.
pub(super) fn looked(
    db: &Connection,
    owner: &ProfileId,
    cycle: Cycle,
    to: NaiveDate,
    today: NaiveDate,
) -> Result<Write<Preview>> {
    // Un cycle fini n'a ni date ni déplacement à lire.
    let Some(due) = cycle.due else {
        return Ok(Write::Refused(Invalid::FinishedCycle));
    };
    let settings = capacity::read(db, owner)?.ok_or(StoreError::Unreadable("plafonds"))?;
    let chapter = lineage(db, owner, &cycle.target)?.0;
    let last: Option<String> = db.query_row(
        "SELECT max(day) FROM cycle_results WHERE profile_id = ? AND cycle_id = ?",
        [owner.as_str(), cycle.id.as_str()],
        |r| r.get(0),
    )?;
    // Seuls comptent le contrôle et l'échéance que la date prévue précède encore.
    let from = due.max(today);
    let request = Request {
        today,
        to,
        engine: pending_moves(db, owner, &cycle.id)?
            .first()
            .map_or(due, |first| first.from),
        capacity: settings.capacity,
        capacity_version: settings.version,
        load: context(db, owner, &cycle, today)?.load,
        exam: next_exam(db, owner, chapter.id.as_str(), from)?,
        deadline: deadline(db, owner, &cycle, from)?,
        last_review: last.map(day).transpose()?,
        started: started(db, owner, &cycle)?,
        cycle,
    };
    Ok(match preview(request) {
        Ok(preview) => Write::Done(preview),
        Err(cause) => Write::Refused(cause),
    })
}
