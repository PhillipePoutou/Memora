//! Rattachement d'un profil local à un compte : aperçu, accord, puis réponse du
//! service. Le cœur n'envoie rien, le client porte la demande.
//!
//! Aucun autre cas d'usage ne lit ce rattachement : avec ou sans compte, session
//! valable ou expirée, les révisions locales sont les mêmes.
use super::{Error, profiles::Profiles};
use crate::domain::{
    account::{AccountId, AttachPreview, AttachRequest, Kept, Link, RemoteProfileId},
    profile::ProfileId,
};

/// Issue d'une écriture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    Done(T),
    Missing,
    /// Profil modifié depuis l'aperçu, ou rattachement différent.
    Stale,
}

impl<T> Outcome<T> {
    fn or_error<E>(self) -> Result<T, Error<E>> {
        match self {
            Self::Done(value) => Ok(value),
            Self::Missing => Err(Error::NotFound),
            Self::Stale => Err(Error::Conflict),
        }
    }
}

pub trait Accounts {
    type Error;

    /// `None` si le profil n'existe pas.
    fn load_link(&self, owner: &ProfileId) -> Result<Option<Link>, Self::Error>;
    /// Note l'accord si le profil est encore à `version`. Un accord déjà donné pour ce
    /// compte et resté sans réponse garde sa clé.
    fn begin_link(
        &self,
        owner: &ProfileId,
        version: i64,
        account: &AccountId,
    ) -> Result<Outcome<AttachRequest>, Self::Error>;
    /// Enregistre la réponse à la demande `request_key`.
    fn finish_link(
        &self,
        owner: &ProfileId,
        request_key: &str,
        remote: &RemoteProfileId,
    ) -> Result<Outcome<Link>, Self::Error>;
    /// Faux si le profil n'existe pas.
    fn remove_link(&self, owner: &ProfileId) -> Result<bool, Self::Error>;
    fn remove_account(&self, account: &AccountId) -> Result<(), Self::Error>;
}

pub fn link<S: Accounts>(store: &S, owner: &ProfileId) -> Result<Link, Error<S::Error>> {
    let found = store.load_link(owner).map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}

/// Ce qui partira et ce qui restera. N'écrit rien : fermer l'aperçu suffit à refuser.
pub fn preview<S: Profiles>(
    store: &S,
    owner: &ProfileId,
) -> Result<AttachPreview, Error<S::Error>> {
    let profile = store.load(owner).map_err(Error::Storage)?;
    let profile = profile.ok_or(Error::NotFound)?;
    Ok(AttachPreview {
        version: profile.version,
        name: profile.details.name,
        kept: Kept::ALL,
    })
}

/// Accord explicite de l'élève sur l'aperçu de cette `version`. Rend la demande à
/// envoyer. Sans réponse du service, montrer l'aperçu et confirmer de nouveau rend la
/// même clé. `Conflict` si le profil a changé depuis, s'il est déjà rattaché, ou si une
/// demande attend pour un autre compte : `link` les distingue.
pub fn confirm<S: Accounts>(
    store: &S,
    owner: &ProfileId,
    version: i64,
    account: &AccountId,
) -> Result<AttachRequest, Error<S::Error>> {
    let begun = store.begin_link(owner, version, account);
    begun.map_err(Error::Storage)?.or_error()
}

/// Réponse du service. La recevoir deux fois est sans effet. `Conflict` si la demande a
/// été abandonnée entre-temps.
pub fn complete<S: Accounts>(
    store: &S,
    owner: &ProfileId,
    request_key: &str,
    remote: &RemoteProfileId,
) -> Result<Link, Error<S::Error>> {
    let finished = store.finish_link(owner, request_key, remote);
    finished.map_err(Error::Storage)?.or_error()
}

/// Oublie le rattachement, en attente ou non. Le profil et ses révisions restent.
/// Effacer la copie du service est une demande à part, que le client envoie avant, même
/// pour une demande en attente (docs/serveur.md).
pub fn detach<S: Accounts>(store: &S, owner: &ProfileId) -> Result<(), Error<S::Error>> {
    if store.remove_link(owner).map_err(Error::Storage)? {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

/// Compte supprimé : ses profils redeviennent locaux, sans rien perdre. Une simple
/// déconnexion n'appelle pas ceci.
pub fn forget<S: Accounts>(store: &S, account: &AccountId) -> Result<(), Error<S::Error>> {
    store.remove_account(account).map_err(Error::Storage)
}
