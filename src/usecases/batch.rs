//! Saisie groupée : vérifier des lignes, puis créer celles qui sont confirmées.
//!
//! Raccourci facultatif au-dessus de la saisie unitaire. Une ligne part de
//! [`new_course::draft`] ou d'une suggestion du jour, et se crée par
//! [`new_course::submit`], avec les mêmes règles et la même clé.
use super::{
    Error,
    courses::{self, Courses},
    new_course::{self, NewCourses},
};
use crate::domain::{
    batch::Line,
    course::ChapterDetails,
    new_course::{ChapterChoice, NewCourse},
    profile::{Invalid, ProfileId},
    subject::{SubjectId, name_key},
};
use chrono::NaiveDate;
use std::collections::HashSet;

/// Ce qui empêche, ou empêcherait, de créer une ligne. Les numéros de ligne
/// partent de zéro, dans la liste reçue.
#[derive(Debug, PartialEq)]
pub enum Problem<E> {
    /// Ce que la saisie unitaire refuserait, ou l'échec de son enregistrement.
    Refused(Error<E>),
    /// Même cours qu'une ligne précédente, pas encore créée.
    SameCourse(usize),
    /// Clé de soumission d'une ligne précédente, ou d'une ligne déjà créée : la
    /// ligne a été copiée sans en recevoir une nouvelle, et la soumettre rendrait
    /// le cours de l'autre.
    SameKey(usize),
}

/// Ce qui distingue un cours : matière, titre du chapitre, titre affiché, date.
type Identity = (SubjectId, String, String, NaiveDate);

/// Vérifie les lignes pas encore créées, confirmées ou non, sans rien écrire.
/// Le résultat suit l'ordre des lignes, `None` valant aucun problème relevé.
///
/// C'est un avertissement, qui ne doit pas bloquer l'envoi : [`submit`] revérifie
/// chaque ligne. Un [`Problem::SameCourse`] peut viser une ligne non confirmée,
/// qui ne gênera pas. Une ligne dont `created` a été perdu est signalée en
/// doublon, alors que sa clé rend le cours déjà créé : garder les [`Line`].
pub fn check<S, E>(store: &S, owner: &ProfileId, lines: &[Line]) -> Vec<Option<Problem<E>>>
where
    S: Courses<Error = E>,
{
    let mut seen: Vec<(usize, Identity)> = Vec::new();
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if line.created.is_some() {
                return None;
            }
            if let Some(first) = same_key(lines, index) {
                return Some(Problem::SameKey(first));
            }
            let identity = match identity(store, owner, &line.form) {
                Ok(identity) => identity,
                Err(error) => return Some(Problem::Refused(error)),
            };
            if let Some((first, _)) = seen.iter().find(|(_, other)| *other == identity) {
                return Some(Problem::SameCourse(*first));
            }
            seen.push((index, identity));
            None
        })
        .collect()
}

/// Crée les lignes confirmées qui ne le sont pas encore, chacune à part : un
/// échec n'arrête pas les suivantes et ne change le contenu d'aucune. Rappeler
/// avec les mêmes lignes ne rejoue que celles restées sans cours. Le résultat
/// suit l'ordre des lignes, `None` valant créée ou laissée de côté.
///
/// Tant que la liste est ouverte, y garder les lignes créées : la garde sur les
/// clés ne voit qu'elles. Une ligne ajoutée ou dupliquée reçoit une clé neuve
/// ([`new_course::draft`]).
pub fn submit<S: NewCourses>(
    store: &S,
    owner: &ProfileId,
    lines: &mut [Line],
) -> Vec<Option<Problem<S::Error>>> {
    (0..lines.len())
        .map(|index| {
            if !lines[index].confirmed || lines[index].created.is_some() {
                return None;
            }
            if let Some(first) = same_key(lines, index) {
                return Some(Problem::SameKey(first));
            }
            match new_course::submit(store, owner, lines[index].form.clone()) {
                Ok(created) => {
                    lines[index].created = Some(created);
                    None
                }
                Err(error) => Some(Problem::Refused(error)),
            }
        })
        .collect()
}

/// Ligne qui détient déjà la clé de la ligne `index`, pas encore créée : une
/// précédente, ou une créée où qu'elle soit.
fn same_key(lines: &[Line], index: usize) -> Option<usize> {
    let key = &lines[index].form.key;
    lines.iter().enumerate().position(|(other, line)| {
        other != index && (other < index || line.created.is_some()) && line.form.key == *key
    })
}

/// Applique à une ligne, en lecture seule, les refus de la saisie unitaire.
fn identity<S: Courses>(
    store: &S,
    owner: &ProfileId,
    form: &NewCourse,
) -> Result<Identity, Error<S::Error>> {
    let form = form.clone().normalized().map_err(Error::Invalid)?;
    courses::dated(&form.course)?;
    let subject = form
        .subject
        .ok_or(Error::Invalid(Invalid::MissingSubject))?;
    let mut chapters = courses::chapters(store, owner, &subject)?.into_iter();
    let (title, existing) = match form.chapter {
        ChapterChoice::Existing(id) => {
            let chapter = chapters.find(|c| c.id == id).ok_or(Error::NotFound)?;
            (chapter.details.title.clone(), Some(chapter))
        }
        ChapterChoice::Titled(title) => {
            let key = name_key(&title);
            let chapter = chapters.find(|c| name_key(&c.details.title) == key);
            (title, chapter)
        }
    };
    // Le titre enregistré du chapitre l'emporte sur celui saisi.
    let details = existing
        .as_ref()
        .map_or_else(|| ChapterDetails::new(title), |c| c.details.clone());
    let course = name_key(form.course.title_in(&details));
    let date = form.course.date;
    if let Some(chapter) = existing {
        let taken = courses::courses(store, owner, &chapter.id)?
            .iter()
            .any(|c| {
                c.details.date == date && name_key(c.details.title_in(&chapter.details)) == course
            });
        if taken {
            return Err(Error::Invalid(Invalid::DuplicateCourse));
        }
    }
    let mut notions = HashSet::new();
    if !form
        .notions
        .iter()
        .all(|n| notions.insert(name_key(&n.title)))
    {
        return Err(Error::Invalid(Invalid::DuplicateNotion));
    }
    Ok((subject, name_key(&details.title), course, date))
}
