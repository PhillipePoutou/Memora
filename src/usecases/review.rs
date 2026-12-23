//! Séance et checklist : ouvrir, s'évaluer, cocher, terminer.
use super::{
    Error,
    courses::{self, Write},
    new_course::NewCourses,
    profiles::{self, Profiles},
};
use crate::domain::{
    course::NotionId,
    cycle::CycleId,
    engine::Score,
    new_course::RequestKey,
    profile::ProfileId,
    review::{Finished, Review, ReviewId, Session, Sheet},
};
use chrono::NaiveDate;

/// Stockage des séances. Chaque écriture est atomique et porte le profil
/// propriétaire. Une séance terminée, ou dont le cycle a avancé depuis son
/// ouverture, ne se modifie plus : l'écriture est périmée.
pub trait Reviews {
    type Error;

    /// Rend la séance en cours du cycle, ou en ouvre une si sa révision est due.
    fn open_review(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        today: NaiveDate,
    ) -> Result<Write<(Sheet, Review)>, Self::Error>;
    fn load_review(&self, owner: &ProfileId, id: &ReviewId) -> Result<Option<Review>, Self::Error>;
    /// Enregistre le score et prend l'instantané de la checklist. Le même score
    /// confirmé deux fois ne change rien, un autre est refusé.
    fn confirm_score(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        score: Score,
    ) -> Result<Write<Review>, Self::Error>;
    /// `Missing` si la notion n'est pas dans la checklist.
    fn check_item(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        notion: &NotionId,
        checked: bool,
    ) -> Result<Write<Review>, Self::Error>;
    /// Change le signal de difficulté d'une notion de la checklist.
    fn flag_item(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        notion: &NotionId,
        difficult: bool,
    ) -> Result<Write<Review>, Self::Error>;
    /// Enregistre en une seule transaction le résultat, la fermeture du J et la
    /// suite du cycle. Une clé déjà aboutie pour cette séance rend, sans rien
    /// écrire, ce qui a été décidé alors.
    fn finish_review(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        version: i64,
        key: &RequestKey,
        today: NaiveDate,
    ) -> Result<Write<Finished>, Self::Error>;
}

/// Ouvre la séance d'un cycle au jour du profil à l'instant `now_utc` (secondes
/// Unix, données par le client), ou reprend celle qui est en cours avec son score
/// et ses cases.
pub fn open<S, E>(
    store: &S,
    owner: &ProfileId,
    cycle: &CycleId,
    now_utc: i64,
) -> Result<Session, Error<E>>
where
    S: Reviews<Error = E> + NewCourses<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let (sheet, review) = courses::written(store.open_review(owner, cycle, today))?;
    let key = store.new_request_key().map_err(Error::Storage)?;
    Ok(Session { sheet, review, key })
}

pub fn review<S: Reviews>(
    store: &S,
    owner: &ProfileId,
    id: &ReviewId,
) -> Result<Review, Error<S::Error>> {
    let review = store.load_review(owner, id).map_err(Error::Storage)?;
    review.ok_or(Error::NotFound)
}

pub fn confirm_score<S: Reviews>(
    store: &S,
    owner: &ProfileId,
    id: &ReviewId,
    score: Score,
) -> Result<Review, Error<S::Error>> {
    courses::written(store.confirm_score(owner, id, score))
}

pub fn check<S: Reviews>(
    store: &S,
    owner: &ProfileId,
    id: &ReviewId,
    notion: &NotionId,
    checked: bool,
) -> Result<Review, Error<S::Error>> {
    courses::written(store.check_item(owner, id, notion, checked))
}

pub fn flag_difficult<S: Reviews>(
    store: &S,
    owner: &ProfileId,
    id: &ReviewId,
    notion: &NotionId,
    difficult: bool,
) -> Result<Review, Error<S::Error>> {
    courses::written(store.flag_item(owner, id, notion, difficult))
}

/// Termine la séance, datée du jour du profil à l'instant `now_utc`. `version`
/// est celle de la séance affichée, `key` celle reçue à son ouverture.
pub fn finish<S, E>(
    store: &S,
    owner: &ProfileId,
    id: &ReviewId,
    version: i64,
    key: &RequestKey,
    now_utc: i64,
) -> Result<Finished, Error<E>>
where
    S: Reviews<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    courses::written(store.finish_review(owner, id, version, key, today))
}
