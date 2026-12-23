//! Évaluations : saisie manuelle, note reçue, agenda et retrait.
use super::{
    Error,
    courses::{self, Write},
};
use crate::domain::{
    exam::{Exam, ExamDetails, ExamId},
    preparation::Preparation,
    profile::ProfileId,
};
use chrono::NaiveDate;

/// Stockage des évaluations. Chaque écriture est atomique et ne modifie ni
/// chapitre, ni cours, ni cycle. Une matière ou un chapitre d'un autre profil est
/// introuvable.
pub trait Exams {
    type Error;

    /// Enregistre une saisie manuelle.
    fn insert_exam(
        &self,
        owner: &ProfileId,
        details: &ExamDetails,
    ) -> Result<Write<Exam>, Self::Error>;
    fn load_exam(&self, owner: &ProfileId, id: &ExamId) -> Result<Option<Exam>, Self::Error>;
    /// Évaluations du profil entre deux jours inclus, chacune une seule fois,
    /// par date puis par ordre de saisie. `None` si le profil n'existe pas.
    fn list_exams(
        &self,
        owner: &ProfileId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Option<Vec<Exam>>, Self::Error>;
    fn update_exam(
        &self,
        owner: &ProfileId,
        id: &ExamId,
        version: i64,
        details: &ExamDetails,
    ) -> Result<Write<Exam>, Self::Error>;
    /// Préparations que `update_exam` retirerait, sans rien écrire.
    fn preview_exam_update(
        &self,
        owner: &ProfileId,
        id: &ExamId,
        version: i64,
        details: &ExamDetails,
    ) -> Result<Write<Vec<Preparation>>, Self::Error>;
    /// Retire l'évaluation, sa note, ses liaisons et ses préparations, rien d'autre.
    fn delete_exam(
        &self,
        owner: &ProfileId,
        id: &ExamId,
        version: i64,
    ) -> Result<Write<()>, Self::Error>;
}

pub fn create<S: Exams>(
    store: &S,
    owner: &ProfileId,
    details: ExamDetails,
) -> Result<Exam, Error<S::Error>> {
    courses::storable(details.date)?;
    let details = details.normalized().map_err(Error::Invalid)?;
    courses::written(store.insert_exam(owner, &details))
}

pub fn exam<S: Exams>(store: &S, owner: &ProfileId, id: &ExamId) -> Result<Exam, Error<S::Error>> {
    store
        .load_exam(owner, id)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Agenda des évaluations, annulées comprises.
pub fn agenda<S: Exams>(
    store: &S,
    owner: &ProfileId,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Exam>, Error<S::Error>> {
    courses::storable(from)?;
    courses::storable(to)?;
    store
        .list_exams(owner, from, to)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Corrige l'évaluation, l'annule, ou enregistre ce qui a été reçu. Ses préparations
/// devenues impossibles sont retirées ; `usecases::preparations::preview` propose les
/// nouvelles. Celles des autres évaluations ne changent pas.
pub fn update<S: Exams>(
    store: &S,
    owner: &ProfileId,
    id: &ExamId,
    version: i64,
    details: ExamDetails,
) -> Result<Exam, Error<S::Error>> {
    courses::storable(details.date)?;
    let details = details.normalized().map_err(Error::Invalid)?;
    courses::written(store.update_exam(owner, id, version, &details))
}

/// Préparations, faites ou non, que [`update`] retirerait avec la même saisie, pour le
/// dire à l'élève avant d'écrire. Rien n'est écrit, et les refus sont les mêmes.
pub fn removed_by_update<S: Exams>(
    store: &S,
    owner: &ProfileId,
    id: &ExamId,
    version: i64,
    details: ExamDetails,
) -> Result<Vec<Preparation>, Error<S::Error>> {
    courses::storable(details.date)?;
    let details = details.normalized().map_err(Error::Invalid)?;
    courses::written(store.preview_exam_update(owner, id, version, &details))
}

pub fn delete<S: Exams>(
    store: &S,
    owner: &ProfileId,
    id: &ExamId,
    version: i64,
) -> Result<(), Error<S::Error>> {
    courses::written(store.delete_exam(owner, id, version))
}
