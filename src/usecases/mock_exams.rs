//! Sujets blancs (MJ-IA-004) : choisir des exemples, en lire le format, préparer un sujet,
//! l'imprimer, puis corriger la copie remplie.
//!
//! La composition et la correction passent par [`extractions`](super::extractions), avec
//! [`Purpose::Compose`](crate::domain::extraction::Purpose::Compose) et
//! [`Purpose::Grade`](crate::domain::extraction::Purpose::Grade) : aperçu, accord, tâche.
//! Sans fournisseur, le format se lit quand même et un sujet déjà composé se corrige à la
//! main. Un client montre [`DISCLAIMER`](crate::domain::exam_format::DISCLAIMER) avec tout
//! sujet, et sépare ce qui est observé, dit et supposé.
//!
//! Le total obtenu est indicatif : rien ici n'écrit une évaluation, une moyenne ou un J.
use super::{
    Error,
    courses::{Write, written},
    documents::Documents,
    profiles::{self, Profiles},
};
use crate::domain::{
    comparison::Comparison,
    course::ChapterId,
    document::DocumentId,
    exam_format::{Format, Hints, SchoolYear},
    marked_copy::Seen,
    mock_exam::{FilledCopy, Mark, MockExam, MockExamId, Settings},
    profile::{Invalid, ProfileId},
    subject::SubjectId,
};

/// Stockage des sujets blancs. Chaque accès porte le profil propriétaire.
pub trait MockExams {
    type Error;

    /// Le range sous l'enseignant actuel de la matière et cette année. Choisi de nouveau, il
    /// y est rangé de nouveau.
    fn insert_example(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        document: &DocumentId,
        year: SchoolYear,
        now_utc: i64,
    ) -> Result<Write<()>, Self::Error>;
    /// Faux si le document n'était pas un exemple.
    fn delete_example(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
    /// Pour l'enseignant actuel de la matière. Relu des exemples à chaque appel. `None` si
    /// la matière n'existe pas.
    fn load_format(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        year: SchoolYear,
    ) -> Result<Option<(Format, Hints)>, Self::Error>;
    fn save_hints(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        year: SchoolYear,
        hints: &Hints,
    ) -> Result<bool, Self::Error>;
    /// Fige le format, les exemples lus et les notions des chapitres.
    fn insert_mock(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        chapters: &[ChapterId],
        settings: Settings,
        year: SchoolYear,
        now_utc: i64,
    ) -> Result<Write<MockExam>, Self::Error>;
    /// N'écrit rien. `Done(None)` sans sujet blanc composé pour le même enseignant et la
    /// même année.
    fn compare_copy(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Write<Option<Comparison>>, Self::Error>;
    fn load_mock(
        &self,
        owner: &ProfileId,
        id: &MockExamId,
    ) -> Result<Option<MockExam>, Self::Error>;
    /// Du plus récent au plus ancien. `None` si la matière n'existe pas.
    fn list_mocks(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
    ) -> Result<Option<Vec<MockExam>>, Self::Error>;
    /// Annule aussi ses tâches. Les photos restent des documents.
    fn delete_mock(
        &self,
        owner: &ProfileId,
        id: &MockExamId,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
    /// Rattacher à un autre sujet efface les corrections. Au même, ne change rien.
    fn attach_filled(
        &self,
        owner: &ProfileId,
        id: &MockExamId,
        document: &DocumentId,
    ) -> Result<Write<FilledCopy>, Self::Error>;
    fn detach_filled(&self, owner: &ProfileId, document: &DocumentId) -> Result<bool, Self::Error>;
    fn load_filled(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Option<FilledCopy>, Self::Error>;
    fn list_filled(
        &self,
        owner: &ProfileId,
        id: &MockExamId,
    ) -> Result<Option<Vec<DocumentId>>, Self::Error>;
    /// Écrit les corrections de l'élève, sans toucher à celles de l'analyse. `Stale` si
    /// quoi que ce soit a changé depuis `seen`.
    fn save_marks(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        marks: &[Mark],
    ) -> Result<Write<FilledCopy>, Self::Error>;
}

fn found<T, E>(read: Result<Option<T>, E>) -> Result<T, Error<E>> {
    read.map_err(Error::Storage)?.ok_or(Error::NotFound)
}

fn year<S: Profiles>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<SchoolYear, Error<S::Error>> {
    profiles::today(store, owner, now_utc).map(SchoolYear::of)
}

/// Choisit un document comme exemple de cette matière : un ancien sujet, ou une copie
/// corrigée. Il ne compte qu'une fois son texte relu par l'élève. Pris à une autre matière,
/// il en arrête les compositions en cours, comme [`drop_example`].
///
/// Il est rangé sous l'enseignant actuel de la matière et l'année scolaire en cours. Une
/// copie corrigée suit l'enseignant et la date de son évaluation. Après un changement
/// d'enseignant, le choisir de nouveau le range sous le nouveau. Un sujet blanc de Memora est
/// refusé, ou ne compte pas s'il n'est reconnu qu'ensuite.
pub fn choose_example<S, E>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<(), Error<E>>
where
    S: MockExams<Error = E> + Profiles<Error = E>,
{
    let year = year(store, owner, now_utc)?;
    written(store.insert_example(owner, subject, document, year, now_utc))
}

/// Le document reste, mais ne part plus : les compositions en cours d'après lui sont
/// annulées. Les sujets déjà composés gardent le format de leur préparation.
pub fn drop_example<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<bool, Error<S::Error>> {
    store
        .delete_example(owner, document, now_utc)
        .map_err(Error::Storage)
}

/// Format des contrôles de cette matière, pour son enseignant actuel et l'année scolaire en
/// cours : [`Format::aside`] liste les exemples des autres. [`Format::asks`] liste ce qu'il reste à demander
/// à l'élève, et [`Format::is_generic`] dit qu'aucun exemple ne le confirme.
pub fn format<S, E>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    now_utc: i64,
) -> Result<Format, Error<E>>
where
    S: MockExams<Error = E> + Profiles<Error = E>,
{
    let year = year(store, owner, now_utc)?;
    found(store.load_format(owner, subject, year)).map(|(format, _)| format)
}

pub fn hints<S, E>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    now_utc: i64,
) -> Result<Hints, Error<E>>
where
    S: MockExams<Error = E> + Profiles<Error = E>,
{
    let year = year(store, owner, now_utc)?;
    found(store.load_format(owner, subject, year)).map(|(_, hints)| hints)
}

/// Remplace ce que l'élève dit des contrôles de son professeur actuel, cette année. Une
/// observation l'emporte.
pub fn set_hints<S, E>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    hints: Hints,
    now_utc: i64,
) -> Result<(), Error<E>>
where
    S: MockExams<Error = E> + Profiles<Error = E>,
{
    let hints = hints.normalized().map_err(Error::Invalid)?;
    let year = year(store, owner, now_utc)?;
    match store.save_hints(owner, subject, year, &hints) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::NotFound),
        Err(cause) => Err(Error::Storage(cause)),
    }
}

