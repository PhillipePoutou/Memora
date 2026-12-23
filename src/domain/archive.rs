//! Dossier « J finis » : les cycles dont le dernier palier a été validé.
//!
//! Le moteur les archive, sans échéance (`engine::next_step`). Les consulter ne
//! les réactive pas. Un J fini réactivé ouvre un cycle d'entretien distinct, qui
//! rejoint le dossier à son tour s'il est mené jusqu'au dernier palier.
use super::{
    capacity::Limit,
    course::{ChapterId, CourseId},
    cycle::{Cycle, CycleId, Target},
    engine::Attempt,
    review::ReviewId,
    subject::SubjectId,
};
use chrono::{Datelike, NaiveDate};
use std::collections::HashSet;

/// Tri du dossier. Un critère absent ne filtre rien, les autres se cumulent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    /// Année civile de la validation du dernier palier.
    pub year: Option<i32>,
    pub subject: Option<SubjectId>,
    /// Réunit les cycles du chapitre, de ses cours et de leurs notions.
    pub chapter: Option<ChapterId>,
}

/// Un J fini et sa place dans les matières.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedCycle {
    pub cycle: Cycle,
    pub subject_id: SubjectId,
    pub chapter_id: ChapterId,
    /// Cours suivi ou contenant la notion suivie. Absent d'un cycle de chapitre.
    pub course_id: Option<CourseId>,
    /// Date de la dernière séance. Absente d'un cycle archivé sans résultat.
    pub finished_on: Option<NaiveDate>,
}

/// Un J fini ouvert en lecture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    pub entry: ArchivedCycle,
    /// Tous les essais, du plus ancien au plus récent.
    pub attempts: Vec<Attempt>,
    /// Séances terminées, dans le même ordre, à relire avec leurs cases.
    pub reviews: Vec<ReviewId>,
}

/// Demande de ressortir un J fini, préparée mais pas exécutée. Rien n'est écrit
/// tant que l'élève ne l'a pas confirmée (`usecases::maintenance::reactivate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reactivation {
    pub cycle_id: CycleId,
    pub target: Target,
    /// Version de l'archive montrée à l'élève, à vérifier à l'exécution.
    pub version: i64,
}

/// PROVISOIRE : nombre de J et de préparations restant à faire au-delà duquel un
/// jour n'est plus léger.
pub const LIGHT_DAY: usize = 1;

/// Jour où proposer d'anciens cours : peu de J à faire et de la place sous le
/// plafond, ou des vacances que l'élève déclare.
pub fn is_free_day(due: usize, limit: Option<Limit>, on_holiday: bool) -> bool {
    let room = limit.is_none_or(|limit| due < limit.revisions() as usize);
    on_holiday || (due <= LIGHT_DAY && room)
}

/// Parmi les J finis, **du plus récent au plus ancien**, ceux à proposer le jour
/// `today` : la dernière fin de chaque cible, si elle date d'une année civile
/// passée et que la cible n'a pas de cycle en cours. Du plus ancien au plus
/// récent.
pub fn past_years(
    finished: Vec<ArchivedCycle>,
    active: &HashSet<Target>,
    today: NaiveDate,
) -> Vec<ArchivedCycle> {
    let mut seen = HashSet::new();
    let mut found: Vec<_> = finished
        .into_iter()
        .filter(|entry| seen.insert(entry.cycle.target.clone()))
        .filter(|entry| !active.contains(&entry.cycle.target))
        .filter(|entry| entry.finished_on.is_some_and(|d| d.year() < today.year()))
        .collect();
    found.reverse();
    found
}
