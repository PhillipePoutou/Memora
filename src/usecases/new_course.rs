//! Saisie rapide : préremplir un brouillon, puis créer le cours et son J0.
use super::{
    Error,
    courses::{self, Write},
    profiles::Profiles,
};
use crate::domain::{
    course::CourseDetails,
    new_course::{ChapterChoice, CreatedCourse, NewCourse, RequestKey},
    profile::{Invalid, ProfileId},
};

pub trait NewCourses {
    type Error;
    /// Clé aléatoire, encore jamais employée. N'écrit rien.
    fn new_request_key(&self) -> Result<RequestKey, Self::Error>;
    /// Crée en une seule transaction le chapitre s'il manque, le cours, ses
    /// notions et le cycle du cours à sa date. Une clé déjà aboutie pour ce
    /// profil rend, sans rien écrire, le cours et le cycle créés alors, dans leur
    /// état actuel.
    fn insert_new_course(
        &self,
        owner: &ProfileId,
        form: &NewCourse,
    ) -> Result<Write<CreatedCourse>, Self::Error>;
}

/// Ouvre un formulaire daté du jour du profil à l'instant `now_utc` (secondes
/// Unix, données par le client). Rien n'est enregistré.
pub fn draft<S, E>(store: &S, owner: &ProfileId, now_utc: i64) -> Result<NewCourse, Error<E>>
where
    S: NewCourses<Error = E> + Profiles<Error = E>,
{
    let profile = store
        .load(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    let today = profile
        .details
        .time_zone
        .date_at(now_utc)
        .ok_or(Error::Invalid(Invalid::Date))?;
    courses::storable(today)?;
    Ok(NewCourse {
        key: store.new_request_key().map_err(Error::Storage)?,
        subject: None,
        chapter: ChapterChoice::Titled(String::new()),
        course: CourseDetails::new(today),
        notions: Vec::new(),
    })
}

/// Soumet le formulaire. En cas d'échec rien n'est écrit, et le même brouillon,
/// corrigé au besoin, peut être soumis à nouveau.
pub fn submit<S: NewCourses>(
    store: &S,
    owner: &ProfileId,
    form: NewCourse,
) -> Result<CreatedCourse, Error<S::Error>> {
    let form = form.normalized().map_err(Error::Invalid)?;
    courses::dated(&form.course)?;
    courses::written(store.insert_new_course(owner, &form))
}
