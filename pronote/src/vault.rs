//! Stockage du jeton. Le mot de passe n'y entre jamais : aucun type d'ici ne le porte.
use crate::{Address, Secret, session::Credentials};
use memora::domain::profile::ProfileId;
use serde_json::{Value, json};
use std::{collections::HashMap, fmt, sync::Mutex};

mod system;
pub use system::SystemVault;

/// Le stockage sécurisé est absent, verrouillé ou refuse l'accès.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaultUnavailable;

impl fmt::Display for VaultUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Stockage sécurisé du système indisponible.")
    }
}

impl std::error::Error for VaultUnavailable {}

/// Un secret par profil. Une mise en œuvre ne doit jamais écrire en clair : sans
/// protection du système, elle échoue et la connexion sera redemandée.
pub trait Vault: Send + Sync {
    fn load(&self, profile: &ProfileId) -> Result<Option<Secret>, VaultUnavailable>;
    fn save(&self, profile: &ProfileId, secret: &Secret) -> Result<(), VaultUnavailable>;
    /// Réussit aussi quand il n'y a rien à effacer.
    fn delete(&self, profile: &ProfileId) -> Result<(), VaultUnavailable>;
}

/// Pour les tests : rien ne survit au processus.
#[derive(Default)]
pub struct MemoryVault(Mutex<HashMap<String, Secret>>);

impl Vault for MemoryVault {
    fn load(&self, profile: &ProfileId) -> Result<Option<Secret>, VaultUnavailable> {
        let held = self.0.lock().map_err(|_| VaultUnavailable)?;
        Ok(held.get(profile.as_str()).cloned())
    }
    fn save(&self, profile: &ProfileId, secret: &Secret) -> Result<(), VaultUnavailable> {
        let mut held = self.0.lock().map_err(|_| VaultUnavailable)?;
        held.insert(profile.as_str().to_owned(), secret.clone());
        Ok(())
    }
    fn delete(&self, profile: &ProfileId) -> Result<(), VaultUnavailable> {
        let mut held = self.0.lock().map_err(|_| VaultUnavailable)?;
        held.remove(profile.as_str());
        Ok(())
    }
}

/// Seulement pour une connexion par jeton : voir `Mode::Password`.
pub(crate) fn encode(credentials: &Credentials) -> Secret {
    Secret::new(
        json!({
            "version": 1,
            "adresse": credentials.address.mobile_page(),
            "identifiant": credentials.username.expose(),
            "jeton": credentials.password.expose(),
            "appareil": credentials.device,
            "navigateur": credentials.browser,
        })
        .to_string(),
    )
}

/// `None` si le contenu n'est pas compris.
pub(crate) fn decode(secret: &Secret) -> Option<Credentials> {
    let held: Value = serde_json::from_str(secret.expose()).ok()?;
    let field = |name: &str| held[name].as_str().filter(|t| !t.is_empty());
    if held["version"] != 1 {
        return None;
    }
    Some(Credentials {
        address: Address::parse(field("adresse")?).ok()?,
        username: Secret::new(field("identifiant")?),
        password: Secret::new(field("jeton")?),
        device: field("appareil")?.to_owned(),
        browser: field("navigateur").map(str::to_owned),
    })
}
