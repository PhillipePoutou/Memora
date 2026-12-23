//! Aide pédagogique proposée dans la séance d'un J. Lecture seule : la refuser ne
//! demande aucun appel.
use super::{
    Error,
    courses::{self, Write},
    group::{self, Groups},
    profiles::Profiles,
};
use crate::domain::{
    help::Help,
    profile::{Invalid, ProfileId},
    review::ReviewId,
};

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
/// les cartes sont lues à leur état actuel. Ses notions et ses cartes attendent,
/// comme les supports, les scores de tous les J du chapitre dus au jour du profil à
/// l'instant `now_utc` (#16) : sinon `MissingRecallScore`.
pub fn for_review<S, E>(
    store: &S,
    owner: &ProfileId,
    review: &ReviewId,
    now_utc: i64,
) -> Result<Option<Help>, Error<E>>
where
    S: Helps<Error = E> + Groups<Error = E> + Profiles<Error = E>,
{
    let help = courses::written(store.load_help(owner, review))?;
    if help.is_some() && !group::scores_complete(store, owner, review, now_utc)? {
        return Err(Error::Invalid(Invalid::MissingRecallScore));
    }
    Ok(help)
}
