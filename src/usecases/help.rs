//! Aide pédagogique proposée dans la séance d'un J. Lecture seule : la refuser ne
//! demande aucun appel.
use super::{
    Error,
    courses::{self, Write},
};
use crate::domain::{help::Help, profile::ProfileId, review::ReviewId};

pub trait Helps {
    type Error;

    /// `None` si la séance n'est pas le troisième échec de suite de son cycle.
    /// Refusée avant le score ; périmée si le cycle a avancé sans la séance.
    fn load_help(
        &self,
        owner: &ProfileId,
        review: &ReviewId,
    ) -> Result<Write<Option<Help>>, Self::Error>;
}

/// Aide à proposer dans cette séance, à demander après l'auto-évaluation. La
/// proposition reste due à la même séance, reprise ou terminée ; les notions et
/// les cartes sont lues à leur état actuel.
pub fn for_review<S: Helps>(
    store: &S,
    owner: &ProfileId,
    review: &ReviewId,
) -> Result<Option<Help>, Error<S::Error>> {
    courses::written(store.load_help(owner, review))
}
