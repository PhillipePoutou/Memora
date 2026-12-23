//! Séance d'un J : la fiche, l'auto-évaluation, puis la checklist.
//!
//! La checklist n'existe qu'après le score : rien du contenu du cours n'est rendu
//! avant. Une séance ouverte ne valide aucun palier.
use super::{
    color::Color,
    course::NotionId,
    cycle::CycleId,
    engine::{Adjustment, Attempt, NextReview, Reason, Score, Step},
    new_course::RequestKey,
    subject::IconId,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReviewId(String);

impl ReviewId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Situation du J le jour où la séance est ouverte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Prévu ce jour.
    Due,
    /// Prévu `days` jours plus tôt.
    Late { days: i64 },
}

/// Ce que l'élève voit avant de s'évaluer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub subject_name: String,
    pub subject_icon: IconId,
    pub subject_color: Color,
    /// Numéro du J : le palier visé, 3 pour J3.
    pub step: Step,
    pub status: Status,
    /// Un palier perdu après un zéro est à reconquérir.
    pub recovering: bool,
    pub chapter_title: String,
    /// Celle du cours suivi, sinon celle du chapitre.
    pub description: Option<String>,
}

/// Notion de la checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub notion_id: NotionId,
    /// Titre au moment de la confirmation du score.
    pub title: String,
    pub checked: bool,
    /// Signal actuel de la notion.
    pub difficult: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    pub id: ReviewId,
    pub cycle_id: CycleId,
    /// Augmente à chaque changement du score ou des cases.
    pub version: i64,
    /// Absent tant que l'élève ne s'est pas évalué.
    pub score: Option<Score>,
    /// Vide avant le score.
    pub items: Vec<Item>,
    pub finished: bool,
}

impl Review {
    /// Avancement de la checklist en pourcentage entier arrondi par défaut, sans
    /// lien avec le score. Absent sans aucune notion.
    pub fn progress(&self) -> Option<u8> {
        let checked = self.items.iter().filter(|i| i.checked).count();
        let percent = (checked * 100).checked_div(self.items.len())?;
        u8::try_from(percent).ok()
    }

    /// Reprise ciblée proposée : les notions signalées difficiles.
    pub fn targeted(&self) -> Vec<&Item> {
        self.items.iter().filter(|i| i.difficult).collect()
    }
}

/// Séance ouverte ou reprise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub sheet: Sheet,
    pub review: Review,
    /// À joindre à la validation, et à rejouer telle quelle si elle est répétée.
    pub key: RequestKey,
}

/// Séance terminée et la suite décidée alors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub review: Review,
    /// Date, palier, seuil appliqué et score enregistrés.
    pub attempt: Attempt,
    pub reason: Reason,
    /// Absente quand le cycle est fini.
    pub next: Option<NextReview>,
    /// Pourquoi l'intervalle a cette longueur, pour un palier validé.
    pub adjustment: Option<Adjustment>,
}
