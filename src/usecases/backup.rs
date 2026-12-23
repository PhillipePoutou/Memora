//! Exporter un profil dans un fichier, et le restaurer sur un autre appareil.
//!
//! Tout se passe sur l'appareil. L'écran avertit l'élève avant d'écrire : le
//! fichier n'est pas chiffré et Memora ne pourra pas l'effacer.
use crate::domain::{
    backup::{
        NotExported, OnDuplicate, Oversized, PictureWeight, Pictures, Preview, Refusal, Summary,
    },
    profile::{ProfileId, ProfileSummary},
};
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::Path,
};

/// D'où une archive se lit, deux fois : une fois pour ses sommes, une fois pour
/// son contenu.
pub trait Source: Read + Seek {}
impl<T: Read + Seek + ?Sized> Source for T {}

/// Où l'archive s'écrit, puis se relit.
pub trait Medium: Source + Write {}
impl<T: Source + Write + ?Sized> Medium for T {}

/// Le stockage ou le fichier a cédé.
#[derive(Debug, PartialEq)]
pub enum Failure<E> {
    Storage(E),
    File(io::ErrorKind),
}

/// Stockage capable de lire un profil entier et d'en recréer un.
pub trait Backups {
    type Error;

    /// Images que l'export d'un profil emporterait. `Ok(None)` s'il n'existe pas.
    fn picture_weight(&self, owner: &ProfileId) -> Result<Option<PictureWeight>, Self::Error>;
    /// Documents d'un profil et poids de leurs pages. `Ok(None)` s'il n'existe pas.
    fn document_weight(&self, owner: &ProfileId) -> Result<Option<PictureWeight>, Self::Error>;
    /// Écrit dans `out`, vide, une lecture cohérente du seul profil demandé, puis
    /// la relit comme à l'import. `Ok(None)` s'il n'existe pas.
    fn export_profile(
        &self,
        owner: &ProfileId,
        now_utc: i64,
        pictures: Pictures,
        out: &mut dyn Medium,
    ) -> Result<Option<Result<Summary, NotExported>>, Failure<Self::Error>>;
    /// Valide l'archive entière sans rien écrire dans la base.
    fn inspect_archive(
        &self,
        input: &mut dyn Source,
    ) -> Result<Result<Preview, Refusal>, Failure<Self::Error>>;
    /// Crée un profil avec tout le contenu de l'archive, en une transaction.
    fn restore_archive(
        &self,
        input: &mut dyn Source,
        duplicates: OnDuplicate,
    ) -> Result<Restore, Failure<Self::Error>>;
}

/// Issue d'une restauration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restore {
    Done(ProfileSummary),
    /// Des profils ressemblent à celui de l'archive : rien n'est écrit.
    Duplicates(Box<Preview>),
    Refused(Refusal),
}

pub enum Error<E> {
    NotFound,
    /// Rien n'est écrit.
    Refused(Refusal),
    /// Rien n'est écrit ni modifié : un texte est à raccourcir.
    TooLong(Oversized),
    /// Des profils à montrer avant de recommencer avec `OnDuplicate::KeepBoth`.
    Duplicates(Box<Preview>),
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
            Self::TooLong(cause) => f.debug_tuple("TooLong").field(cause).finish(),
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
            Self::TooLong(cause) => cause.fmt(f),
            Self::File(_) => f.write_str("le fichier n'est pas accessible"),
            Self::Storage(cause) => cause.fmt(f),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for Error<E> {}

impl<E> From<Failure<E>> for Error<E> {
    fn from(failure: Failure<E>) -> Self {
        match failure {
            Failure::Storage(cause) => Self::Storage(cause),
            Failure::File(kind) => Self::File(kind),
        }
    }
}

/// Images du profil et leur poids, à montrer avant de choisir de les emporter.
pub fn pictures<S: Backups>(
    store: &S,
    owner: &ProfileId,
) -> Result<PictureWeight, Error<S::Error>> {
    store
        .picture_weight(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Documents du profil et leur poids. Ils ne partent qu'avec
/// [`Pictures::WithDocuments`] : l'écran dit ce que les autres choix laissent.
pub fn documents<S: Backups>(
    store: &S,
    owner: &ProfileId,
) -> Result<PictureWeight, Error<S::Error>> {
    store
        .document_weight(owner)
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Écrit l'archive du profil dans un fichier neuf : ni remplacement, ni suivi d'un
/// lien. En cas d'échec, le fichier entamé est retiré.
pub fn export<S: Backups>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
    pictures: Pictures,
    path: &Path,
) -> Result<Summary, Error<S::Error>> {
    let file_error = |e: io::Error| Error::File(e.kind());
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(file_error)?;
    let written = store
        .export_profile(owner, now_utc, pictures, &mut file)
        .map_err(Error::from)
        .and_then(|found| {
            found.ok_or(Error::NotFound)?.map_err(|cause| match cause {
                NotExported::Refused(cause) => Error::Refused(cause),
                NotExported::TooLong(cause) => Error::TooLong(cause),
            })
        })
        .and_then(|summary| file.sync_all().map(|()| summary).map_err(file_error));
    if written.is_err() {
        drop(file);
        // La première cause prime sur l'échec du nettoyage.
        let _ = fs::remove_file(path);
    }
    written
}

/// Ouvre une archive : un fichier ordinaire, sans suivre de lien.
pub fn open<E>(path: &Path) -> Result<File, Error<E>> {
    let file_error = |e: io::Error| Error::File(e.kind());
    // Avant d'ouvrir : un tube nommé bloquerait la lecture.
    if !fs::symlink_metadata(path).map_err(file_error)?.is_file() {
        return Err(Error::File(io::ErrorKind::InvalidInput));
    }
    File::open(path).map_err(file_error)
}

/// Ce que l'archive contient et les doublons qu'elle ferait. N'écrit rien dans la
/// base.
pub fn inspect<S: Backups>(store: &S, input: &mut dyn Source) -> Result<Preview, Error<S::Error>> {
    store.inspect_archive(input)?.map_err(Error::Refused)
}

/// Ajoute à l'appareil le profil de l'archive. Le profil actif ne change pas.
pub fn restore<S: Backups>(
    store: &S,
    input: &mut dyn Source,
    duplicates: OnDuplicate,
) -> Result<ProfileSummary, Error<S::Error>> {
    match store.restore_archive(input, duplicates)? {
        Restore::Done(profile) => Ok(profile),
        Restore::Duplicates(preview) => Err(Error::Duplicates(preview)),
        Restore::Refused(cause) => Err(Error::Refused(cause)),
    }
}

impl Summary {
    /// Nom de fichier proposé, sans le nom de l'élève.
    pub fn file_name(&self) -> String {
        format!("memora-{}.memora", self.created_utc)
    }
}
