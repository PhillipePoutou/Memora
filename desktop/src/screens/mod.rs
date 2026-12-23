//! Un fichier par écran. Pour en ajouter un : créer son fichier avec une constante
//! `SECTION`, puis ajouter une ligne dans chacune des deux listes ci-dessous.
use crate::state::AppState;
use gpui::{AnyView, App, Entity, Window};

mod display;
pub mod profiles;

/// Écran proposé dans le menu.
pub struct Section {
    /// Identifiant stable et unique.
    pub id: &'static str,
    pub title: &'static str,
    /// Place dans le menu, par ordre croissant. Le premier s'ouvre au lancement.
    pub order: u16,
    /// Appelée une fois par profil ouvert. La vue ne survit pas à son profil.
    pub build: fn(Entity<AppState>, &mut Window, &mut App) -> AnyView,
}

/// Écrans dans l'ordre du menu.
pub fn sections() -> Vec<Section> {
    let mut all = vec![
        display::SECTION, //
        profiles::SECTION,
    ];
    all.sort_by_key(|section| section.order);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_told_apart() {
        let all = sections();
        for (i, a) in all.iter().enumerate() {
            for b in &all[..i] {
                assert!(a.id != b.id && a.title != b.title && a.order != b.order);
            }
        }
    }
}