/// Prépare un sujet, encore sans question. N'envoie rien : la suite est
/// [`extractions::preview`](super::extractions::preview) avec son identifiant.
pub fn prepare<S, E>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    chapters: &[ChapterId],
    settings: Settings,
    now_utc: i64,
) -> Result<MockExam, Error<E>>
where
    S: MockExams<Error = E> + Profiles<Error = E>,
{
    let mut chapters = chapters.to_vec();
    chapters.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    chapters.dedup();
    if chapters.is_empty() {
        return Err(Error::Invalid(Invalid::NoChapter));
    }
    let year = year(store, owner, now_utc)?;
    written(store.insert_mock(owner, subject, &chapters, settings, year, now_utc))
}

/// Compare une vraie copie validée au dernier sujet blanc composé pour la même matière, le
/// même enseignant et la même année : types, structure, barème et difficulté observée.
/// `None` s'il n'y en a pas. Refusé tant que l'élève n'a pas relu toutes les questions de la
/// copie. N'écrit rien : la copie n'affine le format que si l'élève la choisit comme
/// exemple, avec [`choose_example`].
pub fn compare<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<Comparison>, Error<S::Error>> {
    written(store.compare_copy(owner, document))
}

pub fn open<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    id: &MockExamId,
) -> Result<MockExam, Error<S::Error>> {
    found(store.load_mock(owner, id))
}

pub fn of_subject<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
) -> Result<Vec<MockExam>, Error<S::Error>> {
    found(store.list_mocks(owner, subject))
}

/// Supprime le sujet et ses corrections, même pendant une analyse. Définitif.
pub fn delete<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    id: &MockExamId,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    match store.delete_mock(owner, id, now_utc) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::NotFound),
        Err(cause) => Err(Error::Storage(cause)),
    }
}

/// Rattache la photo d'un sujet rempli. Refusé pour un exemple ou la copie d'une vraie
/// évaluation : les deux ne se mélangent jamais.
pub fn attach<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    id: &MockExamId,
    document: &DocumentId,
) -> Result<FilledCopy, Error<S::Error>> {
    written(store.attach_filled(owner, id, document))
}

/// Détache la photo et efface ses corrections. Le document et le sujet restent.
pub fn detach<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<bool, Error<S::Error>> {
    store.detach_filled(owner, document).map_err(Error::Storage)
}

/// La copie remplie, sa correction question par question et son total indicatif.
pub fn filled<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<FilledCopy>, Error<E>>
where
    S: MockExams<Error = E> + Documents<Error = E>,
{
    // Le document d'un autre est introuvable, pas seulement sans sujet.
    found(store.load_document(owner, document))?;
    store.load_filled(owner, document).map_err(Error::Storage)
}

/// Copies remplies de ce sujet.
pub fn copies<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    id: &MockExamId,
) -> Result<Vec<DocumentId>, Error<S::Error>> {
    found(store.list_filled(owner, id))
}

/// Enregistre les corrections de l'élève, une par question. `Mark::confirmed` est à lui :
/// un client ne le met à vrai que sur son geste. `seen` est celui de la copie ouverte.
pub fn correct<S: MockExams>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    seen: &Seen,
    marks: &[Mark],
) -> Result<FilledCopy, Error<S::Error>> {
    written(store.save_marks(owner, document, seen, marks))
}
