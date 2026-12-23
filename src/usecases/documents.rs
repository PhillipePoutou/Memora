//! Documents privés : ajouter des pages, les ordonner, cacher des zones, écrire leur
//! texte à la main, supprimer.
//!
//! Tout reste sur l'appareil. L'envoi à une analyse, facultatif, est dans
//! [`extractions`](super::extractions) : rien ici n'en dépend.
use super::{
    Error,
    courses::{Write, written},
};
use crate::domain::{
    document::{
        self, Certainty, Change, Document, DocumentId, MAX_PAGES, NewPage, PageEdit, PageId,
        Passage, Texts, Untrusted,
    },
    picture::Picture,
    profile::{Invalid, ProfileId},
    redaction,
};

/// Stockage des documents. Chaque accès porte le profil propriétaire : le document
/// d'un autre profil est introuvable, comme un document absent.
pub trait Documents {
    type Error;

    /// `None` si le profil n'existe pas.
    fn insert_document(
        &self,
        owner: &ProfileId,
        title: Option<&str>,
        pages: &[NewPage],
    ) -> Result<Option<Document>, Self::Error>;
    /// Du plus récent au plus ancien, sans les images.
    fn list_documents(&self, owner: &ProfileId) -> Result<Vec<Document>, Self::Error>;
    fn load_document(
        &self,
        owner: &ProfileId,
        id: &DocumentId,
    ) -> Result<Option<Document>, Self::Error>;
    /// Page d'origine, avec ses zones si elles se relisent.
    fn load_page(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        page: &PageId,
    ) -> Result<Option<(Picture, Option<PageEdit>)>, Self::Error>;
    /// Applique une modification déjà mise en forme. Si le contenu change, l'analyse en
    /// cours est annulée dans la même transaction.
    fn change_document(
        &self,
        owner: &ProfileId,
        id: &DocumentId,
        version: i64,
        change: &Change,
        now_utc: i64,
    ) -> Result<Write<Document>, Self::Error>;
    /// Efface les pages, les textes et les tâches. Faux si le document n'existe pas.
    fn delete_document(
        &self,
        owner: &ProfileId,
        id: &DocumentId,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
    fn load_texts(&self, owner: &ProfileId, id: &DocumentId) -> Result<Option<Texts>, Self::Error>;
    /// Texte de l'élève. `version` vaut 0 s'il n'y en a pas encore.
    fn save_text(
        &self,
        owner: &ProfileId,
        id: &DocumentId,
        version: i64,
        passages: &[Passage],
    ) -> Result<Write<Texts>, Self::Error>;
}

fn found<T, E>(read: Result<Option<T>, E>) -> Result<T, Error<E>> {
    read.map_err(Error::Storage)?.ok_or(Error::NotFound)
}

/// Crée un document avec ses pages, dans l'ordre donné. Le nom des fichiers d'origine
/// n'est pas demandé : il n'est donc jamais gardé.
pub fn create<S: Documents>(
    store: &S,
    owner: &ProfileId,
    title: Option<&str>,
    pages: &[NewPage],
) -> Result<Document, Error<S::Error>> {
    let title = document::title(title).map_err(Error::Invalid)?;
    match pages.len() {
        0 => return Err(Error::Invalid(Invalid::NoPage)),
        1..=MAX_PAGES => {}
        _ => return Err(Error::Invalid(Invalid::TooManyPages)),
    }
    found(store.insert_document(owner, title.as_deref(), pages))
}

pub fn list<S: Documents>(store: &S, owner: &ProfileId) -> Result<Vec<Document>, Error<S::Error>> {
    store.list_documents(owner).map_err(Error::Storage)
}

pub fn open<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
) -> Result<Document, Error<S::Error>> {
    found(store.load_document(owner, id))
}

/// Page d'origine, entière, pour l'élève seul.
pub fn original<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
    page: &PageId,
) -> Result<Picture, Error<S::Error>> {
    found(store.load_page(owner, id, page)).map(|(picture, _)| picture)
}

/// La même page masquée et recadrée, telle qu'elle partirait. Le calcul est lourd.
pub fn redacted<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
    page: &PageId,
) -> Result<Picture, Error<S::Error>> {
    let (picture, edit) = found(store.load_page(owner, id, page))?;
    edit.and_then(|edit| redaction::outgoing(&picture, &edit))
        .ok_or(Error::Invalid(Invalid::DocumentPicture))
}

/// `version` est celle du document ouvert.
pub fn change<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
    version: i64,
    change: Change,
    now_utc: i64,
) -> Result<Document, Error<S::Error>> {
    let change = match change {
        Change::Title(raw) => {
            Change::Title(document::title(raw.as_deref()).map_err(Error::Invalid)?)
        }
        other => other,
    };
    written(store.change_document(owner, id, version, &change, now_utc))
}

/// Efface l'original et tout ce qui en vient, même pendant une analyse : sa réponse
/// sera jetée. Définitif.
pub fn delete<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    match store.delete_document(owner, id, now_utc) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::NotFound),
        Err(cause) => Err(Error::Storage(cause)),
    }
}

/// Texte lu et texte de l'élève, chacun à part.
pub fn texts<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
) -> Result<Texts, Error<S::Error>> {
    found(store.load_texts(owner, id))
}

/// Enregistre le texte saisi ou corrigé par l'élève, page par page. C'est la saisie
/// manuelle, toujours possible, et la seule façon de vérifier un texte lu. Les pages
/// sans texte ne sont pas citées. `version` est celle du texte de l'élève, 0 sans lui.
pub fn write<S: Documents>(
    store: &S,
    owner: &ProfileId,
    id: &DocumentId,
    version: i64,
    pages: &[(PageId, String)],
) -> Result<Texts, Error<S::Error>> {
    let passages: Vec<Passage> = pages
        .iter()
        .map(|(page, text)| Passage {
            page: page.clone(),
            certainty: Certainty::Sure,
            text: Untrusted::new(text.trim()),
        })
        .filter(|passage| !passage.text.is_blank())
        .collect();
    if passages.is_empty() {
        return Err(Error::Invalid(Invalid::EmptyTranscript));
    }
    if !document::within_bounds(&passages) {
        return Err(Error::Invalid(Invalid::TranscriptTooLong));
    }
    written(store.save_text(owner, id, version, &passages))
}
