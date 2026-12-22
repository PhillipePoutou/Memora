use super::Error;
use crate::domain::{
    capacity::{Capacity, Impact, NaiveDate, Task, impact},
    profile::ProfileId,
};

/// Réglages enregistrés et leur version, à renvoyer pour les modifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapacitySettings {
    /// Zéro tant que rien n'a été enregistré.
    pub version: i64,
    pub capacity: Capacity,
}

/// Résultat d'une écriture soumise à une version attendue.
#[derive(Debug, PartialEq)]
pub enum CapacityUpdate {
    Done(CapacitySettings),
    Missing,
    Stale,
}

/// Stockage des plafonds. Chaque écriture est atomique et ne touche à aucune
/// tâche.
pub trait Capacities {
    type Error;
    /// `None` si le profil n'existe pas.
    fn load_capacity(&self, id: &ProfileId) -> Result<Option<CapacitySettings>, Self::Error>;
    fn save_capacity(
        &self,
        id: &ProfileId,
        version: i64,
        capacity: &Capacity,
    ) -> Result<CapacityUpdate, Self::Error>;
}

pub fn settings<S: Capacities>(
    store: &S,
    id: &ProfileId,
) -> Result<CapacitySettings, Error<S::Error>> {
    store
        .load_capacity(id)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Impact d'un ajustement sur les tâches fournies, sans rien écrire. `version`
/// est celle des réglages modifiés.
pub fn preview<S: Capacities>(
    store: &S,
    id: &ProfileId,
    version: i64,
    proposed: &Capacity,
    tasks: &[Task],
    today: NaiveDate,
) -> Result<Vec<Impact>, Error<S::Error>> {
    let current = settings(store, id)?;
    if current.version != version {
        return Err(Error::Conflict);
    }
    Ok(impact(&current.capacity, proposed, tasks, today))
}

pub fn save<S: Capacities>(
    store: &S,
    id: &ProfileId,
    version: i64,
    capacity: &Capacity,
) -> Result<CapacitySettings, Error<S::Error>> {
    match store
        .save_capacity(id, version, capacity)
        .map_err(Error::Storage)?
    {
        CapacityUpdate::Done(settings) => Ok(settings),
        CapacityUpdate::Missing => Err(Error::NotFound),
        CapacityUpdate::Stale => Err(Error::Conflict),
    }
}
