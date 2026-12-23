//! Exporter un profil dans un fichier, et le restaurer sur un autre appareil.
//!
//! Tout se passe sur l'appareil. L'écran avertit l'élève avant d'écrire : le
//! fichier n'est pas chiffré et Memora ne pourra pas l'effacer.
use crate::domain::{
    backup::{Export, MAX_BYTES, OnDuplicate, Preview, Refusal, Summary},
    profile::{ProfileId, ProfileSummary},
};
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write as _},
    path::Path,
};

/// Stockage capable de lire un profil entier et d'en recréer un.
pub trait Backups {
    type Error;

    /// Lecture cohérente du seul profil demandé. `Ok(None)` s'il n'existe pas.
    fn export_profile(
        &self,
        owner: &ProfileId,
        now_utc: i64,
    ) -> Result<Option<Result<Export, Refusal>>, Self::Error>;
    /// Valide l'archive entière sans rien écrire.
    fn inspect_archive(&self, bytes: &[u8]) -> Result<Result<Preview, Refusal>, Self::Error>;
    /// Crée un profil avec tout le contenu de l'archive, en une transaction.
    fn restore_archive(
        &self,
        bytes: &[u8],
        duplicates: OnDuplicate,
    ) -> Result<Restore, Self::Error>;
}

/// Issue d'une restauration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restore {
    Done(ProfileSummary),
    /// Des profils ressemblent à celui de l'archive : rien n'est écrit.
    Duplicates(Preview),
    Refused(Refusal),
}

pub enum Error<E> {
    NotFound,
    /// Rien n'est écrit.
    Refused(Refusal),
    /// Des profils à montrer avant de recommencer avec `OnDuplicate::KeepBoth`.
    Duplicates(Preview),
    /// Le fichier n'est ni lu ni écrit : absent, déjà là, lien ou dossier. Le
    /// chemin n'est pas répété.
    File(io::ErrorKind),
    Storage(E),
}

/// Les doublons portent des noms de profils : ils restent hors des messages de
/// mise au point.
impl<E: fmt::Debug> fmt::Debug for Error<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("NotFound"),
            Self::Refused(cause) => f.debug_tuple("Refused").field(cause).finish(),
            Self::Duplicates(_) => f.write_str("Duplicates(..)"),
            Self::File(kind) => f.debug_tuple("File").field(kind).finish(),
            Self::Storage(cause) => f.debug_tuple("Storage").field(cause).finish(),
        }
    }
}

impl<E: fmt::Display> fmt::Display for Error<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("élément introuvable"),
            Self::Refused(cause) => cause.fmt(f),
            Self::Duplicates(_) => f.write_str("un profil ressemblant existe déjà"),
            Self::File(_) => f.write_str("le fichier n'est pas accessible"),
            Self::Storage(cause) => cause.fmt(f),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for Error<E> {}

/// Compose l'archive du profil, sans l'écrire.
pub fn export<S: Backups>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<Export, Error<S::Error>> {
    store
        .export_profile(owner, now_utc)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?
        .map_err(Error::Refused)
}

/// Ce que l'archive contient et les doublons qu'elle ferait. N'écrit rien.
pub fn inspect<S: Backups>(store: &S, bytes: &[u8]) -> Result<Preview, Error<S::Error>> {
    store
        .inspect_archive(bytes)
        .map_err(Error::Storage)?
        .map_err(Error::Refused)
}

/// Ajoute à l'appareil le profil de l'archive. Le profil actif ne change pas.
pub fn restore<S: Backups>(
    store: &S,
    bytes: &[u8],
    duplicates: OnDuplicate,
) -> Result<ProfileSummary, Error<S::Error>> {
    match store
        .restore_archive(bytes, duplicates)
        .map_err(Error::Storage)?
    {
        Restore::Done(profile) => Ok(profile),
        Restore::Duplicates(preview) => Err(Error::Duplicates(preview)),
        Restore::Refused(cause) => Err(Error::Refused(cause)),
    }
}

/// Écrit l'archive dans un fichier neuf : ni remplacement, ni suivi d'un lien.
/// En cas d'échec, le fichier entamé est retiré.
pub fn write<E>(export: &Export, path: &Path) -> Result<(), Error<E>> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(path).map_err(|e| Error::File(e.kind()))?;
    fill(file, &export.bytes).map_err(|e| {
        // L'échec d'écriture prime sur celui du nettoyage.
        let _ = fs::remove_file(path);
        Error::File(e.kind())
    })
}

fn fill(mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

/// Lit un fichier ordinaire, sans suivre de lien et sans dépasser la taille
/// d'une archive.
pub fn read<E>(path: &Path) -> Result<Vec<u8>, Error<E>> {
    let file_error = |e: io::Error| Error::File(e.kind());
    // Avant d'ouvrir : un tube nommé bloquerait la lecture.
    if !fs::symlink_metadata(path).map_err(file_error)?.is_file() {
        return Err(Error::File(io::ErrorKind::InvalidInput));
    }
    let file = File::open(path).map_err(file_error)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(file_error)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Refused(Refusal::TooLarge));
    }
    Ok(bytes)
}

impl Summary {
    /// Nom de fichier proposé, sans le nom de l'élève.
    pub fn file_name(&self) -> String {
        format!("memora-{}.memora", self.created_utc)
    }
}
