//! Départager deux résultats donnés au même J sur deux appareils (#44).
//!
//! Tant que l'élève n'a pas choisi, tout est gardé et la première suite reçue par le
//! service reste en vigueur. Le choix se fait aussi sans compte ni réseau.
use super::{
    Error,
    courses::{self, Write},
};
use crate::domain::{
    cycle::{Cycle, CycleId},
    profile::ProfileId,
    sync::Dispute,
};

pub trait Disputes {
    type Error;

    fn list_disputes(&self, owner: &ProfileId) -> Result<Vec<Dispute>, Self::Error>;
    /// Garde la suite `choice`, écarte les autres et recalcule la prochaine date, en une
    /// seule transaction.
    fn choose_line(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        version: i64,
        choice: &str,
    ) -> Result<Write<Cycle>, Self::Error>;
}

/// Cycles à départager, avec chaque résultat possible.
pub fn list<S: Disputes>(store: &S, owner: &ProfileId) -> Result<Vec<Dispute>, Error<S::Error>> {
    store.list_disputes(owner).map_err(Error::Storage)
}

/// Choix explicite de l'élève. `version` et `choice` viennent de la liste montrée :
/// `Conflict` si le cycle a changé depuis, il faut la montrer de nouveau.
pub fn choose<S: Disputes>(
    store: &S,
    owner: &ProfileId,
    cycle: &CycleId,
    version: i64,
    choice: &str,
) -> Result<Cycle, Error<S::Error>> {
    courses::written(store.choose_line(owner, cycle, version, choice))
}
