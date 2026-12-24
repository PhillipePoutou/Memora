use super::Error;
use crate::domain::{
    course::{
        Chapter, ChapterDetails, ChapterId, Course, CourseDetails, CourseId, Notion, NotionDetails,
        NotionId,
    },
    cycle::{Cycle, CycleId, Target},
    profile::{Invalid, ProfileId},
    subject::SubjectId,
};
use chrono::{Datelike, NaiveDate};

/// Résultat d'une écriture dans la structure des connaissances.
#[derive(Debug, PartialEq)]
pub enum Write<T> {
    Done(T),
    /// L'objet visé ou son parent n'existe pas dans ce profil.
    Missing,
    Stale,
    /// Saisie incompatible avec ce qui est enregistré.
    Refused(Invalid),
}

/// Stockage des chapitres, cours, notions et cycles. Chaque écriture est
/// atomique, chaque accès porte le profil propriétaire, et une liste vaut `None`
/// si son parent n'existe pas dans ce profil.
pub trait Courses {
    type Error;

    fn insert_chapter(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        details: &ChapterDetails,
    ) -> Result<Write<Chapter>, Self::Error>;
    fn load_chapter(
        &self,
        owner: &ProfileId,
        id: &ChapterId,
    ) -> Result<Option<Chapter>, Self::Error>;
    /// Du plus ancien au plus récent.
    fn list_chapters(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
    ) -> Result<Option<Vec<Chapter>>, Self::Error>;
    fn update_chapter(
        &self,
        owner: &ProfileId,
        id: &ChapterId,
        version: i64,
        details: &ChapterDetails,
    ) -> Result<Write<Chapter>, Self::Error>;

    fn insert_course(
        &self,
        owner: &ProfileId,
        chapter: &ChapterId,
        details: &CourseDetails,
    ) -> Result<Write<Course>, Self::Error>;
    fn load_course(&self, owner: &ProfileId, id: &CourseId) -> Result<Option<Course>, Self::Error>;
    /// Par date, puis par ordre de saisie.
    fn list_courses(
        &self,
        owner: &ProfileId,
        chapter: &ChapterId,
    ) -> Result<Option<Vec<Course>>, Self::Error>;
    fn update_course(
        &self,
        owner: &ProfileId,
        id: &CourseId,
        version: i64,
        details: &CourseDetails,
    ) -> Result<Write<Course>, Self::Error>;

    /// La notion est placée après les autres.
    fn insert_notion(
        &self,
        owner: &ProfileId,
        course: &CourseId,
        details: &NotionDetails,
    ) -> Result<Write<Notion>, Self::Error>;
    /// Dans l'ordre choisi.
    fn list_notions(
        &self,
        owner: &ProfileId,
        course: &CourseId,
    ) -> Result<Option<Vec<Notion>>, Self::Error>;
    fn update_notion(
        &self,
        owner: &ProfileId,
        id: &NotionId,
        version: i64,
        details: &NotionDetails,
    ) -> Result<Write<Notion>, Self::Error>;
    /// `version` est celle du cours, `order` cite chacune de ses notions.
    fn reorder_notions(
        &self,
        owner: &ProfileId,
        course: &CourseId,
        version: i64,
        order: &[NotionId],
    ) -> Result<Write<Course>, Self::Error>;

    fn insert_cycle(
        &self,
        owner: &ProfileId,
        target: &Target,
        start: NaiveDate,
    ) -> Result<Write<Cycle>, Self::Error>;
    fn load_cycle(&self, owner: &ProfileId, id: &CycleId) -> Result<Option<Cycle>, Self::Error>;
    /// Cycles de cette seule cible, du plus ancien au plus récent.
    fn list_cycles(
        &self,
        owner: &ProfileId,
        target: &Target,
    ) -> Result<Option<Vec<Cycle>>, Self::Error>;
}

pub(super) fn written<T, E>(write: Result<Write<T>, E>) -> Result<T, Error<E>> {
    match write.map_err(Error::Storage)? {
        Write::Done(value) => Ok(value),
        Write::Missing => Err(Error::NotFound),
        Write::Stale => Err(Error::Conflict),
        Write::Refused(cause) => Err(Error::Invalid(cause)),
    }
}

fn found<T, E>(read: Result<Option<T>, E>) -> Result<T, Error<E>> {
    read.map_err(Error::Storage)?.ok_or(Error::NotFound)
}

pub fn create_chapter<S: Courses>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    details: ChapterDetails,
) -> Result<Chapter, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    written(store.insert_chapter(owner, subject, &details))
}

