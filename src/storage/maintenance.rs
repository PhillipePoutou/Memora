use super::{
    Result, Store, StoreError,
    archives::select,
    courses::{add_cycle, read},
};
use crate::{
    domain::{
        archive::{Filter, Reactivation},
        cycle::{Cycle, CycleId, CycleState},
        engine::RuleVersion,
        profile::ProfileId,
    },
    usecases::{courses::Write, maintenance::Maintenance},
};
use chrono::NaiveDate;
use rusqlite::params;

impl Maintenance for Store {
    type Error = StoreError;

    fn insert_maintenance(
        &self,
        owner: &ProfileId,
        request: &Reactivation,
        today: NaiveDate,
    ) -> Result<Write<Cycle>> {
        self.committed(|db| {
            let found = select(db, owner, Some(&request.cycle_id), &Filter::default())?.pop();
            let Some(finished) = found else {
                return Ok(Write::Missing);
            };
            if finished.cycle.version != request.version {
                return Ok(Write::Stale);
            }
            // La cible vient du J fini, pas de la demande.
            add_cycle(
                db,
                owner,
                &finished.cycle.target,
                today,
                RuleVersion::MAINTENANCE,
            )
        })
    }

    fn replace_with_learning(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        version: i64,
        today: NaiveDate,
    ) -> Result<Write<Cycle>> {
        self.committed(|db| {
            let Some(cycle) = read::<Cycle>(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if cycle.version != version || cycle.state != CycleState::Active {
                return Ok(Write::Stale);
            }
            db.execute(
                "UPDATE cycles SET state = 'archived', lost_step = NULL, due_day = NULL,
                     version = version + 1
                 WHERE profile_id = ? AND id = ?",
                params![owner.as_str(), id.as_str()],
            )?;
            add_cycle(db, owner, &cycle.target, today, RuleVersion::CURRENT)
        })
    }
}
