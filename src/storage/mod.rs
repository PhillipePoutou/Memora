//! Adaptateur SQLite. Un fichier par interface de stockage.
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::{
    fmt,
    path::{Path, PathBuf},
};

/// Rend la valeur écrite, ou interrompt l'ensemble : la transaction abandonnée
/// annule tout ce qui précède.
macro_rules! done {
    ($write:expr) => {
        match $write? {
            Write::Done(value) => value,
            Write::Missing => return Ok(Write::Missing),
            Write::Stale => return Ok(Write::Stale),
            Write::Refused(cause) => return Ok(Write::Refused(cause)),
        }
    };
}

mod accounts;
mod archives;
mod backup;
mod capacity;
mod course_drafts;
mod courses;
mod documents;
mod engine;
mod exams;
mod extractions;
mod group;
mod help;
mod history;
mod maintenance;
mod marked_copies;
mod mascot;
mod migrations;
mod mock_exams;
mod new_course;
mod planning;
mod preparations;
mod priority;
mod profiles;
mod redistribution;
mod reminders;
mod removal;
mod reschedule;
mod review;
mod school_import;
mod sheets;
mod sounds;
mod subjects;
mod support_drafts;
mod supports;
mod sync;
mod timetable;

pub struct Store(Connection);

#[derive(Debug, PartialEq)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    /// Base écrite par une version plus récente de Memora, laissée intacte.
    UnsupportedSchema(i64),
    /// Valeur enregistrée que cette version ne sait pas lire.
    Unreadable(&'static str),
}

pub type Result<T> = std::result::Result<T, StoreError>;

impl StoreError {
    /// Plus de place pour la base ou pour sa copie de vérification.
    pub fn is_disk_full(&self) -> bool {
        matches!(self, Self::Sqlite(cause)
            if cause.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull))
    }
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::prepare(Connection::open(path).map_err(without_path)?)
    }

    fn prepare(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "foreign_keys", true)?;
        // Une copie supprimée (#28) est écrasée dans le fichier, pas seulement oubliée.
        db.pragma_update_and_check(None, "secure_delete", true, |_| Ok(()))?;
        migrations::run(&mut db)?;
        Ok(Self(db))
    }

    /// Lectures cohérentes entre elles.
    fn reading(&self) -> Result<Transaction<'_>> {
        Ok(self.0.unchecked_transaction()?)
    }

    /// Verrou pris dès le départ : ce qui est lu reste vrai jusqu'à l'écriture.
    fn writing(&self) -> Result<Transaction<'_>> {
        Ok(Transaction::new_unchecked(
            &self.0,
            TransactionBehavior::Immediate,
        )?)
    }
}

/// Le chemin contient souvent le nom de l'élève, par son compte système : il ne
/// doit pas partir dans un journal avec l'erreur.
fn without_path(error: rusqlite::Error) -> rusqlite::Error {
    match error {
        rusqlite::Error::SqliteFailure(cause, _) => rusqlite::Error::SqliteFailure(cause, None),
        _ => rusqlite::Error::InvalidPath(PathBuf::new()),
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(cause) => cause.fmt(f),
            Self::UnsupportedSchema(version) => {
                write!(f, "schéma {version} non pris en charge par cette version")
            }
            Self::Unreadable(what) => write!(f, "valeur illisible : {what}"),
        }
    }
}

impl std::error::Error for StoreError {}

#[cfg(test)]
mod disk_tests {
    use super::*;

    #[test]
    fn only_a_full_disk_is_reported_as_such() {
        let failed = |code| {
            let cause = rusqlite::ffi::Error::new(code);
            StoreError::Sqlite(rusqlite::Error::SqliteFailure(cause, None))
        };
        assert!(failed(rusqlite::ffi::SQLITE_FULL).is_disk_full());
        assert!(!failed(rusqlite::ffi::SQLITE_BUSY).is_disk_full());
        assert!(!StoreError::Unreadable("x").is_disk_full());
    }
}
