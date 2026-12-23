//! Exporter un profil dans un fichier, et le restaurer sur un autre appareil.
//!
//! Tout se passe sur l'appareil. L'écran avertit l'élève avant d'écrire : Memora ne
//! pourra pas effacer le fichier, lisible par tous sans phrase secrète, et illisible
//! pour toujours si elle est oubliée ([`envelope::WARNING`]).
use crate::domain::{
    backup::{
        Broken, NotExported, OnDuplicate, Oversized, PictureWeight, Pictures, Preview, Refusal,
        Summary,
    },
    envelope::{self, Envelope, NewPassphrase, Passphrase},
    profile::{ProfileId, ProfileSummary},
};
use age::stream::StreamReader;
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

/// D'où une archive se lit, deux fois : une fois pour ses sommes, une fois pour
/// son contenu.
pub trait Source: Read + Seek {}
impl<T: Read + Seek + ?Sized> Source for T {}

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
    /// Écrit dans `out`, vide, une lecture cohérente du seul profil demandé, à
    /// relire par [`Self::check_archive`]. `Ok(None)` s'il n'existe pas.
    fn export_profile(
        &self,
        owner: &ProfileId,
        now_utc: i64,
        pictures: Pictures,
        out: &mut dyn Write,
    ) -> Result<Option<Result<(), NotExported>>, Failure<Self::Error>>;
    /// Valide l'archive entière, sans la comparer aux profils de l'appareil.
    fn check_archive(
        &self,
        input: &mut dyn Source,
    ) -> Result<Result<Summary, Refusal>, Failure<Self::Error>>;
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

impl<E> From<Broken> for Error<E> {
    fn from(broken: Broken) -> Self {
        match broken {
            Broken::Refused(cause) => Self::Refused(cause),
            Broken::File(kind) => Self::File(kind),
        }
    }
}

fn file_error<E>(error: io::Error) -> Error<E> {
    Error::File(error.kind())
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

/// Écrit l'archive du profil, en clair, dans un fichier neuf : ni remplacement, ni
/// suivi d'un lien. En cas d'échec, le fichier entamé est retiré.
pub fn export<S: Backups>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
    pictures: Pictures,
    path: &Path,
) -> Result<Summary, Error<S::Error>> {
    create(path, |file| {
        write(store, owner, now_utc, pictures, file)?;
        check(store, file)
    })
}

/// Comme [`export`], chiffrée par `phrase`. Rien n'est écrit en clair à côté. Prend
/// environ deux secondes de plus : la phrase sert à écrire, puis à relire.
pub fn export_encrypted<S: Backups>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
    pictures: Pictures,
    path: &Path,
    phrase: &NewPassphrase,
) -> Result<Summary, Error<S::Error>> {
    create(path, |file| {
        let mut sealed = envelope::seal(&mut *file, phrase).map_err(file_error)?;
        write(store, owner, now_utc, pictures, &mut sealed)?;
        sealed.finish().map_err(file_error)?;
        check(store, &mut envelope::unlock(file, phrase.as_passphrase())?)
    })
}

/// Crée un fichier et le remplit, ou n'en laisse rien.
fn create<E>(
    path: &Path,
    fill: impl FnOnce(&mut File) -> Result<Summary, Error<E>>,
) -> Result<Summary, Error<E>> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).map_err(file_error)?;
    let written =
        fill(&mut file).and_then(|summary| file.sync_all().map(|()| summary).map_err(file_error));
    if written.is_err() {
        drop(file);
        // La première cause prime sur l'échec du nettoyage.
        let _ = fs::remove_file(path);
    }
    written
}

fn write<S: Backups>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
    pictures: Pictures,
    out: &mut dyn Write,
) -> Result<(), Error<S::Error>> {
    store
        .export_profile(owner, now_utc, pictures, out)?
        .ok_or(Error::NotFound)?
        .map_err(|cause| match cause {
            NotExported::Refused(cause) => Error::Refused(cause),
            NotExported::TooLong(cause) => Error::TooLong(cause),
        })
}

/// Ne jamais remettre à l'élève une archive qui ne se restaurerait pas.
fn check<S: Backups>(store: &S, input: &mut dyn Source) -> Result<Summary, Error<S::Error>> {
    store.check_archive(input)?.map_err(Error::Refused)
}

/// Ouvre une archive : un fichier ordinaire, sans suivre de lien.
pub fn open<E>(path: &Path) -> Result<File, Error<E>> {
    // Avant d'ouvrir : un tube nommé bloquerait la lecture.
    if !fs::symlink_metadata(path).map_err(file_error)?.is_file() {
        return Err(Error::File(io::ErrorKind::InvalidInput));
    }
    File::open(path).map_err(file_error)
}

/// Fichier choisi par l'élève, reconnu à son contenu et non à son nom.
pub enum Recognized {
    /// Archive en clair, à passer telle quelle à [`inspect`].
    Plain(File),
    /// Archive chiffrée : demander la phrase secrète.
    Locked(Locked),
}

/// Archive chiffrée, pas encore ouverte.
pub struct Locked(File);

/// Archive déchiffrée au fil de la lecture, à passer à [`inspect`] puis [`restore`].
/// Elle garde la clé du fichier, jamais la phrase, qui n'est demandée qu'une fois.
pub struct Unlocked(StreamReader<File>);

impl Read for Unlocked {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl Seek for Unlocked {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

/// Dit si un fichier ouvert par [`open`] est en clair ou chiffré. Tout autre fichier
/// est refusé, sans demander de phrase.
pub fn recognize<E>(mut file: File) -> Result<Recognized, Error<E>> {
    Ok(match envelope::recognize_input(&mut file)? {
        Envelope::Plain => Recognized::Plain(file),
        Envelope::Encrypted => Recognized::Locked(Locked(file)),
    })
}

impl Locked {
    /// Ouvre l'archive. Prend environ une seconde, à faire hors du fil d'affichage.
    /// En cas d'échec, l'archive revient avec la cause, pour un nouvel essai.
    pub fn unlock<E>(self, phrase: &Passphrase) -> Result<Unlocked, (Self, Error<E>)> {
        let opened = self
            .0
            .try_clone()
            .map_err(Broken::from)
            .and_then(|file| envelope::unlock(file, phrase));
        match opened {
            Ok(reader) => Ok(Unlocked(reader)),
            Err(broken) => Err((self, broken.into())),
        }
    }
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
