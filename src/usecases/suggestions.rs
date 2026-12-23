//! Suggestions du jour : un brouillon de saisie par matière de l'emploi du temps.
//!
//! Rien n'est écrit ici : seule la soumission d'un brouillon par
//! [`new_course::submit`](super::new_course::submit) crée un cours. Sans emploi
//! du temps, la saisie libre part de [`new_course::draft`].
use super::{
    Error,
    new_course::{self, NewCourses},
    profiles::{self, Profiles},
    timetable::{self, Timetables},
};
use crate::domain::{profile::ProfileId, suggestion::Suggestion};

/// Suggestions du jour du profil à l'instant `now_utc` (secondes Unix, données
/// par le client). Vide si aucun cours n'a lieu ce jour.
pub fn today<S, E>(store: &S, owner: &ProfileId, now_utc: i64) -> Result<Vec<Suggestion>, Error<E>>
where
    S: NewCourses<Error = E> + Profiles<Error = E> + Timetables<Error = E>,
{
    let date = profiles::today(store, owner, now_utc)?;
    timetable::day(store, owner, date)?
        .lessons()
        .into_iter()
        .map(|lesson| {
            let mut draft = new_course::draft(store, owner, now_utc)?;
            draft.subject = Some(lesson.subject.clone());
            // La date du jour lu, même si le fuseau change entre-temps.
            draft.course.date = date;
            Ok(Suggestion { lesson, draft })
        })
        .collect()
}
