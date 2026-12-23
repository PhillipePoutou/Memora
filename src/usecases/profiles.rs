use super::{Error, courses::storable};
use crate::domain::profile::{
    Invalid, Profile, ProfileDetails, ProfileId, ProfileSummary, ProgramPeriod,
};
use chrono::NaiveDate;

/// Résultat d'une écriture soumise à une version attendue.
#[derive(Debug, PartialEq)]
pub enum Update {
    Done(Profile),
    Missing,
    Stale,
}

/// Stockage des profils. Chaque écriture est atomique.
pub trait Profiles {
    type Error;
    fn insert(&self, details: &ProfileDetails) -> Result<Profile, Self::Error>;
    fn load(&self, id: &ProfileId) -> Result<Option<Profile>, Self::Error>;
    /// Du plus ancien au plus récent. Un profil illisible y figure aussi, sans
    /// empêcher d'ouvrir les autres.
    fn list(&self) -> Result<Vec<ProfileSummary>, Self::Error>;
    /// Remplace les informations si `version` est encore la version courante.
    /// Un programme différent s'ajoute à l'historique sans effacer le précédent.
    fn update(
        &self,
        id: &ProfileId,
        version: i64,
        details: &ProfileDetails,
    ) -> Result<Update, Self::Error>;
    /// Du plus ancien au programme actuel, `None` si le profil n'existe pas.
    fn program_history(&self, id: &ProfileId) -> Result<Option<Vec<ProgramPeriod>>, Self::Error>;
    /// Profil ouvert en dernier, à charger ensuite avec `load`.
    fn active(&self) -> Result<Option<ProfileId>, Self::Error>;
    /// Rend `None`, sans rien changer, si le profil n'existe pas.
    fn activate(&self, id: &ProfileId) -> Result<Option<Profile>, Self::Error>;
}

/// Date civile du profil à l'instant `now_utc`, en secondes Unix.
pub(super) fn today<S: Profiles>(
    store: &S,
    id: &ProfileId,
    now_utc: i64,
) -> Result<NaiveDate, Error<S::Error>> {
    let profile = store.load(id).map_err(Error::Storage)?;
    let zone = profile.ok_or(Error::NotFound)?.details.time_zone;
    let today = zone.date_at(now_utc).ok_or(Error::Invalid(Invalid::Date))?;
    storable(today)?;
    Ok(today)
}

/// Crée un profil local, sans compte ni réseau. Il ne devient pas actif tout seul.
pub fn create<S: Profiles>(store: &S, details: ProfileDetails) -> Result<Profile, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    if details.program.is_none() {
        return Err(Error::Invalid(Invalid::MissingProgram));
    }
    store.insert(&details).map_err(Error::Storage)
}

/// Corrige un profil, y compris son niveau. `version` est celle qui a été lue.
pub fn update<S: Profiles>(
    store: &S,
    id: &ProfileId,
    version: i64,
    details: ProfileDetails,
) -> Result<Profile, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    if details.program.is_none() {
        // Un ancien profil sans niveau reste modifiable, un niveau connu ne s'efface pas.
        let current = store.load(id).map_err(Error::Storage)?;
        if current.is_some_and(|p| p.details.program.is_some()) {
            return Err(Error::Invalid(Invalid::MissingProgram));
        }
    }
    match store
        .update(id, version, &details)
        .map_err(Error::Storage)?
    {
        Update::Done(profile) => Ok(profile),
        Update::Missing => Err(Error::NotFound),
        Update::Stale => Err(Error::Conflict),
    }
}

/// Programmes suivis, du plus ancien à l'actuel.
pub fn program_history<S: Profiles>(
    store: &S,
    id: &ProfileId,
) -> Result<Vec<ProgramPeriod>, Error<S::Error>> {
    store
        .program_history(id)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Change de profil actif. Le choix est retrouvé au prochain lancement.
pub fn switch<S: Profiles>(store: &S, id: &ProfileId) -> Result<Profile, Error<S::Error>> {
    store
        .activate(id)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}
