//! Dossier « J finis » : les cycles dont le dernier palier a été validé.
//!
//! Le moteur les archive, sans échéance (`engine::next_step`). Les consulter ne
//! les réactive pas.
use super::{
    course::{ChapterId, CourseId},
    cycle::{Cycle, CycleId, Target},
    engine::Attempt,
    review::ReviewId,
    subject::SubjectId,
};
use chrono::NaiveDate;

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

/// Demande de ressortir un J fini, préparée mais pas exécutée : le palier de
/// reprise reste à décider (#45). Rien n'est écrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reactivation {
    pub cycle_id: CycleId,
    pub target: Target,
    /// Version de l'archive montrée à l'élève, à vérifier à l'exécution.
    pub version: i64,
}
