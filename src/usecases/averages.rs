//! Moyennes affichées dans « Statistiques ». Rien n'est enregistré : elles sont
//! recalculées depuis les notes à chaque lecture.
use super::{Error, courses, exams::Exams, profiles, profiles::Profiles, subjects::Subjects};
use crate::domain::{
    average::{ComputedAverages, Period, computed},
    profile::ProfileId,
};
use chrono::NaiveDate;

/// Moyennes et série datée de la durée `period` qui se termine le jour `until`.
/// Sans `until`, c'est le jour du profil à l'instant `now_utc` (secondes Unix,
/// données par le client). Faire glisser la courbe, c'est changer `until`.
pub fn averages<S, E>(
    store: &S,
    owner: &ProfileId,
    period: Period,
    until: Option<NaiveDate>,
    now_utc: i64,
) -> Result<ComputedAverages, Error<E>>
where
    S: Exams<Error = E> + Subjects<Error = E> + Profiles<Error = E>,
{
    let until = match until {
        Some(day) => day,
        None => profiles::today(store, owner, now_utc)?,
    };
    courses::storable(until)?;
    // Toutes les évaluations, pour connaître les limites d'un glissement.
    let (first, last) = (day(1, 1, 1), day(9999, 12, 31));
    let exams = store
        .list_exams(owner, first, last)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    // Lues après : une matière ne se supprime pas, aucune note n'est orpheline.
    let subjects = store
        .list_subjects(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    Ok(computed(&exams, &subjects, period.ending(until)))
}

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("date valide")
}
