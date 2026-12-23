//! Évaluation sur un ou plusieurs chapitres d'une matière. La date prévue et la
//! note reçue sont deux informations distinctes.
use super::{
    course::ChapterId,
    profile::Invalid,
    program::text,
    subject::{Coefficient, SubjectId},
};
use chrono::NaiveDate;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExamId(String);

impl ExamId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExamKind {
    /// Contrôle.
    Test,
    /// Interrogation courte.
    Quiz,
    Oral,
    /// Devoir à la maison noté.
    Homework,
    /// Examen blanc ou partiel d'entraînement.
    Mock,
    /// Examen ou concours.
    Exam,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExamState {
    Planned,
    /// Annulée, et conservée pour que cela se voie.
    Cancelled,
}

/// D'où vient l'évaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExamSource {
    Manual,
    /// Lue dans le logiciel de vie scolaire.
    School,
}

/// Barème, au centième : de 0,01 à 1 000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale(u32);

impl Scale {
    /// 2000 vaut une note sur 20.
    pub fn from_hundredths(value: u32) -> Result<Self, Invalid> {
        match value {
            1..=100_000 => Ok(Self(value)),
            _ => Err(Invalid::Scale),
        }
    }
    pub fn hundredths(self) -> u32 {
        self.0
    }
}

/// Ce qui a été reçu pour une évaluation. Seul `Score` porte un nombre : une
/// mention ne vaut jamais zéro, et ne garde aucun motif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Points obtenus, au centième, sur le barème de l'évaluation.
    Score(u32),
    Absent,
    /// Rendue sans note.
    NotGraded,
}

/// Ce que l'élève renseigne et peut corriger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamDetails {
    pub subject: SubjectId,
    /// Au moins un, tous de la matière.
    pub chapters: Vec<ChapterId>,
    pub kind: ExamKind,
    /// Jour prévu, passé ou à venir.
    pub date: NaiveDate,
    pub state: ExamState,
    pub teacher: Option<String>,
    pub scale: Option<Scale>,
    /// Absent tant qu'il n'est pas connu : aucun poids n'est supposé.
    pub coefficient: Option<Coefficient>,
    /// Absent tant que rien n'est reçu.
    pub outcome: Option<Outcome>,
}

impl ExamDetails {
    /// Évaluation prévue, sans note ni réglage facultatif.
    pub fn new(
        subject: SubjectId,
        chapters: Vec<ChapterId>,
        kind: ExamKind,
        date: NaiveDate,
    ) -> Self {
        Self {
            subject,
            chapters,
            kind,
            date,
            state: ExamState::Planned,
            teacher: None,
            scale: None,
            coefficient: None,
            outcome: None,
        }
    }

    /// Met au propre et refuse une note incohérente. Les chapitres sont rendus
    /// sans répétition, dans l'ordre de leurs identifiants.
    pub fn normalized(mut self) -> Result<Self, Invalid> {
        self.chapters.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        self.chapters.dedup();
        if self.chapters.is_empty() {
            return Err(Invalid::NoChapter);
        }
        if self.state == ExamState::Cancelled && self.outcome.is_some() {
            return Err(Invalid::CancelledOutcome);
        }
        if let Some(Outcome::Score(points)) = self.outcome {
            // Aucun barème n'est supposé.
            let scale = self.scale.ok_or(Invalid::MissingScale)?;
            if points > scale.hundredths() {
                return Err(Invalid::Score);
            }
        }
        self.teacher = self.teacher.as_deref().and_then(text);
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exam {
    pub id: ExamId,
    /// Augmente à chaque modification, pour refuser une écriture périmée.
    pub version: i64,
    pub created_utc: i64,
    pub source: ExamSource,
    pub details: ExamDetails,
}
