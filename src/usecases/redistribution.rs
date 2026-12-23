//! Surcharge : proposer de déplacer des J, puis appliquer ce que l'élève accepte.
//!
//! Refuser, c'est ne pas appeler `accept` : la proposition n'est enregistrée nulle
//! part et rien ne change.
use super::{
    Error,
    profiles::{self, Profiles},
};
use crate::domain::{
    cycle::CycleId,
    profile::ProfileId,
    redistribution::{Moved, Proposal},
};
use chrono::NaiveDate;

/// Suite d'une acceptation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Tous les déplacements proposés sont enregistrés.
    Applied,
    /// La charge, un plafond, une protection ou le jour a changé : rien n'est
    /// écrit. La proposition recalculée est à montrer à la place.
    Outdated(Proposal),
}

pub trait Redistributions {
    type Error;

    /// Proposition au jour `today`, sans rien écrire.
    fn propose(&self, owner: &ProfileId, today: NaiveDate) -> Result<Proposal, Self::Error>;
    /// Recalcule la proposition et l'applique si elle est identique, dans une seule
    /// transaction verrouillée.
    fn apply(
        &self,
        owner: &ProfileId,
        proposal: &Proposal,
        today: NaiveDate,
    ) -> Result<Outcome, Self::Error>;
    /// Du plus ancien au plus récent, `None` si le cycle n'existe pas.
    fn list_moves(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
    ) -> Result<Option<Vec<Moved>>, Self::Error>;
}

/// Ce qui est proposé au jour du profil à l'instant `now_utc` (secondes Unix,
/// données par le client). `Proposal::is_empty` : aucune surcharge.
pub fn preview<S, E>(store: &S, owner: &ProfileId, now_utc: i64) -> Result<Proposal, Error<E>>
where
    S: Redistributions<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    store.propose(owner, today).map_err(Error::Storage)
}

/// Accepte en entier la proposition affichée. Ses conflits restent à trancher.
pub fn accept<S, E>(
    store: &S,
    owner: &ProfileId,
    proposal: &Proposal,
    now_utc: i64,
) -> Result<Outcome, Error<E>>
where
    S: Redistributions<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let applied = store.apply(owner, proposal, today);
    applied.map_err(Error::Storage)
}

/// Déplacements d'un cycle, pour montrer la date initiale d'un J reporté.
pub fn moves<S: Redistributions>(
    store: &S,
    owner: &ProfileId,
    cycle: &CycleId,
) -> Result<Vec<Moved>, Error<S::Error>> {
    let moves = store.list_moves(owner, cycle).map_err(Error::Storage)?;
    moves.ok_or(Error::NotFound)
}
