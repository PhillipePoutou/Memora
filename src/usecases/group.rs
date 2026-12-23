//! J regroupés par chapitre : la liste du jour, et les séances d'une bulle.
//!
//! Une bulle s'ouvre et se note par ces fonctions. Cocher, signaler et terminer se
//! font ensuite séance par séance (`usecases::review`). Toutes les fonctions de ce
//! dernier rendent la checklist d'une séance notée sans attendre les scores des
//! autres : après elles, un écran de bulle n'affiche les listes que si
//! `scores_complete` est vrai. Les supports d'un J (`supports::for_review`)
//! et l'aide après trois échecs (`help::for_review`) attendent d'eux-mêmes.
use super::{
    Error,
    history::Histories,
    new_course::NewCourses,
    priority::{self, Priorities},
    profiles::{self, Profiles},
    review::{self, Reviews},
};
use crate::domain::{
    course::ChapterId,
    engine::Score,
    group::{Group, GroupSession, by_chapter},
    priority::Ranking,
    profile::ProfileId,
    review::ReviewId,
};
use chrono::NaiveDate;

pub trait Groups {
    type Error;

    /// Vrai si la séance et tous les J de son chapitre prévus au plus tard le jour
    /// `today` ont un score confirmé. Pour une séance terminée, son propre J revenu
    /// à échéance ne compte pas. `None` si la séance est introuvable.
    fn load_scores_complete(
        &self,
        owner: &ProfileId,
        review: &ReviewId,
        today: NaiveDate,
    ) -> Result<Option<bool>, Self::Error>;
}

/// Bulles du jour, avec le tri appliqué aux J.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grouped {
    pub ranking: Ranking,
    pub groups: Vec<Group>,
}

/// J à faire au jour du profil à l'instant `now_utc` (secondes Unix, données par le
/// client), regroupés par chapitre.
pub fn due<S, E>(store: &S, owner: &ProfileId, now_utc: i64) -> Result<Grouped, Error<E>>
where
    S: Priorities<Error = E> + Histories<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let ranked = priority::due(store, owner, now_utc)?;
    Ok(Grouped {
        ranking: ranked.ranking,
        groups: by_chapter(today, ranked.items),
    })
}

/// Ouvre ou reprend la séance de chaque J dû du chapitre, chacune dans sa propre
/// transaction. `NotFound` s'il n'y en a aucun. Les J terminés n'y sont plus.
pub fn open<S, E>(
    store: &S,
    owner: &ProfileId,
    chapter: &ChapterId,
    now_utc: i64,
) -> Result<GroupSession, Error<E>>
where
    S: Priorities<Error = E>
        + Histories<Error = E>
        + Reviews<Error = E>
        + NewCourses<Error = E>
        + Profiles<Error = E>,
{
    let groups = due(store, owner, now_utc)?.groups;
    let group = groups.into_iter().find(|g| g.chapter == *chapter);
    let sections = group
        .ok_or(Error::NotFound)?
        .items
        .iter()
        .map(|item| review::open(store, owner, &item.card.cycle_id, now_utc))
        .collect::<Result<_, _>>()?;
    Ok(GroupSession::new(chapter.clone(), sections))
}

/// Confirme le score d'une section de la bulle et rend celle-ci à jour. Sans rien
/// écrire : `Conflict` si la séance est terminée, ou périmée alors que son J est
/// encore dans la bulle ; `NotFound` si elle n'y est plus ou a été effacée. Dans
/// les deux cas, l'écran recharge la bulle, comme après `ConfirmedScore` (un autre
/// score a déjà été confirmé).
pub fn confirm_score<S, E>(
    store: &S,
    owner: &ProfileId,
    chapter: &ChapterId,
    id: &ReviewId,
    score: Score,
    now_utc: i64,
) -> Result<GroupSession, Error<E>>
where
    S: Priorities<Error = E>
        + Histories<Error = E>
        + Reviews<Error = E>
        + NewCourses<Error = E>
        + Profiles<Error = E>,
{
    // Vérifié avant `open`, qui écrit les séances du chapitre.
    let section = review::review(store, owner, id)?;
    if section.finished {
        return Err(Error::Conflict);
    }
    let groups = due(store, owner, now_utc)?.groups;
    let mut items = groups
        .iter()
        .filter(|g| g.chapter == *chapter)
        .flat_map(|g| &g.items);
    if !items.any(|i| i.card.cycle_id == section.cycle_id) {
        return Err(Error::NotFound);
    }
    review::confirm_score(store, owner, id, score)?;
    open(store, owner, chapter, now_utc)
}

/// Les scores du groupe d'une séance sont-ils tous recueillis ? Lecture seule, pour
/// ce qui révèle un contenu commun au chapitre.
pub fn scores_complete<S, E>(
    store: &S,
    owner: &ProfileId,
    review: &ReviewId,
    now_utc: i64,
) -> Result<bool, Error<E>>
where
    S: Groups<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let complete = store.load_scores_complete(owner, review, today);
    complete.map_err(Error::Storage)?.ok_or(Error::NotFound)
}
