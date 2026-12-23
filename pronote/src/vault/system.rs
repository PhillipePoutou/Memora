use super::{Vault, VaultUnavailable};
use crate::Secret;
use memora::domain::profile::ProfileId;

/// Trousseau sur macOS, Gestionnaire d'identification sur Windows, Secret Service
/// sur Linux. Le secret reste sur cet appareil. Partout ailleurs, indisponible.
///
/// Un appel peut attendre l'élève, si le système lui demande de déverrouiller :
/// ne pas l'appeler depuis le fil de l'interface.
pub struct SystemVault {
    service: String,
}

impl SystemVault {
    pub fn new() -> Self {
        Self::named("Memora Pronote")
    }
    /// Les tests utilisent leur propre nom, pour ne toucher à aucun vrai secret.
    pub(crate) fn named(service: &str) -> Self {
        Self {
            service: service.to_owned(),
        }
    }
}

impl Default for SystemVault {
    fn default() -> Self {
        Self::new()
    }
}

/// Le détail d'une erreur du système s'arrête ici.
fn unavailable<E>(_: E) -> VaultUnavailable {
    VaultUnavailable
}

#[cfg(target_os = "macos")]
impl Vault for SystemVault {
    // Trousseau de session : ni iCloud, ni autre appareil.
    fn load(&self, profile: &ProfileId) -> Result<Option<Secret>, VaultUnavailable> {
        use security_framework::passwords::get_generic_password;
        match get_generic_password(&self.service, profile.as_str()) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(|text| Some(Secret::new(text)))
                .map_err(unavailable),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(_) => Err(VaultUnavailable),
        }
    }
    fn save(&self, profile: &ProfileId, secret: &Secret) -> Result<(), VaultUnavailable> {
        security_framework::passwords::set_generic_password(
            &self.service,
            profile.as_str(),
            secret.expose().as_bytes(),
        )
        .map_err(unavailable)
    }
    fn delete(&self, profile: &ProfileId) -> Result<(), VaultUnavailable> {
        use security_framework::passwords::delete_generic_password;
        match delete_generic_password(&self.service, profile.as_str()) {
            Err(error) if error.code() != NOT_FOUND => Err(VaultUnavailable),
            _ => Ok(()),
        }
    }
}

/// `errSecItemNotFound`.
#[cfg(target_os = "macos")]
const NOT_FOUND: i32 = -25300;

#[cfg(windows)]
mod windows_credentials {
    use super::*;
    use windows::{
        Win32::{
            Foundation::ERROR_NOT_FOUND,
            Security::Credentials::{
                CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
                CredReadW, CredWriteW,
            },
        },
        core::{HSTRING, PWSTR},
    };

    impl SystemVault {
        fn target(&self, profile: &ProfileId) -> HSTRING {
            HSTRING::from(format!("{}/{}", self.service, profile.as_str()))
        }
    }

    fn is_missing(error: &windows::core::Error) -> bool {
        error.code() == ERROR_NOT_FOUND.to_hresult()
    }

    impl Vault for SystemVault {
        fn load(&self, profile: &ProfileId) -> Result<Option<Secret>, VaultUnavailable> {
            let target = self.target(profile);
            let mut found: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `target` et `found` vivent pendant l'appel. En cas de succès,
            // `found` désigne un bloc valide jusqu'à `CredFree`, appelé une fois après copie.
            let bytes = unsafe {
                match CredReadW(&target, CRED_TYPE_GENERIC, None, &mut found) {
                    Ok(()) => {}
                    Err(error) if is_missing(&error) => return Ok(None),
                    Err(_) => return Err(VaultUnavailable),
                }
                let held = &*found;
                let bytes = if held.CredentialBlob.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(
                        held.CredentialBlob,
                        held.CredentialBlobSize as usize,
                    )
                    .to_vec()
                };
                CredFree(found.cast());
                bytes
            };
            String::from_utf8(bytes)
                .map(|text| Some(Secret::new(text)))
                .map_err(unavailable)
        }

        fn save(&self, profile: &ProfileId, secret: &Secret) -> Result<(), VaultUnavailable> {
            let target = self.target(profile);
            let bytes = secret.expose().as_bytes();
            let credential = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: PWSTR(target.as_ptr().cast_mut()),
                CredentialBlobSize: u32::try_from(bytes.len()).map_err(unavailable)?,
                CredentialBlob: bytes.as_ptr().cast_mut(),
                // Cet ordinateur seulement : `ENTERPRISE` suivrait le compte ailleurs.
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            // SAFETY: les pointeurs visent `target` et `bytes`, vivants pendant l'appel,
            // que Windows lit sans les modifier.
            unsafe { CredWriteW(&credential, 0) }.map_err(unavailable)
        }

        fn delete(&self, profile: &ProfileId) -> Result<(), VaultUnavailable> {
            // SAFETY: le nom vit pendant l'appel.
            match unsafe { CredDeleteW(&self.target(profile), CRED_TYPE_GENERIC, None) } {
                Err(error) if !is_missing(&error) => Err(VaultUnavailable),
                _ => Ok(()),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod secret_service {
    use super::*;
    use oo7::dbus::{Collection, Error, Service};

    impl SystemVault {
        fn attributes<'a>(&'a self, profile: &'a ProfileId) -> [(&'static str, &'a str); 2] {
            [
                ("application", &self.service),
                ("profile", profile.as_str()),
            ]
        }
    }

    /// Échange chiffré avec le service, et jamais le fichier de repli d'oo7.
    async fn collection() -> Result<Collection, Error> {
        let collection = Service::encrypted().await?.default_collection().await?;
        // Verrouillée, elle paraîtrait vide.
        if collection.is_locked().await? {
            collection.unlock(None).await?;
        }
        Ok(collection)
    }

    impl Vault for SystemVault {
        fn load(&self, profile: &ProfileId) -> Result<Option<Secret>, VaultUnavailable> {
            async_io::block_on(async {
                let items = collection()
                    .await?
                    .search_items(&self.attributes(profile))
                    .await?;
                match items.first() {
                    Some(item) => item.secret().await.map(Some),
                    None => Ok(None),
                }
            })
            .map_err(|_: Error| VaultUnavailable)?
            .map(|secret| {
                std::str::from_utf8(secret.as_bytes())
                    .map(Secret::new)
                    .map_err(unavailable)
            })
            .transpose()
        }

        fn save(&self, profile: &ProfileId, secret: &Secret) -> Result<(), VaultUnavailable> {
            async_io::block_on(async {
                collection()
                    .await?
                    .create_item(
                        &self.service,
                        &self.attributes(profile),
                        secret.expose(),
                        true,
                        None,
                    )
                    .await
            })
            .map(drop)
            .map_err(|_: Error| VaultUnavailable)
        }

        fn delete(&self, profile: &ProfileId) -> Result<(), VaultUnavailable> {
            async_io::block_on(async {
                let items = collection()
                    .await?
                    .search_items(&self.attributes(profile))
                    .await?;
                for item in items {
                    item.delete(None).await?;
                }
                Ok(())
            })
            .map_err(|_: Error| VaultUnavailable)
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
impl Vault for SystemVault {
    fn load(&self, _: &ProfileId) -> Result<Option<Secret>, VaultUnavailable> {
        Err(VaultUnavailable)
    }
    fn save(&self, _: &ProfileId, _: &Secret) -> Result<(), VaultUnavailable> {
        Err(VaultUnavailable)
    }
    fn delete(&self, _: &ProfileId) -> Result<(), VaultUnavailable> {
        Err(VaultUnavailable)
    }
}
