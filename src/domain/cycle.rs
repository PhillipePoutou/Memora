//! Cycle de révision : ce qu'il suit et son état. Les paliers et les échéances
//! relèvent du moteur.
use super::course::{ChapterId, CourseId, NotionId};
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
    pub version: i64,
    pub created_utc: i64,
}
