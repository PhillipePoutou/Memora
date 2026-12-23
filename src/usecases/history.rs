//! Historique par matière : le lire, sans rien écrire.
use super::Error;
use crate::domain::{
    course::ChapterId,
    history::{Entry, History},
    profile::ProfileId,
    subject::SubjectId,
};

pub trait Histories {
    type Error;

    /// Séances validées, par date. `None` si la matière n'est pas dans ce profil,
    /// ou le chapitre pas dans cette matière.
    fn load_history(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        chapter: Option<&ChapterId>,
    ) -> Result<Option<Vec<Entry>>, Self::Error>;
}

/// Historique d'une matière, ou d'un seul de ses chapitres avec les cycles de ses
/// cours et de leurs notions.
pub fn read<S: Histories>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    chapter: Option<&ChapterId>,
) -> Result<History, Error<S::Error>> {
    let entries = store
        .load_history(owner, subject, chapter)
        .map_err(Error::Storage)?;
    let entries = entries.ok_or(Error::NotFound)?;
    Ok(History { entries })
}
