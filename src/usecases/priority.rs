//! J dus d'un profil, dans l'ordre de priorité. Lecture seule.
use super::{
    Error,
    history::{self, Histories},
    profiles::{self, Profiles},
};
use crate::domain::{
    course::ChapterId,
    cycle::Cycle,
    history::{History, Ratio},
    planning::Card,
    priority::{Item, Measures, Ranking, rank},
    profile::ProfileId,
    subject::SubjectId,
};
use chrono::NaiveDate;
use std::collections::{HashMap, hash_map::Entry};

/// Un cycle actif arrivé à échéance, avec ce que l'historique ne donne pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub card: Card,
    pub cycle: Cycle,
    pub subject: SubjectId,
    pub chapter: ChapterId,
    /// Notions difficiles sur les notions de ce que suit le cycle.
    pub difficult: Ratio,
    /// Prochain contrôle prévu sur le chapitre, ni annulé ni déjà noté.
    pub exam: Option<NaiveDate>,
}

pub trait Priorities {
    type Error;

    /// Cycles actifs du profil prévus au plus tard le jour `today`.
    fn load_due(&self, owner: &ProfileId, today: NaiveDate) -> Result<Vec<Due>, Self::Error>;
}

/// Liste triée, avec le tri réellement appliqué pour pouvoir l'expliquer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub ranking: Ranking,
    pub items: Vec<Item>,
}

/// J à faire au jour du profil à l'instant `now_utc` (secondes Unix, données par le
/// client), le plus prioritaire en tête, selon le tri actif `Ranking::ACTIVE`.
pub fn due<S, E>(store: &S, owner: &ProfileId, now_utc: i64) -> Result<Ranked, Error<E>>
where
    S: Priorities<Error = E> + Histories<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    let due = store.load_due(owner, today).map_err(Error::Storage)?;
    let mut subjects: HashMap<SubjectId, History> = HashMap::new();
    let mut items = Vec::new();
    for Due {
        card,
        cycle,
        subject,
        chapter,
        difficult,
        exam,
    } in due
    {
        let Some(date) = cycle.due else { continue };
        let history = match subjects.entry(subject) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(unknown) => {
                let read = history::read(store, owner, unknown.key(), None)?;
                unknown.insert(read)
            }
        };
        let tried = history
            .entries
            .iter()
            .any(|e| e.cycle == cycle.id && e.attempt.step.day() == cycle.step.day());
        items.push(Item {
            card,
            chapter,
            step: cycle.step,
            due: date,
            retry: tried || cycle.lost.is_some(),
            measures: Measures {
                exam_in: exam.map(|exam| (exam - today).num_days()),
                difficult,
                days_late: (today - date).num_days().max(0),
                recalls: history.summary().passed,
            },
        });
    }
    let ranking = rank(&mut items, Ranking::ACTIVE);
    Ok(Ranked { ranking, items })
}
