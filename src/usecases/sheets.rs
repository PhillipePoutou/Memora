//! Fiches mémo en blocs : créer, rouvrir, enregistrer, transférer et imprimer.
//!
//! Une fiche reste un support (#25) : bibliothèque, liaisons, historique, accès
//! depuis un J et suppression passent par [`supports`](super::supports).
use super::{Error, courses, courses::Write};
use crate::domain::{
    cycle::Target,
    print::Page,
    profile::{Invalid, ProfileId},
    sheet::Sheet,
    subject::SubjectId,
    support::{Support, SupportId},
};

/// Stockage des fiches en blocs, sous les mêmes règles que les autres supports.
pub trait Sheets {
    type Error;

    fn insert_sheet(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        sheet: &Sheet,
        links: &[Target],
    ) -> Result<Write<Support>, Self::Error>;
    /// Numéro et contenu d'une rédaction, la courante sans numéro. `None` pour
    /// une carte.
    fn load_sheet(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: Option<i64>,
    ) -> Result<Option<(i64, Sheet)>, Self::Error>;
    /// Ajoute une rédaction. La même deux fois de suite n'en ajoute pas.
    fn update_sheet(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: i64,
        sheet: &Sheet,
    ) -> Result<Write<Support>, Self::Error>;
}

/// Fiche ouverte : `version` se joint à l'enregistrement suivant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub version: i64,
    pub sheet: Sheet,
}

pub fn create<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    sheet: Sheet,
    links: &[Target],
) -> Result<Support, Error<S::Error>> {
    let sheet = sheet.normalized().map_err(Error::Invalid)?;
    courses::written(store.insert_sheet(owner, subject, &sheet, links))
}

fn load<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    version: Option<i64>,
) -> Result<Opened, Error<S::Error>> {
    let (version, sheet) = store
        .load_sheet(owner, id, version)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    Ok(Opened { version, sheet })
}

/// Une fiche saisie en texte simple s'ouvre en un seul bloc, sans être réécrite.
pub fn open<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
) -> Result<Opened, Error<S::Error>> {
    load(store, owner, id, None)
}

/// Rédaction de l'historique.
pub fn revision<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    version: i64,
) -> Result<Opened, Error<S::Error>> {
    load(store, owner, id, Some(version))
}

/// Enregistre la fiche entière, blocs ajoutés, retirés ou déplacés. `version` est
/// celle de la fiche ouverte.
pub fn save<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    version: i64,
    sheet: Sheet,
) -> Result<Support, Error<S::Error>> {
    let sheet = sheet.normalized().map_err(Error::Invalid)?;
    courses::written(store.update_sheet(owner, id, version, &sheet))
}

/// Fichier de la seule fiche, à transférer : ni propriétaire, ni identifiant, ni
/// matière, ni liaison. Refusé plutôt qu'illisible à l'arrivée.
pub fn export<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
) -> Result<String, Error<S::Error>> {
    let sheet = open(store, owner, id)?.sheet;
    file(&sheet).map_err(Error::Invalid)
}

/// Contenu du fichier d'une fiche déjà ouverte, relu avant d'être rendu. Sans accès au
/// stockage : un client l'écrit hors de son fil d'affichage.
pub fn file(sheet: &Sheet) -> Result<String, Invalid> {
    let file = sheet.encode();
    Sheet::decode(file.as_bytes())?;
    Ok(file)
}

/// Crée une fiche depuis un fichier reçu, dans la matière choisie.
pub fn import<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    file: &[u8],
) -> Result<Support, Error<S::Error>> {
    let sheet = Sheet::decode(file).map_err(Error::<S::Error>::Invalid)?;
    courses::written(store.insert_sheet(owner, subject, &sheet, &[]))
}

/// Ce qu'il faut imprimer de la fiche courante.
pub fn print<S: Sheets>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
) -> Result<Page, Error<S::Error>> {
    Ok(Page::new(open(store, owner, id)?.sheet))
}
