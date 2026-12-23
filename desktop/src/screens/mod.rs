//! Un fichier par écran. Pour en ajouter un : créer son fichier avec une constante
//! `SECTION`, puis ajouter une ligne dans chacune des deux listes ci-dessous.
use crate::{
    state::AppState,
    ui::{
        controls::{Button, panel, paragraph},
        palette::Palette,
    },
};
use gpui::{AnyView, App, Div, Entity, KeyBinding, SharedString, Window, actions, div, prelude::*};

pub mod archives;
pub mod backup;
mod batch;
mod card;
mod display;
pub mod exams;
mod history;
pub mod limits;
pub mod new_course;
pub mod planning;
mod preparations;
pub mod profiles;
mod redistribution;
pub mod reminders;
mod reschedule;
mod review;
mod scene;
mod sheet_form;
mod sheet_view;
#[cfg(test)]
pub use sheet_view::image as sheet_image;
pub mod statistics;
pub mod subjects;
pub mod supports;
pub mod timetable;
mod timetable_forms;
pub mod today;

#[cfg(test)]
pub use scene::FLIGHT;

actions!(formulaire, [Submit]);

/// Contexte d'un formulaire : Entrée dans un de ses champs le valide.
pub const FORM: &str = "Form";

pub fn key_bindings() -> [KeyBinding; 1] {
    [KeyBinding::new("enter", Submit, Some("Form > TextField"))]
}

/// À la place de données illisibles.
fn unreadable(cause: SharedString, state: &Entity<AppState>, colors: Palette) -> Div {
    let state = state.clone();
    let retry = move |_: &_, _: &mut Window, cx: &mut App| state.update(cx, AppState::refresh);
    panel(colors)
        .child(paragraph("illisible", cause).text_color(colors.danger))
        .child(row().child(Button::new("relire", "Réessayer", colors, retry)))
}

/// Contrôles côte à côte, qui passent à la ligne au besoin.
fn row() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}

/// Invite à passer par un autre écran avant d'aller plus loin.
fn invite(
    text: &'static str,
    (id, label): (&'static str, &'static str),
    section: &'static str,
    state: &Entity<AppState>,
    colors: Palette,
) -> Div {
    let state = state.clone();
    let go = move |_: &_, _: &mut Window, cx: &mut App| {
        state.update(cx, |state, cx| state.visit(section, cx));
    };
    panel(colors)
        .child(paragraph("invitation", text))
        .child(row().child(Button::new(id, label, colors, go).primary()))
}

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
        today::SECTION,
        planning::SECTION,
        exams::SECTION,
        timetable::SECTION,
        new_course::SECTION,
        subjects::SECTION,
        supports::SECTION,
        limits::SECTION,
        archives::SECTION,
        statistics::SECTION,
        reminders::SECTION,
        profiles::SECTION,
        backup::SECTION,
        display::SECTION,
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
