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
