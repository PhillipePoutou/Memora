//! J regroupés par chapitre : la liste du jour, et les séances d'une bulle.
//!
//! Une bulle se fait par ces fonctions : `review::open` et `review::confirm_score`
//! rendent la checklist d'une séance sans attendre les scores des autres. Cocher,
//! signaler et terminer se font ensuite séance par séance (`usecases::review`).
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
    /// `today` ont un score confirmé. `None` si la séance est introuvable.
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

/// Confirme le score d'une section de la bulle et rend celle-ci à jour. `NotFound`,
/// sans rien écrire, si la séance n'est pas une de ses sections.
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
    let current = open(store, owner, chapter, now_utc)?;
    if !current.sections.iter().any(|s| s.review.id == *id) {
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
