//! Sauvegarde et restauration (#42). Appelé hors du fil d'affichage, chaque fois sur sa
//! propre connexion à la base.
use super::{FILE, Session};
use memora::{
    domain::{
        backup::{OnDuplicate, PictureWeight, Pictures, Preview, Summary},
        profile::{ProfileId, ProfileSummary},
    },
    storage::{Store, StoreError},
    usecases::backup,
};
use std::{fs::File, path::Path};

pub type BackupError = backup::Error<StoreError>;

fn store(folder: &Path) -> Result<Store, BackupError> {
    Store::open(folder.join(FILE)).map_err(backup::Error::Storage)
}

pub fn weigh(folder: &Path, owner: &ProfileId) -> Result<PictureWeight, BackupError> {
    backup::pictures(&store(folder)?, owner)
}

pub fn export(
    folder: &Path,
    owner: &ProfileId,
    now: i64,
    pictures: Pictures,
    path: &Path,
) -> Result<Summary, BackupError> {
    backup::export(&store(folder)?, owner, now, pictures, path)
}

/// L'archive ouverte reste celle qui sera restaurée.
pub fn inspect(folder: &Path, path: &Path) -> Result<(File, Preview), BackupError> {
    let mut file = backup::open(path)?;
    let preview = backup::inspect(&store(folder)?, &mut file)?;
    Ok((file, preview))
}

pub fn restore(
    folder: &Path,
    file: &mut File,
    duplicates: OnDuplicate,
) -> Result<ProfileSummary, BackupError> {
    backup::restore(&store(folder)?, file, duplicates)
}

impl Session {
    /// Instant courant, qui date une sauvegarde et la nomme.
    pub fn instant(&self) -> i64 {
        self.now()
    }
}
