//! Mascotte montrée ou masquée : lire et changer le choix d'un profil.
use super::Error;
use crate::domain::profile::ProfileId;

pub trait Mascot {
    type Error;

    /// `None` si le profil n'existe pas.
    fn load_mascot(&self, owner: &ProfileId) -> Result<Option<bool>, Self::Error>;
    /// Faux, sans rien écrire, si le profil n'existe pas.
    fn save_mascot(&self, owner: &ProfileId, shown: bool) -> Result<bool, Self::Error>;
}

/// Vrai si elle est montrée, ce qu'elle est au départ.
pub fn shown<S: Mascot>(store: &S, owner: &ProfileId) -> Result<bool, Error<S::Error>> {
    let found = store.load_mascot(owner).map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}

pub fn show<S: Mascot>(store: &S, owner: &ProfileId, shown: bool) -> Result<(), Error<S::Error>> {
    if store.save_mascot(owner, shown).map_err(Error::Storage)? {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}
