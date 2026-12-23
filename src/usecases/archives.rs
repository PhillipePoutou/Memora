//! Consulter les J finis, et préparer leur réactivation. Rien n'est écrit ici.
use super::{
    Error,
    courses::{self, Courses},
    engine::{self, Engine},
};
use crate::domain::{
    archive::{Archive, ArchivedCycle, Filter, Reactivation},
    cycle::{CycleId, CycleState},
    profile::{Invalid, ProfileId},
    review::ReviewId,
};

/// Lecture des J finis. Chaque accès porte le profil propriétaire.
pub trait Archives {
    type Error;

    /// Du plus récemment fini au plus ancien. Une matière ou un chapitre étranger
    /// au profil ne retient rien.
    fn list_archived(
        &self,
        owner: &ProfileId,
        filter: &Filter,
    ) -> Result<Vec<ArchivedCycle>, Self::Error>;
    /// `None` si le profil n'a pas de J fini de cet identifiant.
    fn load_archived(
        &self,
        owner: &ProfileId,
        id: &CycleId,
    ) -> Result<Option<ArchivedCycle>, Self::Error>;
    /// Séances terminées d'un cycle, de la plus ancienne à la plus récente.
    fn list_finished_reviews(
        &self,
        owner: &ProfileId,
        id: &CycleId,
    ) -> Result<Vec<ReviewId>, Self::Error>;
}

/// Contenu du dossier « J finis ».
pub fn list<S: Archives>(
    store: &S,
    owner: &ProfileId,
    filter: &Filter,
) -> Result<Vec<ArchivedCycle>, Error<S::Error>> {
    store.list_archived(owner, filter).map_err(Error::Storage)
}

/// Ouvre un J fini en lecture seule. Un cycle en cours n'en est pas un.
pub fn open<S, E>(store: &S, owner: &ProfileId, id: &CycleId) -> Result<Archive, Error<E>>
where
    S: Archives<Error = E> + Engine<Error = E>,
{
    let entry = store.load_archived(owner, id).map_err(Error::Storage)?;
    let entry = entry.ok_or(Error::NotFound)?;
    let attempts = engine::attempts(store, owner, id)?;
    let reviews = store
        .list_finished_reviews(owner, id)
        .map_err(Error::Storage)?;
    Ok(Archive {
        entry,
        attempts,
        reviews,
    })
}

/// Commande distincte de la consultation, à n'appeler que sur demande explicite
/// de l'élève. Refusée tant que la cible a un cycle en cours, celui-ci compris.
/// Un cycle qui n'est pas au dossier est introuvable. L'exécution
/// ([`maintenance::reactivate`](super::maintenance::reactivate)) le revérifie
/// dans sa transaction.
pub fn prepare_reactivation<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
) -> Result<Reactivation, Error<E>>
where
    S: Courses<Error = E> + Archives<Error = E>,
{
    let cycle = courses::cycle(store, owner, id)?;
    let followed = courses::cycles(store, owner, &cycle.target)?;
    if followed.iter().any(|c| c.state == CycleState::Active) {
        return Err(Error::Invalid(Invalid::ActiveCycle));
    }
    let entry = store.load_archived(owner, id).map_err(Error::Storage)?;
    entry.ok_or(Error::NotFound)?;
    Ok(Reactivation {
        cycle_id: cycle.id,
        target: cycle.target,
        version: cycle.version,
    })
}
