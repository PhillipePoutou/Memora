//! Planning, courbe d'un cycle et simulation. Lectures seules : rien ici n'écrit.
use super::{
    Error, courses,
    profiles::{self, Profiles},
};
use crate::domain::{
    cycle::{Cycle, CycleId},
    engine::{Adjustment, Attempt, Context, NextReview, Score},
    planning::{Card, Curve, Day, Simulation, View, days, days_ahead, place, points, projection},
    preparation::Scheduled,
    profile::ProfileId,
};
use chrono::NaiveDate;

/// Séances faites d'une période, cycles actifs et préparations d'un profil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Records {
    pub done: Vec<(Card, Attempt)>,
    pub open: Vec<(Card, Cycle)>,
    /// Faites dans la période, et toutes celles à faire.
    pub preparations: Vec<Scheduled>,
}

/// Un cycle, ses résultats et ce dont dépend sa suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    pub card: Card,
    pub cycle: Cycle,
    /// Du plus ancien au plus récent, avec l'ajustement décidé alors.
    pub attempts: Vec<(Attempt, Option<Adjustment>)>,
    pub context: Context,
}

/// Chaque lecture est cohérente et limitée au profil propriétaire.
pub trait Planning {
    type Error;

    /// Séances et préparations faites de `first` à `last` compris, tous les cycles
    /// actifs et toutes les préparations à faire.
    fn load_records(
        &self,
        owner: &ProfileId,
        first: NaiveDate,
        last: NaiveDate,
    ) -> Result<Records, Self::Error>;
    /// `today` est le jour des révisions en retard.
    fn load_history(
        &self,
        owner: &ProfileId,
        id: &CycleId,
        today: NaiveDate,
    ) -> Result<Option<History>, Self::Error>;
}

/// Jours de la vue qui contient `date`, au jour du profil à l'instant `now_utc`
/// (secondes Unix, données par le client).
pub fn view<S, E>(
    store: &S,
    owner: &ProfileId,
    view: View,
    date: NaiveDate,
    now_utc: i64,
) -> Result<Vec<Day>, Error<E>>
where
    S: Planning<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let (first, last) = view.bounds(date).map_err(Error::Invalid)?;
    let records = store
        .load_records(owner, first, last)
        .map_err(Error::Storage)?;
    let mut days = days(first, last, today, records.done, records.open);
    place(&mut days, today, records.preparations);
    Ok(days)
}

/// Prochaine révision de chaque cycle et préparations prévues après le jour du
/// profil, aussi loin qu'elles soient. Les jours sans J ni préparation sont absents.
pub fn upcoming<S, E>(store: &S, owner: &ProfileId, now_utc: i64) -> Result<Vec<Day>, Error<E>>
where
    S: Planning<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let records = store
        .load_records(owner, today, today)
        .map_err(Error::Storage)?;
    Ok(days_ahead(today, records.open, records.preparations))
}

fn history<S: Planning>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
    today: NaiveDate,
) -> Result<History, Error<S::Error>> {
    let history = store
        .load_history(owner, id, today)
        .map_err(Error::Storage)?;
    history.ok_or(Error::NotFound)
}

/// Courbe du cycle d'un J.
pub fn curve<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
    now_utc: i64,
) -> Result<Curve, Error<E>>
where
    S: Planning<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let History {
        card,
        cycle,
        attempts,
        context,
    } = history(store, owner, id, today)?;
    let points = points(&cycle, &attempts).map_err(Error::Invalid)?;
    let next = cycle.due.map(|due| NextReview {
        step: cycle.step,
        due,
        lost: cycle.lost,
    });
    let projection = projection(&cycle, next, today, &context);
    let late_days = next.map_or(0, |next| (today - next.due).num_days().max(0));
    Ok(Curve {
        card,
        points,
        next,
        late_days,
        projection,
    })
}

/// Ce que donnerait `score` pour la révision attendue, avec le calcul de la
/// validation. `date` absente vaut aujourd'hui, ou l'échéance si elle est à
/// venir. Une date passée, ou que la validation refuserait, est refusée.
pub fn simulate<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
    date: Option<NaiveDate>,
    score: Score,
    now_utc: i64,
) -> Result<Simulation, Error<E>>
where
    S: Planning<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let History { cycle, context, .. } = history(store, owner, id, today)?;
    let simulation = crate::domain::planning::simulate(&cycle, today, date, score, &context)
        .map_err(Error::Invalid)?;
    courses::storable(simulation.transition.attempt.date)?;
    if let Some(next) = &simulation.transition.next {
        courses::storable(next.due)?;
    }
    Ok(simulation)
}
