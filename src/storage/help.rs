use super::{Result, Store, StoreError, courses::require, planning, review, supports};
use crate::{
    domain::{
        cycle::Cycle,
        help::{self, Help},
        profile::{Invalid, ProfileId},
        review::ReviewId,
        support::Kind,
    },
    usecases::{courses::Write, help::Helps},
};
use rusqlite::params;

impl Helps for Store {
    type Error = StoreError;

    fn load_help(&self, owner: &ProfileId, id: &ReviewId) -> Result<Write<Option<Help>>> {
        let tx = self.reading()?;
        let Some(stored) = review::load(&tx, owner, id.as_str())? else {
            return Ok(Write::Missing);
        };
        let session = stored.review;
        let Some(score) = session.score else {
            return Ok(Write::Refused(Invalid::MissingRecallScore));
        };
        let cycle: Cycle = require(&tx, owner, session.cycle_id.as_str())?;
        if !session.finished && cycle.version != stored.cycle_version {
            return Ok(Write::Stale);
        }
        // Les séances jusqu'à celle-ci, la plus récente d'abord. Tant qu'elle
        // n'est pas terminée, son résultat n'est pas encore écrit.
        let mut statement = tx.prepare(
            "SELECT day, rule_version, step, score FROM cycle_results
             WHERE profile_id = ? AND cycle_id = ? AND cycle_version <= ?
             ORDER BY cycle_version DESC",
        )?;
        let mut rows = statement.query(params![
            owner.as_str(),
            cycle.id.as_str(),
            stored.cycle_version
        ])?;
        let mut attempts = Vec::new();
        if !session.finished {
            attempts.push((cycle.step, score));
        }
        while let Some(row) = rows.next()? {
            let attempt = planning::attempt(row, 0)?;
            attempts.push((attempt.step, attempt.score));
        }
        if !help::is_offered(attempts) {
            return Ok(Write::Done(None));
        }
        let fragile = session.targeted().into_iter().cloned().collect();
        let mut cards = supports::reachable(&tx, owner, &cycle)?;
        cards.retain(|s| supports::kind_of(&s.face) == Kind::Card);
        Ok(Write::Done(Some(Help { fragile, cards })))
    }
}
