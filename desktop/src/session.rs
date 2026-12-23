//! Accès aux données : la base ouverte et le profil actif. Seul module à toucher
//! le disque. Les règles restent dans les cas d'usage du cœur.
use memora::{
    domain::{
        preferences::Preferences,
        profile::{Profile, ProfileDetails, ProfileId, ProfileSummary},
    },
    storage::{Store, StoreError},
    usecases::{
        self,
        profiles::{self, Profiles},
    },
};
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

pub const FILE: &str = "memora.sqlite3";

pub type Problem = usecases::Error<StoreError>;

pub struct Session {
    store: Store,
    profiles: Vec<ProfileSummary>,
    current: Option<Profile>,
}

#[derive(Debug)]
pub enum OpenError {
    NoHome,
    Folder(PathBuf, io::Error),
    Store(PathBuf, StoreError),
}

impl Session {
    /// Ouvre ou crée la base, puis le dernier profil utilisé. S'il est illisible,
    /// les autres restent accessibles et l'erreur est rendue à côté.
    pub fn open(folder: Option<&Path>) -> Result<(Self, Option<Problem>), OpenError> {
        let folder = folder.ok_or(OpenError::NoHome)?;
        create_private(folder).map_err(|e| OpenError::Folder(folder.into(), e))?;
        let file = folder.join(FILE);
        #[cfg(unix)]
        keep_private(&file).map_err(|e| OpenError::Folder(file.clone(), e))?;
        let failed = |e| OpenError::Store(file.clone(), e);
        let store = Store::open(&file).map_err(failed)?;
        let profiles = store.list().map_err(failed)?;
        let active = store.active().map_err(failed)?;
        let (current, problem) = match active.map(|id| store.load(&id)) {
            Some(Ok(profile)) => (profile, None),
            Some(Err(e)) => (None, Some(Problem::Storage(e))),
            None => (None, None),
        };
        let session = Self {
            store,
            profiles,
            current,
        };
        Ok((session, problem))
    }

    pub fn profiles(&self) -> &[ProfileSummary] {
        &self.profiles
    }

    /// Relit la liste, qu'une autre fenêtre de Memora a pu compléter.
    pub fn refresh(&mut self) -> Result<(), Problem> {
        self.profiles = self.store.list().map_err(Problem::Storage)?;
        Ok(())
    }

    pub fn current(&self) -> Option<&Profile> {
        self.current.as_ref()
    }

    /// Crée un profil puis l'ouvre. Un problème rendu dans `Ok` signifie qu'il est
    /// bien créé, mais pas ouvert : il ne faut pas recommencer.
    pub fn create(&mut self, details: ProfileDetails) -> Result<Option<Problem>, Problem> {
        let created = profiles::create(&self.store, details)?;
        self.profiles.push(ProfileSummary {
            id: created.id.clone(),
            name: created.details.name.clone(),
        });
        Ok(self.switch(&created.id).err())
    }

    /// En cas d'échec, le profil ouvert le reste.
    pub fn switch(&mut self, id: &ProfileId) -> Result<(), Problem> {
        self.current = Some(profiles::switch(&self.store, id)?);
        Ok(())
    }

    /// Sans effet si aucun profil n'est ouvert.
    pub fn set_preferences(&mut self, preferences: Preferences) -> Result<(), Problem> {
        let Some(current) = &self.current else {
            return Ok(());
        };
        let details = ProfileDetails {
            preferences,
            ..current.details.clone()
        };
        match profiles::update(&self.store, &current.id, current.version, details) {
            Ok(saved) => {
                self.current = Some(saved);
                Ok(())
            }
            Err(Problem::Conflict) => {
                // Modifié par une autre fenêtre : montrer l'état enregistré.
                if let Some(latest) = self.store.load(&current.id).map_err(Problem::Storage)? {
                    self.current = Some(latest);
                }
                Err(Problem::Conflict)
            }
            Err(other) => Err(other),
        }
    }
}

/// Dossier fermé aux autres comptes de l'ordinateur. Un dossier existant garde ses
/// droits : il peut servir à autre chose. Sous Windows, celui du profil est privé.
fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Réserve la base au compte de l'élève, même dans un dossier ouvert à tous. SQLite
/// donne ensuite les mêmes droits à ses fichiers temporaires.
#[cfg(unix)]
fn keep_private(file: &Path) -> io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut options = fs::OpenOptions::new();
    match options.write(true).create_new(true).mode(0o600).open(file) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let shared = fs::metadata(file)?.permissions().mode() & 0o077 != 0;
            if shared {
                fs::set_permissions(file, fs::Permissions::from_mode(0o600))?;
            }
            Ok(())
        }
        created => created.map(drop),
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHome => f.write_str("Le système n'indique aucun dossier personnel."),
            Self::Folder(path, cause) => write!(f, "{} : {cause}", path.display()),
            Self::Store(path, cause) => write!(f, "{} : {cause}", path.display()),
        }
    }
}
