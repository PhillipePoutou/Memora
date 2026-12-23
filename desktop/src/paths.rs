//! Dossier de données propre à chaque OS.
use std::{ffi::OsString, path::PathBuf};

/// Remplace le dossier habituel, pour les essais.
pub const OVERRIDE: &str = "MEMORA_DATA_DIR";

#[derive(Clone, Copy)]
enum Os {
    Mac,
    Windows,
    Unix,
}

/// `None` si le système n'indique aucun dossier personnel.
pub fn data_dir() -> Option<PathBuf> {
    let os = if cfg!(target_os = "macos") {
        Os::Mac
    } else if cfg!(windows) {
        Os::Windows
    } else {
        Os::Unix
    };
    resolve(os, |name| std::env::var_os(name))
}

/// Dossier personnel, où proposer d'enregistrer un fichier.
pub fn home_dir() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let found = std::env::var_os(name).filter(|v| !v.is_empty());
    found.map(PathBuf::from)
}

fn resolve(os: Os, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = |name| variable(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(chosen) = folder(OVERRIDE) {
        return Some(chosen);
    }
    match os {
        Os::Mac => Some(folder("HOME")?.join("Library/Application Support/Memora")),
        // Local et non itinérant : une base SQLite ne se copie pas pendant son usage.
        Os::Windows => Some(folder("LOCALAPPDATA")?.join("Memora")),
        // La spécification XDG demande d'ignorer un chemin relatif.
        Os::Unix => folder("XDG_DATA_HOME")
            .filter(|path| path.has_root())
            .or_else(|| Some(folder("HOME")?.join(".local/share")))
            .map(|data| data.join("memora")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(os: Os, variables: &[(&str, &str)]) -> Option<PathBuf> {
        resolve(os, |name| {
            let found = variables.iter().find(|(key, _)| *key == name)?;
            Some(found.1.into())
        })
    }

    #[test]
    fn each_system_has_its_own_folder() {
        let home = ("HOME", "/h");
        assert_eq!(
            with(Os::Mac, &[home]),
            Some("/h/Library/Application Support/Memora".into())
        );
        assert_eq!(
            with(Os::Windows, &[("LOCALAPPDATA", "/l")]),
            Some("/l/Memora".into())
        );
        let default = Some("/h/.local/share/memora".into());
        assert_eq!(with(Os::Unix, &[home]), default);
        assert_eq!(with(Os::Unix, &[home, ("XDG_DATA_HOME", "")]), default);
        assert_eq!(with(Os::Unix, &[home, ("XDG_DATA_HOME", "rel")]), default);
        assert_eq!(
            with(Os::Unix, &[home, ("XDG_DATA_HOME", "/x")]),
            Some("/x/memora".into())
        );
    }

    #[test]
    fn a_test_folder_replaces_the_usual_one() {
        for os in [Os::Mac, Os::Windows, Os::Unix] {
            let chosen = with(os, &[("HOME", "/h"), (OVERRIDE, "/essai")]);
            assert_eq!(chosen, Some("/essai".into()));
            assert_eq!(with(os, &[]), None);
        }
    }
}