pub fn chapter<S: Courses>(
    store: &S,
    owner: &ProfileId,
    id: &ChapterId,
) -> Result<Chapter, Error<S::Error>> {
    found(store.load_chapter(owner, id))
}

pub fn chapters<S: Courses>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
) -> Result<Vec<Chapter>, Error<S::Error>> {
    found(store.list_chapters(owner, subject))
}

pub fn update_chapter<S: Courses>(
    store: &S,
    owner: &ProfileId,
    id: &ChapterId,
    version: i64,
    details: ChapterDetails,
) -> Result<Chapter, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    written(store.update_chapter(owner, id, version, &details))
}

pub(super) fn storable<E>(date: NaiveDate) -> Result<(), Error<E>> {
    if (1..=9999).contains(&date.year()) {
        Ok(())
    } else {
        Err(Error::Invalid(Invalid::Date))
    }
}

/// Dates écrivables, et échéance qui ne précède pas le cours.
pub(super) fn dated<E>(details: &CourseDetails) -> Result<(), Error<E>> {
    storable(details.date)?;
    let Some(deadline) = details.deadline else {
        return Ok(());
    };
    storable(deadline)?;
    if deadline < details.date {
        return Err(Error::Invalid(Invalid::Deadline));
    }
    Ok(())
}

/// Ajoute un cours daté, sans ouvrir de cycle.
pub fn create_course<S: Courses>(
    store: &S,
    owner: &ProfileId,
    chapter: &ChapterId,
    details: CourseDetails,
) -> Result<Course, Error<S::Error>> {
    dated(&details)?;
    written(store.insert_course(owner, chapter, &details.normalized()))
}

pub fn course<S: Courses>(
    store: &S,
    owner: &ProfileId,
    id: &CourseId,
) -> Result<Course, Error<S::Error>> {
    found(store.load_course(owner, id))
}

pub fn courses<S: Courses>(
    store: &S,
    owner: &ProfileId,
    chapter: &ChapterId,
) -> Result<Vec<Course>, Error<S::Error>> {
    found(store.list_courses(owner, chapter))
}

/// Corriger la date d'un cours recale le J0 de ses cycles et de ceux de ses notions tant
/// qu'aucune séance n'est validée. Ensuite, ni le cycle ni l'historique ne changent.
pub fn update_course<S: Courses>(
    store: &S,
    owner: &ProfileId,
    id: &CourseId,
    version: i64,
    details: CourseDetails,
) -> Result<Course, Error<S::Error>> {
    dated(&details)?;
    written(store.update_course(owner, id, version, &details.normalized()))
}

pub fn add_notion<S: Courses>(
    store: &S,
    owner: &ProfileId,
    course: &CourseId,
    details: NotionDetails,
) -> Result<Notion, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    written(store.insert_notion(owner, course, &details))
}

pub fn notions<S: Courses>(
    store: &S,
    owner: &ProfileId,
    course: &CourseId,
) -> Result<Vec<Notion>, Error<S::Error>> {
    found(store.list_notions(owner, course))
}

/// Renomme une notion ou change son signal de difficulté.
pub fn update_notion<S: Courses>(
    store: &S,
    owner: &ProfileId,
    id: &NotionId,
    version: i64,
    details: NotionDetails,
) -> Result<Notion, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    written(store.update_notion(owner, id, version, &details))
}

pub fn reorder_notions<S: Courses>(
    store: &S,
    owner: &ProfileId,
    course: &CourseId,
    version: i64,
    order: &[NotionId],
) -> Result<Course, Error<S::Error>> {
    written(store.reorder_notions(owner, course, version, order))
}

/// Ouvre un cycle actif sur une cible choisie. Son J0 est attendu le jour `start`.
pub fn open_cycle<S: Courses>(
    store: &S,
    owner: &ProfileId,
    target: &Target,
    start: NaiveDate,
) -> Result<Cycle, Error<S::Error>> {
    storable(start)?;
    written(store.insert_cycle(owner, target, start))
}

pub fn cycle<S: Courses>(
    store: &S,
    owner: &ProfileId,
    id: &CycleId,
) -> Result<Cycle, Error<S::Error>> {
    found(store.load_cycle(owner, id))
}

pub fn cycles<S: Courses>(
    store: &S,
    owner: &ProfileId,
    target: &Target,
) -> Result<Vec<Cycle>, Error<S::Error>> {
    found(store.list_cycles(owner, target))
}
