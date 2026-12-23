use super::{Error, profiles::Profiles};
use crate::domain::{
    color::Color,
    profile::{Invalid, ProfileId},
    subject::{IconId, PALETTE, Subject, SubjectDetails, SubjectId, name_key, suggested_names},
};

/// Résultat d'une écriture de matière.
#[derive(Debug, PartialEq)]
pub enum Write {
    Done(Subject),
    /// Le profil, ou la matière de ce profil, n'existe pas.
    Missing,
    Stale,
    /// Une autre matière du profil porte ce nom.
    Duplicate,
}

/// Stockage des matières. Chaque écriture est atomique, et chaque accès porte le
/// profil propriétaire.
pub trait Subjects {
    type Error;
    fn insert_subject(
        &self,
        owner: &ProfileId,
        details: &SubjectDetails,
    ) -> Result<Write, Self::Error>;
    fn load_subject(
        &self,
        owner: &ProfileId,
        id: &SubjectId,
    ) -> Result<Option<Subject>, Self::Error>;
    /// De la plus ancienne à la plus récente, `None` si le profil n'existe pas.
    fn list_subjects(&self, owner: &ProfileId) -> Result<Option<Vec<Subject>>, Self::Error>;
    /// Remplace les informations si `version` est encore la version courante.
    fn update_subject(
        &self,
        owner: &ProfileId,
        id: &SubjectId,
        version: i64,
        details: &SubjectDetails,
    ) -> Result<Write, Self::Error>;
}

fn written<E>(write: Write) -> Result<Subject, Error<E>> {
    match write {
        Write::Done(subject) => Ok(subject),
        Write::Missing => Err(Error::NotFound),
        Write::Stale => Err(Error::Conflict),
        Write::Duplicate => Err(Error::Invalid(Invalid::DuplicateSubject)),
    }
}

/// Ajoute une matière, proposée ou libre.
pub fn create<S: Subjects>(
    store: &S,
    owner: &ProfileId,
    details: SubjectDetails,
) -> Result<Subject, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    written(
        store
            .insert_subject(owner, &details)
            .map_err(Error::Storage)?,
    )
}

pub fn get<S: Subjects>(
    store: &S,
    owner: &ProfileId,
    id: &SubjectId,
) -> Result<Subject, Error<S::Error>> {
    store
        .load_subject(owner, id)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

pub fn list<S: Subjects>(store: &S, owner: &ProfileId) -> Result<Vec<Subject>, Error<S::Error>> {
    store
        .list_subjects(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Renomme ou corrige une matière. `version` est celle qui a été lue.
pub fn update<S: Subjects>(
    store: &S,
    owner: &ProfileId,
    id: &SubjectId,
    version: i64,
    details: SubjectDetails,
) -> Result<Subject, Error<S::Error>> {
    let details = details.normalized().map_err(Error::Invalid)?;
    written(
        store
            .update_subject(owner, id, version, &details)
            .map_err(Error::Storage)?,
    )
}

/// Change la couleur à partir d'une saisie HEX. Une saisie invalide est refusée
/// et la couleur précédente reste enregistrée.
pub fn recolor<S: Subjects>(
    store: &S,
    owner: &ProfileId,
    id: &SubjectId,
    version: i64,
    hex: &str,
) -> Result<Subject, Error<S::Error>> {
    let color: Color = hex.parse().map_err(Error::Invalid)?;
    let current = get(store, owner, id)?;
    let details = SubjectDetails {
        color,
        ..current.details
    };
    update(store, owner, id, version, details)
}

/// Change le pictogramme sans toucher au reste. Un identifiant mal formé est
/// refusé et le précédent reste enregistré.
pub fn change_icon<S: Subjects>(
    store: &S,
    owner: &ProfileId,
    id: &SubjectId,
    version: i64,
    icon: &str,
) -> Result<Subject, Error<S::Error>> {
    let icon: IconId = icon.parse().map_err(Error::Invalid)?;
    let current = get(store, owner, id)?;
    let details = SubjectDetails {
        icon,
        ..current.details
    };
    update(store, owner, id, version, details)
}

/// Matières proposées pour le niveau actuel et pas encore ajoutées. Rien n'est
/// écrit : l'élève choisit, puis appelle [`create`].
pub fn suggestions<S, E>(store: &S, owner: &ProfileId) -> Result<Vec<SubjectDetails>, Error<E>>
where
    S: Profiles<Error = E> + Subjects<Error = E>,
{
    let profile = store
        .load(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    let Some(program) = profile.details.program else {
        return Ok(Vec::new());
    };
    let added = list(store, owner)?;
    let taken: Vec<String> = added.iter().map(|s| name_key(&s.details.name)).collect();
    // Les couleurs les moins portées d'abord.
    let mut colors = PALETTE;
    colors.sort_by_key(|color| added.iter().filter(|s| s.details.color == *color).count());
    Ok(suggested_names(&program)
        .into_iter()
        .filter(|name| !taken.contains(&name_key(name)))
        .zip(colors.into_iter().cycle())
        .map(|(name, color)| SubjectDetails::new(name, color))
        .collect())
}
