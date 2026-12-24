use crate::{Secret, SystemVault, Vault, VaultUnavailable};
use memora::domain::profile::ProfileId;

fn round_trip(vault: &dyn Vault) -> Result<(), VaultUnavailable> {
    let (a, b) = (ProfileId::new("fictif-a"), ProfileId::new("fictif-b"));
    let read = |profile| -> Result<Option<String>, VaultUnavailable> {
        Ok(vault.load(profile)?.map(|s| s.expose().to_owned()))
    };
    vault.delete(&a)?;
    assert_eq!(read(&a)?, None);
    vault.save(&a, &Secret::new("fictif é 1"))?;
    vault.save(&a, &Secret::new("fictif é 2"))?;
    assert_eq!(read(&a)?.as_deref(), Some("fictif é 2"));
    assert_eq!(read(&b)?, None);
    vault.delete(&a)?;
    vault.delete(&a)?;
    assert_eq!(read(&a)?, None);
    Ok(())
}

#[test]
fn memory_vault_keeps_one_secret_per_profile() {
    round_trip(&crate::MemoryVault::default()).unwrap();
}

/// Écrit puis efface un secret fictif, sous un nom réservé aux tests. Windows
/// l'exécute en CI ; ailleurs, à lancer à la main dans une session ouverte.
#[test]
#[cfg_attr(not(windows), ignore = "demande le trousseau d'une session ouverte")]
fn system_vault_keeps_one_secret_per_profile() {
    round_trip(&SystemVault::named("Memora Pronote (test)")).unwrap();
}

#[cfg(target_os = "linux")]
const NO_BUS: &str = "unix:path=/nonexistent";

/// Sans bus de session, donc sans Secret Service : une erreur, jamais un fichier.
#[test]
#[cfg(target_os = "linux")]
fn without_secret_service_nothing_is_kept() {
    // La CI impose une adresse vide. Ailleurs, ne pas toucher au vrai trousseau.
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none_or(|bus| bus != NO_BUS) {
        return;
    }
    let vault = SystemVault::named("Memora Pronote (test)");
    let profile = ProfileId::new("fictif-a");
    assert_eq!(
        vault.save(&profile, &Secret::new("fictif")),
        Err(VaultUnavailable)
    );
    assert!(vault.load(&profile).is_err() && vault.delete(&profile).is_err());
}

/// Suppression d'un profil (#130) : son jeton part, même si le coffre était d'abord
/// indisponible. Celui de l'autre profil reste.
#[test]
fn a_removed_profile_leaves_no_secret() {
    use memora::{
        domain::{
            preferences::Preferences,
            profile::ProfileDetails,
            program::{CollegeGrade, Program},
            removal::Trace,
        },
        storage::Store,
        usecases::{
            profiles,
            removal::{self, StillThere, Traces},
        },
    };

    struct Device<'a>(Option<&'a dyn Vault>);
    impl Traces for Device<'_> {
        fn erase_files(&self, _: &ProfileId) -> Result<(), StillThere> {
            Ok(())
        }
        fn erase_secrets(&self, removed: &ProfileId) -> Result<(), StillThere> {
            let vault = self.0.ok_or(StillThere)?;
            vault.delete(removed).map_err(|VaultUnavailable| StillThere)
        }
    }

    let store = Store::open(":memory:").unwrap();
    let vault = crate::MemoryVault::default();
    let [a, b] = ["A", "B"].map(|name| {
        let details = ProfileDetails {
            name: name.into(),
            program: Some(Program::College(CollegeGrade::Troisieme)),
            establishment: None,
            time_zone: "Europe/Paris".parse().unwrap(),
            preferences: Preferences::default(),
        };
        let id = profiles::create(&store, details).unwrap().id;
        vault.save(&id, &Secret::new("jeton fictif")).unwrap();
        id
    });
    let shown = removal::preview(&store, &a).unwrap();
    removal::remove(&store, &shown.confirm(), 0).unwrap();
    let locked = removal::finish(&store, &Device(None));
    assert_eq!(locked, Ok(vec![Trace::Secrets]));
    assert!(vault.load(&a).unwrap().is_some());
    assert_eq!(removal::finish(&store, &Device(Some(&vault))), Ok(vec![]));
    assert!(vault.load(&a).unwrap().is_none());
    assert!(vault.load(&b).unwrap().is_some());
}
