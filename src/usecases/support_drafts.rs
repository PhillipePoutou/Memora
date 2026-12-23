//! Supports assistés (MJ-IA-005) : choisir des passages, recevoir des suggestions, les
//! corriger, puis créer les seules cartes et fiches validées.
//!
//! La demande suit le chemin des autres analyses ([`extractions`](super::extractions)),
//! avec [`Purpose::Propose`](crate::domain::extraction::Purpose::Propose) et le brouillon
//! à la place du document. Seul [`accept`] crée des supports, par les mêmes contrôles et
//! la même écriture que la saisie manuelle. Sans fournisseur, celle-ci reste entière.
use super::{
    Error,
    courses::{Write, written},
};
use crate::domain::{
    course::NotionId,
    course_draft::LIFETIME_SECONDS,
    profile::{Invalid, ProfileId},
    support::SupportId,
    support_draft::{Proposal, Seen, Selection, SuggestionId, SupportDraft, SupportDraftId},
};

/// Correction d'une suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub proposal: Proposal,
    /// Notion du cours. Sans elle, le support sera relié au cours.
    pub notion: Option<NotionId>,
}

/// Stockage des brouillons de supports. Chaque accès porte le profil propriétaire.
pub trait SupportDrafts {
    type Error;

    /// Efface les brouillons de ce profil inchangés depuis `before_utc` compris.
    fn purge_support_drafts(&self, owner: &ProfileId, before_utc: i64) -> Result<(), Self::Error>;
    /// `Stale` si un passage n'est pas dans sa source telle qu'elle est maintenant.
    fn insert_support_draft(
        &self,
        owner: &ProfileId,
        selection: &Selection,
        now_utc: i64,
    ) -> Result<Write<SupportDraft>, Self::Error>;
    fn load_support_draft(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
    ) -> Result<Option<SupportDraft>, Self::Error>;
    /// Du plus récemment modifié au plus ancien.
    fn list_support_drafts(&self, owner: &ProfileId) -> Result<Vec<SupportDraft>, Self::Error>;
    /// Remplace une suggestion, ou la retire (`None`). Refusé si son support est créé.
    fn change_suggestion(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
        seen: &Seen,
        suggestion: &SuggestionId,
        edit: Option<&Edit>,
        now_utc: i64,
    ) -> Result<Write<SupportDraft>, Self::Error>;
    /// En une seule transaction : revérifie l'état vu et les doublons, crée les supports
    /// et note chacun sur sa suggestion. Celles déjà validées rendent leur support.
    fn accept_suggestions(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
        seen: &Seen,
        chosen: &[SuggestionId],
        despite_duplicates: bool,
        now_utc: i64,
    ) -> Result<Write<Vec<(SuggestionId, SupportId)>>, Self::Error>;
    fn delete_support_draft(
        &self,
        owner: &ProfileId,
        id: &SupportDraftId,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
}

fn purge<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    (store.purge_support_drafts(owner, now_utc - LIFETIME_SECONDS)).map_err(Error::Storage)
}

/// Enregistre les passages, notions et formats choisis. Rien ne part : l'envoi demande
/// son aperçu et son accord. Le texte d'un document doit être relu par l'élève.
pub fn start<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    selection: Selection,
    now_utc: i64,
) -> Result<SupportDraft, Error<S::Error>> {
    let selection = selection.normalized().map_err(Error::Invalid)?;
    written(store.insert_support_draft(owner, &selection, now_utc))
}

/// Brouillon, avec ses suggestions et ce qui a été écarté.
pub fn open<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    id: &SupportDraftId,
    now_utc: i64,
) -> Result<SupportDraft, Error<S::Error>> {
    purge(store, owner, now_utc)?;
    (store
        .load_support_draft(owner, id)
        .map_err(Error::Storage)?)
    .ok_or(Error::NotFound)
}

/// Tous les brouillons du profil : de quoi en reprendre un après une panne. Efface
/// d'abord ceux abandonnés depuis 30 jours : un client l'appelle au lancement.
pub fn list<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<Vec<SupportDraft>, Error<S::Error>> {
    purge(store, owner, now_utc)?;
    store.list_support_drafts(owner).map_err(Error::Storage)
}

/// Corrige une suggestion, même encore incomplète. `seen` est celui du brouillon ouvert.
pub fn edit<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    id: &SupportDraftId,
    seen: &Seen,
    suggestion: &SuggestionId,
    edit: Edit,
    now_utc: i64,
) -> Result<SupportDraft, Error<S::Error>> {
    written(store.change_suggestion(owner, id, seen, suggestion, Some(&edit), now_utc))
}

/// Retire une suggestion du brouillon.
pub fn remove<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    id: &SupportDraftId,
    seen: &Seen,
    suggestion: &SuggestionId,
    now_utc: i64,
) -> Result<SupportDraft, Error<S::Error>> {
    written(store.change_suggestion(owner, id, seen, suggestion, None, now_utc))
}

/// Crée les supports des suggestions choisies, tels qu'enregistrés dans le brouillon :
/// toutes, ou aucune si l'une est refusée. Les autres suggestions restent en attente.
/// `despite_duplicates` confirme après avoir montré leur `twin`. Répéter la validation
/// rend les mêmes supports sans rien écrire, même après un arrêt brutal, et ne recrée pas
/// un support supprimé depuis.
pub fn accept<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    id: &SupportDraftId,
    seen: &Seen,
    chosen: &[SuggestionId],
    despite_duplicates: bool,
    now_utc: i64,
) -> Result<Vec<(SuggestionId, SupportId)>, Error<S::Error>> {
    if chosen.is_empty() {
        return Err(Error::Invalid(Invalid::NoSuggestion));
    }
    written(store.accept_suggestions(owner, id, seen, chosen, despite_duplicates, now_utc))
}

/// Abandonne le brouillon et arrête son analyse. Les supports déjà créés restent. Faux
/// s'il n'existait pas.
pub fn discard<S: SupportDrafts>(
    store: &S,
    owner: &ProfileId,
    id: &SupportDraftId,
    now_utc: i64,
) -> Result<bool, Error<S::Error>> {
    store
        .delete_support_draft(owner, id, now_utc)
        .map_err(Error::Storage)
}
