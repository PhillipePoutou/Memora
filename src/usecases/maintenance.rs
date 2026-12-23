//! Cycles d'entretien : réactiver un J fini, proposer d'anciens cours, et proposer
//! une reprise en apprentissage. Rien ne s'écrit sans demande de l'élève.
use super::{
    Error,
    archives::Archives,
    capacity::Capacities,
    courses::{self, Courses, Write},
    engine::{self, Engine},
    planning::Planning,
    profiles::{self, Profiles},
};
use crate::domain::{
    archive::{ArchivedCycle, Filter, Reactivation, is_free_day, past_years},
    cycle::{Cycle, CycleId, CycleState},
    help,
    profile::{Invalid, ProfileId},
};
use chrono::NaiveDate;

/// Écritures de l'entretien. Chacune est atomique et porte le profil propriétaire.
pub trait Maintenance {
    type Error;

    /// Ouvre un cycle d'entretien sur la cible d'un J fini, son J1 attendu
    /// `today`. Le J fini et son historique ne changent pas.
    fn insert_maintenance(
        &self,
        owner: &ProfileId,
        request: &Reactivation,
        today: NaiveDate,
    ) -> Result<Write<Cycle>, Self::Error>;
    /// Arrête le cycle d'entretien, sans le compter comme fini, et ouvre un cycle
    /// d'apprentissage sur la même cible, son J0 attendu `today`.
    fn replace_with_learning(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        version: i64,
        today: NaiveDate,
    ) -> Result<Write<Cycle>, Self::Error>;
}

/// Reprise en apprentissage proposée à l'élève. La refuser ne demande aucun appel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relearning {
    pub cycle_id: CycleId,
    /// Version du cycle d'entretien montrée à l'élève.
    pub version: i64,
}

/// Exécute une réactivation demandée par l'élève
/// ([`prepare_reactivation`](super::archives::prepare_reactivation)). La même
/// demande répétée est refusée : la cible a déjà son cycle.
pub fn reactivate<S, E>(
    store: &S,
    owner: &ProfileId,
    request: &Reactivation,
    now_utc: i64,
) -> Result<Cycle, Error<E>>
where
    S: Maintenance<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    courses::storable(today)?;
    courses::written(store.insert_maintenance(owner, request, today))
}

/// Anciens cours à proposer aujourd'hui, du plus anciennement fini au plus
/// récent. Vide un jour chargé, sauf `on_holiday`, que l'élève déclare. Lecture
/// seule : ignorer une proposition ne demande aucun appel.
pub fn suggestions<S, E>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
    on_holiday: bool,
) -> Result<Vec<ArchivedCycle>, Error<E>>
where
    S: Archives<Error = E> + Capacities<Error = E> + Planning<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let settings = store.load_capacity(owner).map_err(Error::Storage)?;
    let capacity = settings.ok_or(Error::NotFound)?.capacity;
    let records = store
        .load_records(owner, today, today)
        .map_err(Error::Storage)?;
    let reviews = records
        .open
        .iter()
        .filter(|(_, cycle)| cycle.due.is_some_and(|due| due <= today));
    // Une préparation à faire prend une place, comme un J (#19).
    let preparations = records.preparations.iter().filter(|scheduled| {
        let preparation = &scheduled.preparation;
        preparation.done.is_none() && preparation.day(today) == Some(today)
    });
    let due = reviews.count() + preparations.count();
    if !is_free_day(due, capacity.on(today), on_holiday) {
        return Ok(Vec::new());
    }
    let active = records.open.into_iter().map(|(_, c)| c.target).collect();
    let finished = store
        .list_archived(owner, &Filter::default())
        .map_err(Error::Storage)?;
    Ok(past_years(finished, &active, today))
}

/// Proposition à montrer pour ce cycle : seulement un entretien en cours, après
/// plusieurs échecs d'affilée.
pub fn relearning<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
) -> Result<Option<Relearning>, Error<E>>
where
    S: Courses<Error = E> + Engine<Error = E>,
{
    let cycle = courses::cycle(store, owner, id)?;
    if cycle.state != CycleState::Active || !cycle.step.rules().is_maintenance() {
        return Ok(None);
    }
    let attempts = engine::attempts(store, owner, id)?;
    let newest_first = attempts.iter().rev().map(|a| (a.step, a.score));
    Ok(
        help::suggests_relearning(newest_first).then_some(Relearning {
            cycle_id: cycle.id,
            version: cycle.version,
        }),
    )
}

/// Accepte une proposition de [`relearning`] : l'entretien s'arrête et le cours
/// repart d'un J0 aujourd'hui.
pub fn relearn<S, E>(
    store: &S,
    owner: &ProfileId,
    offer: &Relearning,
    now_utc: i64,
) -> Result<Cycle, Error<E>>
where
    S: Courses<Error = E> + Engine<Error = E> + Maintenance<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    courses::storable(today)?;
    match relearning(store, owner, &offer.cycle_id)? {
        Some(current) if current == *offer => {}
        Some(_) => return Err(Error::Conflict),
        // Un entretien déjà quitté n'est plus à la version montrée.
        None if courses::cycle(store, owner, &offer.cycle_id)?.version != offer.version => {
            return Err(Error::Conflict);
        }
        None => return Err(Error::Invalid(Invalid::NoRelearning)),
    }
    // Tout nouveau résultat change la version : la proposition reste vraie.
    courses::written(store.replace_with_learning(owner, &offer.cycle_id, offer.version, today))
}
