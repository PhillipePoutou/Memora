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
    /// Date décidée par le moteur, avant tout déplacement.
    pub initial: NaiveDate,
    /// Prochain contrôle prévu sur le chapitre à partir du jour où la révision est
    /// à faire, ni annulé ni déjà noté.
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

impl Due {
    /// Jour où la révision est à faire : aujourd'hui si elle est en retard. `None`
    /// pour un cycle fini.
    pub fn day(&self, today: NaiveDate) -> Option<NaiveDate> {
        self.cycle.due.map(|due| due.max(today))
    }

    /// Le J et ses mesures au jour où il est à faire. `history` est celui de sa
    /// matière. `None` pour un cycle fini.
    pub fn item(self, today: NaiveDate, history: &History) -> Option<Item> {
        let day = self.day(today)?;
        let Self { card, cycle, .. } = self;
        let due = cycle.due?;
        let tried = history
            .entries
            .iter()
            .any(|e| e.cycle == cycle.id && e.attempt.step.day() == cycle.step.day());
        Some(Item {
            card,
            chapter: self.chapter,
            step: cycle.step,
            due,
            initial: self.initial,
            retry: tried || cycle.lost.is_some(),
            measures: Measures {
                exam_in: self.exam.map(|exam| (exam - day).num_days()),
                difficult: self.difficult,
                days_late: (day - due).num_days(),
                recalls: history.summary().passed,
            },
        })
    }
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
    for due in due {
        let history = match subjects.entry(due.subject.clone()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(unknown) => {
                let read = history::read(store, owner, unknown.key(), None)?;
                unknown.insert(read)
            }
        };
        items.extend(due.item(today, history));
    }
    let ranking = rank(&mut items, Ranking::ACTIVE);
    Ok(Ranked { ranking, items })
}
