//! Déplacement volontaire d'un J : aperçu, confirmation, annulation.
//!
//! Renoncer, c'est ne pas appeler `confirm` : l'aperçu n'est enregistré nulle part.
use super::{
    Error,
    courses::{self, Write},
    profiles::{self, Profiles},
};
use crate::domain::{
    cycle::{Cycle, CycleId},
    profile::ProfileId,
    reschedule::{Postponement, Preview},
};
use chrono::NaiveDate;

/// Suite d'une confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Le J est à la date choisie.
    Moved,
    /// La charge, un plafond, un contrôle ou le jour a changé : rien n'est écrit.
    /// Le nouvel aperçu est à montrer à la place.
    Outdated(Preview),
}

pub trait Reschedules {
    type Error;

    /// Aperçu au jour `today`, sans rien écrire.
    fn preview_move(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        to: NaiveDate,
        today: NaiveDate,
    ) -> Result<Write<Preview>, Self::Error>;
    /// Recalcule l'aperçu et déplace le J s'il est identique, dans une seule
    /// transaction verrouillée. `overrule` : l'élève a lu les conflits et passe
    /// outre.
    fn move_review(
        &self,
        owner: &ProfileId,
        preview: &Preview,
        overrule: bool,
        today: NaiveDate,
    ) -> Result<Write<Outcome>, Self::Error>;
    /// Rend la date quittée au dernier déplacement de la révision attendue et
    /// efface celui-ci, dans une seule transaction.
    fn undo_move(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        version: i64,
    ) -> Result<Write<Cycle>, Self::Error>;
    /// `None` si le cycle n'existe pas, `Some(None)` si sa révision attendue n'a
    /// pas été déplacée.
    fn load_postponement(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
    ) -> Result<Option<Option<Postponement>>, Self::Error>;
}

/// Ce que donnerait le déplacement au jour du profil à l'instant `now_utc`
/// (secondes Unix, données par le client). `Preview::conflicts` vide : rien à
/// signaler.
pub fn preview<S, E>(
    store: &S,
    owner: &ProfileId,
    cycle: &CycleId,
    to: NaiveDate,
    now_utc: i64,
) -> Result<Preview, Error<E>>
where
    S: Reschedules<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    courses::written(store.preview_move(owner, cycle, to, today))
}

/// Applique l'aperçu affiché. Avec des conflits, `overrule` doit être vrai : il
/// n'est à passer qu'après l'avertissement.
pub fn confirm<S, E>(
    store: &S,
    owner: &ProfileId,
    preview: &Preview,
    overrule: bool,
    now_utc: i64,
) -> Result<Outcome, Error<E>>
where
    S: Reschedules<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    courses::written(store.move_review(owner, preview, overrule, today))
}

/// Annule le dernier déplacement. `version` est celle du cycle affiché.
pub fn undo<S: Reschedules>(
    store: &S,
    owner: &ProfileId,
    cycle: &CycleId,
    version: i64,
) -> Result<Cycle, Error<S::Error>> {
    courses::written(store.undo_move(owner, cycle, version))
}

/// Les déplacements de la révision attendue, pour montrer la date du moteur et
/// proposer l'annulation.
pub fn current<S: Reschedules>(
    store: &S,
    owner: &ProfileId,
    cycle: &CycleId,
) -> Result<Option<Postponement>, Error<S::Error>> {
    let found = store
        .load_postponement(owner, cycle)
        .map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}
