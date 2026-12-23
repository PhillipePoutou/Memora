//! Erreurs rendues aux clients. Aucune ne contient de saisie, de chemin ni de texte SQL.
use memora::{domain::profile::Invalid, storage::StoreError, usecases};
use std::fmt;

/// Échec d'une opération. Sauf `Closed` et `ContractMismatch`, la même base reste
/// utilisable aussitôt.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum MemoraError {
    /// Saisie refusée, rien n'est écrit.
    // Ni `cause` ni `message` : une exception Kotlin a déjà ces champs.
    Invalid {
        input: InvalidInput,
        detail: String,
    },
    /// Aucun objet de cet identifiant dans ce profil.
    NotFound,
    /// L'objet a changé depuis sa lecture, rien n'est écrit. Relire avant de réessayer.
    Conflict,
    /// `shutdown` a été demandé : l'opération n'a pas eu lieu.
    Closed,
    /// Interfaces et bibliothèque de deux versions différentes. La base n'est pas ouverte.
    ContractMismatch {
        library: String,
        bindings: String,
    },
    /// Base écrite par une version plus récente de Memora, laissée intacte.
    UnsupportedDatabase {
        schema: i64,
    },
    DiskFull,
    /// Base inaccessible ou illisible. `code` est le code étendu de SQLite, s'il y en a un.
    Storage {
        code: Option<i32>,
    },
    /// Défaut de Memora. L'opération est annulée, `place` désigne le fichier et la ligne.
    Internal {
        place: String,
    },
}

/// Cause d'un refus, pour désigner le champ à corriger. Les noms sont ceux du cœur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum InvalidInput {
    EmptyName,
    MissingProgram,
    EmptyCourse,
    StudyYear,
    TimeZone,
    EmptySubjectName,
    DuplicateSubject,
    Color,
    Icon,
    Coefficient,
    Difficulty,
    MissingSubject,
    EmptyChapterTitle,
    EmptyNotionTitle,
    DuplicateCourse,
    DuplicateNotion,
    ActiveCycle,
    /// Date illisible ou hors des années 1 à 9999.
    Date,
    PastDate,
    Deadline,
    /// Score hors de 0 à 100.
    RecallScore,
    FinishedCycle,
    EarlyReview,
    ConfirmedScore,
    MissingRecallScore,
    /// Refus sans nom dans ce contrat : montrer `detail`.
    Other,
}

impl From<Invalid> for MemoraError {
    fn from(invalid: Invalid) -> Self {
        let input = match invalid {
            Invalid::EmptyName => InvalidInput::EmptyName,
            Invalid::MissingProgram => InvalidInput::MissingProgram,
            Invalid::EmptyCourse => InvalidInput::EmptyCourse,
            Invalid::StudyYear => InvalidInput::StudyYear,
            Invalid::EmptySubjectName => InvalidInput::EmptySubjectName,
            Invalid::DuplicateSubject => InvalidInput::DuplicateSubject,
            Invalid::Color => InvalidInput::Color,
            Invalid::Icon => InvalidInput::Icon,
            Invalid::Coefficient => InvalidInput::Coefficient,
            Invalid::Difficulty => InvalidInput::Difficulty,
            Invalid::MissingSubject => InvalidInput::MissingSubject,
            Invalid::EmptyChapterTitle => InvalidInput::EmptyChapterTitle,
            Invalid::EmptyNotionTitle => InvalidInput::EmptyNotionTitle,
            Invalid::DuplicateCourse => InvalidInput::DuplicateCourse,
            Invalid::DuplicateNotion => InvalidInput::DuplicateNotion,
            Invalid::ActiveCycle => InvalidInput::ActiveCycle,
            Invalid::Date => InvalidInput::Date,
            Invalid::PastDate => InvalidInput::PastDate,
            Invalid::Deadline => InvalidInput::Deadline,
            Invalid::RecallScore => InvalidInput::RecallScore,
            Invalid::FinishedCycle => InvalidInput::FinishedCycle,
            Invalid::EarlyReview => InvalidInput::EarlyReview,
            Invalid::ConfirmedScore => InvalidInput::ConfirmedScore,
            Invalid::MissingRecallScore => InvalidInput::MissingRecallScore,
            _ => InvalidInput::Other,
        };
        Self::Invalid {
            input,
            detail: invalid.to_string(),
        }
    }
}

impl From<StoreError> for MemoraError {
    fn from(error: StoreError) -> Self {
        if error.is_disk_full() {
            return Self::DiskFull;
        }
        match error {
            StoreError::UnsupportedSchema(schema) => Self::UnsupportedDatabase { schema },
            StoreError::Sqlite(cause) => Self::Storage {
                code: cause.sqlite_error().map(|e| e.extended_code),
            },
            StoreError::Unreadable(_) => Self::Storage { code: None },
        }
    }
}

impl From<usecases::Error<StoreError>> for MemoraError {
    fn from(error: usecases::Error<StoreError>) -> Self {
        match error {
            usecases::Error::Invalid(cause) => cause.into(),
            usecases::Error::NotFound => Self::NotFound,
            usecases::Error::Conflict => Self::Conflict,
            usecases::Error::Storage(cause) => cause.into(),
        }
    }
}

impl fmt::Display for MemoraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { detail, .. } => f.write_str(detail),
            Self::NotFound => f.write_str("élément introuvable"),
            Self::Conflict => f.write_str("élément modifié entre-temps"),
            Self::Closed => f.write_str("base fermée"),
            Self::ContractMismatch { library, bindings } => {
                write!(f, "interfaces {bindings}, bibliothèque {library}")
            }
            Self::UnsupportedDatabase { schema } => {
                write!(f, "schéma {schema} non pris en charge par cette version")
            }
            Self::DiskFull => f.write_str("espace insuffisant"),
            Self::Storage { code: Some(code) } => write!(f, "base inaccessible ({code})"),
            Self::Storage { code: None } => f.write_str("base illisible"),
            Self::Internal { place } => write!(f, "défaut interne ({place})"),
        }
    }
}

impl std::error::Error for MemoraError {}
