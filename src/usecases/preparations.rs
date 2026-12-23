//! Préparations avant un contrôle : proposer, écrire ce que l'élève accepte, marquer
//! faite. Aucune de ces fonctions ne touche à un cycle, à un cours ou à un résultat.
//!
//! Refuser, c'est ne pas appeler `accept`. Corriger, annuler ou retirer le contrôle
//! (`usecases::exams`) retire aussitôt les préparations hors des jours qui le précèdent ; après
//! un changement de date, `preview` propose les nouveaux jours. Les préparations d'une
//! période sont dans `usecases::planning::view`.
use super::{
    Error,
    courses::{Write, written},
    profiles::{self, Profiles},
};
use crate::domain::{
    exam::ExamId,
    preparation::{Preparation, PreparationId, Proposal},
    profile::ProfileId,
};
use chrono::NaiveDate;

/// Suite d'une acceptation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Préparations du contrôle après l'écriture, faites ou non, par date.
    Applied(Vec<Preparation>),
    /// Le contrôle, la charge, un plafond ou le jour a changé : rien n'est écrit. La
    /// proposition recalculée est à montrer à la place.
    Outdated(Proposal),
}

pub trait Preparations {
    type Error;

    /// Proposition au jour `today`, sans rien écrire. `None` si le contrôle n'existe
    /// pas.
    fn propose_preparations(
        &self,
        owner: &ProfileId,
        exam: &ExamId,
        today: NaiveDate,
    ) -> Result<Option<Proposal>, Self::Error>;
    /// Recalcule la proposition et l'applique si elle est identique, dans une seule
    /// transaction verrouillée.
    fn apply_preparations(
        &self,
        owner: &ProfileId,
        proposal: &Proposal,
        today: NaiveDate,
    ) -> Result<Write<Outcome>, Self::Error>;
    /// Par date. `None` si le contrôle n'existe pas.
    fn list_preparations(
        &self,
        owner: &ProfileId,
        exam: &ExamId,
    ) -> Result<Option<Vec<Preparation>>, Self::Error>;
    /// Marque faite le jour `today`. Déjà faite, elle est rendue telle quelle.
    fn complete_preparation(
        &self,
        owner: &ProfileId,
        id: &PreparationId,
        today: NaiveDate,
    ) -> Result<Write<Preparation>, Self::Error>;
}

/// Ce qui est proposé pour un contrôle au jour du profil à l'instant `now_utc`
/// (secondes Unix, données par le client).
pub fn preview<S, E>(
    store: &S,
    owner: &ProfileId,
    exam: &ExamId,
    now_utc: i64,
) -> Result<Proposal, Error<E>>
where
    S: Preparations<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let proposal = store.propose_preparations(owner, exam, today);
    proposal.map_err(Error::Storage)?.ok_or(Error::NotFound)
}

/// Accepte en entier la proposition affichée.
pub fn accept<S, E>(
    store: &S,
    owner: &ProfileId,
    proposal: &Proposal,
    now_utc: i64,
) -> Result<Outcome, Error<E>>
where
    S: Preparations<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    written(store.apply_preparations(owner, proposal, today))
}

/// Préparations d'un contrôle, faites ou non.
pub fn for_exam<S: Preparations>(
    store: &S,
    owner: &ProfileId,
    exam: &ExamId,
) -> Result<Vec<Preparation>, Error<S::Error>> {
    let found = store.list_preparations(owner, exam);
    found.map_err(Error::Storage)?.ok_or(Error::NotFound)
}

/// Préparation faite, en avance ou en retard s'il le faut. Le J du même chapitre, s'il
/// est prévu ce jour, reste à faire. Refusée dès le jour du contrôle.
pub fn complete<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &PreparationId,
    now_utc: i64,
) -> Result<Preparation, Error<E>>
where
    S: Preparations<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    written(store.complete_preparation(owner, id, today))
}
