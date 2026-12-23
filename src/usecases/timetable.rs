//! Emploi du temps : créneaux, semaines A et B, exceptions et vues jour et semaine.
use super::{
    Error,
    courses::{self, Write},
};
use crate::domain::{
    profile::ProfileId,
    timetable::{
        Change, Day, Slot, SlotDetails, SlotId, Timetable, WeekCalendar, WeekLetter, monday_of,
    },
};
use chrono::{Days, NaiveDate};

/// Stockage de l'emploi du temps. Chaque écriture est atomique et ne modifie ni
/// cours, ni cycle, ni évaluation. Un créneau ou une matière d'un autre profil est
/// introuvable.
pub trait Timetables {
    type Error;

    /// Enregistre une saisie manuelle.
    fn insert_slot(
        &self,
        owner: &ProfileId,
        details: &SlotDetails,
    ) -> Result<Write<Slot>, Self::Error>;
    fn load_slot(&self, owner: &ProfileId, id: &SlotId) -> Result<Option<Slot>, Self::Error>;
    /// Créneaux du profil, par ordre de saisie. `None` si le profil n'existe pas.
    fn list_slots(&self, owner: &ProfileId) -> Result<Option<Vec<Slot>>, Self::Error>;
    /// Refuse de laisser une exception hors de la récurrence.
    fn update_slot(
        &self,
        owner: &ProfileId,
        id: &SlotId,
        version: i64,
        details: &SlotDetails,
    ) -> Result<Write<Slot>, Self::Error>;
    /// Retire le créneau et ses exceptions, rien d'autre.
    fn delete_slot(
        &self,
        owner: &ProfileId,
        id: &SlotId,
        version: i64,
    ) -> Result<Write<()>, Self::Error>;
    /// Pose, remplace ou retire (`None`) l'exception d'une date de la récurrence.
    fn save_exception(
        &self,
        owner: &ProfileId,
        id: &SlotId,
        version: i64,
        occurrence: NaiveDate,
        change: Option<&Change>,
    ) -> Result<Write<Slot>, Self::Error>;
    fn load_weeks(&self, owner: &ProfileId) -> Result<Option<WeekCalendar>, Self::Error>;
    /// Pose, remplace ou retire (`None`) le repère de la semaine d'une date.
    /// Refuse de laisser une exception hors de sa récurrence.
    fn save_week(
        &self,
        owner: &ProfileId,
        date: NaiveDate,
        letter: Option<WeekLetter>,
    ) -> Result<Write<WeekCalendar>, Self::Error>;
    /// Instantané cohérent, avec les évaluations des deux jours inclus.
    fn load_timetable(
        &self,
        owner: &ProfileId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Option<Timetable>, Self::Error>;
}

fn checked<E>(details: SlotDetails) -> Result<SlotDetails, Error<E>> {
    courses::storable(details.first)?;
    if let Some(last) = details.last {
        courses::storable(last)?;
    }
    details.normalized().map_err(Error::Invalid)
}

pub fn create_slot<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    details: SlotDetails,
) -> Result<Slot, Error<S::Error>> {
    let details = checked(details)?;
    courses::written(store.insert_slot(owner, &details))
}

pub fn slot<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    id: &SlotId,
) -> Result<Slot, Error<S::Error>> {
    store
        .load_slot(owner, id)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

pub fn slots<S: Timetables>(store: &S, owner: &ProfileId) -> Result<Vec<Slot>, Error<S::Error>> {
    store
        .list_slots(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Corrige la récurrence, toutes les semaines passées comprises. Pour changer à
/// partir d'un jour, donner une fin au créneau et en créer un autre.
pub fn update_slot<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    id: &SlotId,
    version: i64,
    details: SlotDetails,
) -> Result<Slot, Error<S::Error>> {
    let details = checked(details)?;
    courses::written(store.update_slot(owner, id, version, &details))
}

pub fn delete_slot<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    id: &SlotId,
    version: i64,
) -> Result<(), Error<S::Error>> {
    courses::written(store.delete_slot(owner, id, version))
}

/// Annule ou déplace le cours d'une seule date.
pub fn change<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    id: &SlotId,
    version: i64,
    occurrence: NaiveDate,
    change: Change,
) -> Result<Slot, Error<S::Error>> {
    courses::storable(occurrence)?;
    if let Change::Moved { date, .. } = change {
        courses::storable(date)?;
    }
    let change = change.normalized();
    courses::written(store.save_exception(owner, id, version, occurrence, Some(&change)))
}

/// Retire l'exception d'une date : le cours redevient celui de la récurrence.
pub fn restore<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    id: &SlotId,
    version: i64,
    occurrence: NaiveDate,
) -> Result<Slot, Error<S::Error>> {
    courses::storable(occurrence)?;
    courses::written(store.save_exception(owner, id, version, occurrence, None))
}

pub fn weeks<S: Timetables>(store: &S, owner: &ProfileId) -> Result<WeekCalendar, Error<S::Error>> {
    store
        .load_weeks(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Déclare la lettre de la semaine d'une date, ou retire ce repère.
pub fn set_week<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    date: NaiveDate,
    letter: Option<WeekLetter>,
) -> Result<WeekCalendar, Error<S::Error>> {
    courses::storable(date)?;
    courses::written(store.save_week(owner, date, letter))
}

pub fn day<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    date: NaiveDate,
) -> Result<Day, Error<S::Error>> {
    Ok(read(store, owner, date, date)?.day(date))
}

/// Les sept jours, du lundi au dimanche, de la semaine d'une date.
pub fn week<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    date: NaiveDate,
) -> Result<Vec<Day>, Error<S::Error>> {
    courses::storable(date)?;
    let monday = monday_of(date);
    let days: Vec<NaiveDate> = (0..7).map(|n| monday + Days::new(n)).collect();
    let timetable = read(store, owner, days[0], days[6])?;
    Ok(days.into_iter().map(|day| timetable.day(day)).collect())
}

fn read<S: Timetables>(
    store: &S,
    owner: &ProfileId,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Timetable, Error<S::Error>> {
    courses::storable(from)?;
    courses::storable(to)?;
    store
        .load_timetable(owner, from, to)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}
