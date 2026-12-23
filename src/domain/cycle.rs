//! Cycle de révision : ce qu'il suit et où il en est. Le moteur calcule la suite.
use super::{
    course::{ChapterId, CourseId, NotionId},
    engine::Step,
};
use chrono::NaiveDate;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CycleId(String);

impl CycleId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Ce qu'un cycle fait réviser. Chaque cible a ses propres cycles : suivre un
/// chapitre n'en ouvre aucun pour ses cours ou leurs notions, et inversement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    Chapter(ChapterId),
    Course(CourseId),
    Notion(NotionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleState {
    Active,
    /// J fini, conservé avec son historique.
    Archived,
}

/// Un seul cycle actif par cible et par profil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    pub id: CycleId,
    pub target: Target,
    /// Jour de l'apprentissage initial, J0.
    pub start: NaiveDate,
    pub state: CycleState,
    /// Palier visé, ou dernier palier validé d'un cycle archivé. Il porte la
    /// version des règles du cycle.
    pub step: Step,
    /// Palier perdu après un zéro, tant qu'il n'est pas reconquis.
    pub lost: Option<Step>,
    /// Date prévue de la prochaine révision. Absente d'un cycle archivé.
    pub due: Option<NaiveDate>,
    pub version: i64,
    pub created_utc: i64,
}

impl Cycle {
    /// J chronologique : jours civils depuis J0, quel que soit le palier visé.
    pub fn days_since_start(&self, date: NaiveDate) -> i64 {
        (date - self.start).num_days()
    }
}
