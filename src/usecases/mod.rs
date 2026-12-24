//! Opérations offertes aux clients. Un fichier par sujet, avec son interface de
//! stockage.
use crate::domain::profile::Invalid;
use std::fmt;

pub mod accounts;
pub mod archives;
pub mod averages;
pub mod backup;
pub mod batch;
pub mod capacity;
pub mod course_drafts;
pub mod courses;
pub mod disputes;
pub mod documents;
pub mod engine;
pub mod exams;
pub mod extractions;
pub mod group;
pub mod help;
pub mod history;
pub mod maintenance;
pub mod marked_copies;
pub mod mascot;
pub mod mock_exams;
pub mod new_course;
pub mod planning;
pub mod preparations;
pub mod priority;
pub mod profiles;
pub mod redistribution;
pub mod reminders;
pub mod removal;
pub mod reschedule;
pub mod review;
pub mod school_import;
pub mod sheets;
pub mod sounds;
pub mod subjects;
pub mod suggestions;
pub mod support_drafts;
pub mod supports;
pub mod sync;
pub mod timetable;

/// Échec d'un cas d'usage, `E` étant l'erreur propre au stockage.
#[derive(Debug, PartialEq)]
pub enum Error<E> {
    /// Saisie refusée, rien n'est écrit (422 côté service).
    Invalid(Invalid),
    /// Aucun objet de cet identifiant pour ce propriétaire.
    NotFound,
    /// L'objet a changé depuis sa lecture, rien n'est écrit (409 côté service).
    Conflict,
    Storage(E),
}

impl<E: fmt::Display> fmt::Display for Error<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(cause) => cause.fmt(f),
            Self::NotFound => f.write_str("élément introuvable"),
            Self::Conflict => f.write_str("élément modifié entre-temps"),
            Self::Storage(cause) => cause.fmt(f),
        }
    }
}

impl<E: std::error::Error> std::error::Error for Error<E> {}
