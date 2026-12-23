//! Réglages des sons : lire et changer ceux d'un profil.
use super::Error;
use crate::domain::{profile::ProfileId, sound::SoundSettings};

pub trait Sounds {
    type Error;

    /// `None` si le profil n'existe pas.
    fn load_sounds(&self, owner: &ProfileId) -> Result<Option<SoundSettings>, Self::Error>;
    /// Faux, sans rien écrire, si le profil n'existe pas.
    fn save_sounds(&self, owner: &ProfileId, settings: SoundSettings) -> Result<bool, Self::Error>;
}

pub fn settings<S: Sounds>(store: &S, owner: &ProfileId) -> Result<SoundSettings, Error<S::Error>> {
    let found = store.load_sounds(owner).map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}

pub fn set<S: Sounds>(
    store: &S,
    owner: &ProfileId,
    settings: SoundSettings,
) -> Result<(), Error<S::Error>> {
    let saved = store.save_sounds(owner, settings);
    if saved.map_err(Error::Storage)? {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}
