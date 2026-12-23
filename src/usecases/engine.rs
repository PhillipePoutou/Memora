//! Faire avancer un cycle après une séance.
use super::{
    Error,
    courses::{self, Courses, Write},
    profiles::{self, Profiles},
};
use chrono::NaiveDate;

use crate::domain::{
    cycle::{Cycle, CycleId},
    engine::{Adjustment, Attempt, Context, Reason, Score, Transition, next_step},
    profile::ProfileId,
};

pub trait Engine {
    type Error;
    /// Enregistre ensemble le résultat et la nouvelle position du cycle, si
    /// `version` est encore la version courante de celui-ci.
    fn save_transition(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        version: i64,
        transition: &Transition,
    ) -> Result<Write<Cycle>, Self::Error>;
    /// Du plus ancien au plus récent, `None` si le cycle n'existe pas.
    fn list_attempts(
        &self,
        owner: &ProfileId,
        id: &CycleId,
    ) -> Result<Option<Vec<Attempt>>, Self::Error>;
    /// Essais de la matière du cycle et charge des autres cycles au jour `today`,
    /// `None` si le cycle n'existe pas.
    fn load_context(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        today: NaiveDate,
    ) -> Result<Option<Context>, Self::Error>;
}

/// Le cycle après une séance, et pourquoi il en est là.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advanced {
    pub cycle: Cycle,
    pub reason: Reason,
    /// Pourquoi l'intervalle a cette longueur, pour un palier validé.
    pub adjustment: Option<Adjustment>,
}

/// Valide la révision attendue d'un cycle. La séance est datée du jour du profil
/// à l'instant `now_utc` (secondes Unix, données par le client). `version` est
/// celle du cycle affiché : la même validation envoyée deux fois est un conflit.
pub fn complete_step<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
    version: i64,
    now_utc: i64,
    score: Score,
) -> Result<Advanced, Error<E>>
where
    S: Engine<Error = E> + Courses<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let cycle = courses::cycle(store, owner, id)?;
    if cycle.version != version {
        return Err(Error::Conflict);
    }
    // Lu avant le verrou d'écriture : une révision d'un autre cycle terminée entre
    // les deux n'est pas vue. Une séance (`finish_review`) décide sous le verrou.
    let context = store.load_context(owner, id, today);
    let context = context.map_err(Error::Storage)?.ok_or(Error::NotFound)?;
    let transition =
        next_step(&cycle, today, score, &context.profile, &context.load).map_err(Error::Invalid)?;
    if let Some(next) = &transition.next {
        courses::storable(next.due)?;
    }
    let cycle = courses::written(store.save_transition(owner, id, version, &transition))?;
    Ok(Advanced {
        cycle,
        reason: transition.reason,
        adjustment: transition.adjustment,
    })
}

/// Résultats d'un cycle, du plus ancien au plus récent.
pub fn attempts<S: Engine>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
) -> Result<Vec<Attempt>, Error<S::Error>> {
    let attempts = store.list_attempts(owner, id).map_err(Error::Storage)?;
    attempts.ok_or(Error::NotFound)
}
