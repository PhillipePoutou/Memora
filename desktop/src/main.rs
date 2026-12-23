//! Client ordinateur de Memora.
//!
//! - `paths` et `session` : dossier de données et cas d'usage du cœur, sans interface.
//! - `files` et `pictures` : fichiers choisis, impression et réduction des images.
//! - `state` : état partagé par les écrans.
//! - `audio` : sons facultatifs, calculés puis joués hors du fil d'affichage.
//! - `reminders` : envoi des rappels tant que Memora est ouverte.
//! - `motion` : réglage système de réduction des animations.
//! - `window` : fenêtre, menus, raccourcis et navigation.
//! - `screens` : un fichier par écran.
//! - `ui` : couleurs et contrôles communs.
// Pas de console derrière la fenêtre sous Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
mod draft;
mod files;
mod labels;
mod motion;
mod orbit;
mod paths;
mod pictures;
mod reminders;
mod screens;
mod session;
mod state;
#[cfg(test)]
mod tests;
mod ui;
mod window;

fn main() {
    // Sert aussi de contrôle en CI : sous Windows, un exécutable sans manifeste
    // Common Controls v6 échoue avant même d'arriver ici.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("Memora {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(windows)]
    reminders::identify();
    window::run(paths::data_dir(), session::system_clock);
}
