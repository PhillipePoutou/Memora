//! Un fichier par écran. Pour en ajouter un : créer son fichier avec une constante
//! `SECTION`, ajouter une ligne dans chacune des deux listes ci-dessous, puis le ranger dans
//! une rubrique du menu (`TOPICS`).
use crate::{
    state::AppState,
    ui::{
        controls::{Button, panel, paragraph},
        drawing::{self, Drawing, colored},
        palette::Palette,
    },
};
use gpui::{
    AnyElement, AnyView, App, Div, Entity, KeyBinding, SharedString, Window, actions, div,
    prelude::*, rems,
};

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
pub mod sounds;
#[cfg(test)]
pub use sheet_view::image as sheet_image;
mod books;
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
    let drawing = topic_of(section).map(|topic| colored(topic.drawing, 3.).into_any_element());
    invite_with(drawing, text, (id, label), section, state, colors)
}

/// La même, avec un autre dessin que celui de la rubrique.
fn invite_with(
    drawing: Option<AnyElement>,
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
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_4()
        .children(drawing)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                // Trop étroit, le texte passe sous le dessin, sans déborder au zoom.
                .flex_basis(rems(12.))
                .min_w_0()
                .gap_3()
                .child(paragraph("invitation", text))
                .child(row().child(Button::new(id, label, colors, go).primary())),
        )
}

/// Rubrique du menu. Elle réunit un ou plusieurs écrans, affichés alors par des onglets.
pub struct Topic {
    pub id: &'static str,
    pub title: &'static str,
    pub drawing: Drawing,
    /// Identifiants de ses écrans. Le premier s'ouvre depuis le menu.
    pub sections: &'static [&'static str],
}

/// Le menu, par groupes. Agenda et Écho n'ont pas encore d'écran : leurs icônes attendent
/// dans `assets/navigation`, mais rien ne s'affiche.
pub const TOPICS: [(&str, &[Topic]); 4] = [
    (
        "Réviser",
        &[
            Topic {
                id: "menu-aujourdhui",
                title: "Aujourd’hui",
                drawing: drawing::TODAY,
                sections: &[today::SECTION.id],
            },
            Topic {
                id: "menu-planning",
                title: "Planning",
                drawing: drawing::PLANNING,
                sections: &[planning::SECTION.id],
            },
            Topic {
                id: "menu-j-finis",
                title: "J finis",
                drawing: drawing::ARCHIVES,
                sections: &[archives::SECTION.id],
            },
            Topic {
                id: "menu-statistiques",
                title: "Statistiques",
                drawing: drawing::STATISTICS,
                sections: &[statistics::SECTION.id],
            },
        ],
    ),
    (
        "Cours",
        &[
            Topic {
                id: "menu-mes-cours",
                title: "Mes cours",
                drawing: drawing::COURSES,
                sections: &[
                    books::SECTION.id,
                    subjects::SECTION.id,
                    new_course::SECTION.id,
                ],
            },
            Topic {
                id: "menu-emploi-du-temps",
                title: "Emploi du temps",
                drawing: drawing::TIMETABLE,
                sections: &[timetable::SECTION.id],
            },
            Topic {
                id: "menu-evaluations",
                title: "Évaluations",
                drawing: drawing::EXAMS,
                sections: &[exams::SECTION.id],
            },
        ],
    ),
    (
        "Mémoriser",
        &[
            Topic {
                id: "menu-flashcards",
                title: "Flashcards",
                drawing: drawing::CARDS,
                sections: &[supports::CARDS.id],
            },
            Topic {
                id: "menu-fiches-memo",
                title: "Fiches mémo",
                drawing: drawing::SHEETS,
                sections: &[supports::SHEETS.id],
            },
        ],
    ),
    (
        "Application",
        &[Topic {
            id: "menu-reglages",
            title: "Réglages",
            drawing: drawing::SETTINGS,
            sections: &[
                display::SECTION.id,
                profiles::SECTION.id,
                limits::SECTION.id,
                reminders::SECTION.id,
                sounds::SECTION.id,
                backup::SECTION.id,
            ],
        }],
    ),
];

pub fn topic_of(section: &str) -> Option<&'static Topic> {
    let mut topics = TOPICS.iter().flat_map(|(_, topics)| topics.iter());
    topics.find(|topic| topic.sections.contains(&section))
}

/// Écran proposé dans le menu.
pub struct Section {
    /// Identifiant stable et unique.
    pub id: &'static str,
    pub title: &'static str,
    /// Rang, par ordre croissant : les neuf premiers ont un raccourci à chiffre. Le premier
    /// s'ouvre au lancement. La place dans le menu vient de `TOPICS`.
    pub order: u16,
    /// Appelée une fois par profil ouvert. La vue ne survit pas à son profil.
    pub build: fn(Entity<AppState>, &mut Window, &mut App) -> AnyView,
}

/// Écrans dans l'ordre de leurs raccourcis.
pub fn sections() -> Vec<Section> {
    let mut all = vec![
        today::SECTION,
        planning::SECTION,
        exams::SECTION,
        timetable::SECTION,
        new_course::SECTION,
        subjects::SECTION,
        books::SECTION,
        supports::CARDS,
        supports::SHEETS,
        limits::SECTION,
        archives::SECTION,
        statistics::SECTION,
        reminders::SECTION,
        sounds::SECTION,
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

    /// Aucun écran inaccessible, aucune rubrique vide, aucun écran rangé deux fois.
    #[test]
    fn every_section_belongs_to_one_topic() {
        let topics = || TOPICS.iter().flat_map(|(_, topics)| topics.iter());
        let mut placed: Vec<_> = topics().flat_map(|t| t.sections).copied().collect();
        let mut known: Vec<_> = sections().iter().map(|section| section.id).collect();
        placed.sort_unstable();
        known.sort_unstable();
        assert_eq!(placed, known);
        for topic in topics() {
            assert!(!topic.sections.is_empty(), "{}", topic.title);
            // Une rubrique d'un seul écran porte le même nom que lui.
            if let [only] = topic.sections {
                let section = sections().into_iter().find(|s| s.id == *only).unwrap();
                assert_eq!(section.title, topic.title);
            }
        }
        for absent in ["Agenda", "Écho"] {
            assert!(topics().all(|topic| topic.title != absent));
        }
    }
}
