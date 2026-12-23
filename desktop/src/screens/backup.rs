//! Sauvegarde (#42) : enregistrer le profil dans un fichier et en restaurer un. Le seul
//! écran, avec les profils, qui s'ouvre sans profil.
use super::{Section, profiles, row};
use crate::{
    labels,
    state::{AppState, Asked, Work},
    ui::{
        controls::{Button, focus_on, heading, panel, paragraph},
        palette::Palette,
    },
};
use gpui::{
    App, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Subscription, Window, div,
    prelude::*,
};
use memora::domain::{
    backup::{OnDuplicate, Preview, Summary},
    time_zone::TimeZone,
};

pub const SECTION: Section = Section {
    id: "ecran-sauvegarde",
    title: "Sauvegarde",
    order: 905,
    build: |state, _, cx| cx.new(|cx| Backup::new(state, cx)).into(),
};

struct Backup {
    state: Entity<AppState>,
    /// Données pour lesquelles les images ont été pesées.
    weighed: Option<u64>,
    /// « Choisir une sauvegarde », où revient le clavier quand l'aperçu disparaît.
    choose: FocusHandle,
    _changes: Subscription,
}

impl Backup {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: cx.observe(&state, |_, _, cx| cx.notify()),
            state,
            weighed: None,
            choose: cx.focus_handle().tab_stop(true),
        }
    }

    fn button(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        colors: Palette,
        act: impl Fn(&mut AppState, &mut Context<AppState>) + 'static,
    ) -> Button {
        let state = self.state.clone();
        let click = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| act(state, cx));
        };
        Button::new(id, label, colors, click)
    }

    /// Une action qui retire son bouton rend le clavier au choix d'une sauvegarde.
    fn leaving(
        &self,
        id: &'static str,
        label: &'static str,
        colors: Palette,
        act: impl Fn(&mut AppState, &mut Context<AppState>) + 'static,
    ) -> Button {
        let (state, choose) = (self.state.clone(), self.choose.clone());
        let click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| act(state, cx));
            focus_on(&choose, window, cx);
        };
        Button::new(id, label, colors, click)
    }

    fn save(&self, colors: Palette, cx: &App) -> Div {
        let desk = self.state.read(cx).desk();
        let mut panel = panel(colors)
            .child(heading("titre-enregistrer", 2, "Enregistrer ce profil"))
            .child(paragraph(
                "clair",
                "Le fichier n’est pas chiffré : qui l’obtient lit tout ce qu’il contient, dont le \
                 nom du profil, l’établissement, les notes et les enseignants. Memora ne pourra pas l’effacer.",
            ));
        panel = match desk.weight() {
            None => panel.child(paragraph("images", "Mesure des images…")),
            Some(Err(cause)) => {
                panel.child(paragraph("images", cause.clone()).text_color(colors.danger))
            }
            Some(Ok(weight)) if weight.count == 0 => {
                panel.child(paragraph("images", "Aucune image à emporter."))
            }
            Some(Ok(weight)) => {
                let included = desk.with_pictures();
                let label = format!(
                    "Emporter les images : {}, {}",
                    count(weight.count, "image"),
                    size(weight.bytes)
                );
                let toggle = self.button("emporter", label, colors, move |state, cx| {
                    state.include_pictures(!included, cx);
                });
                panel
                    .child(row().child(toggle.check(included)))
                    .child(paragraph(
                        "images",
                        "Sans elles, les fiches restaurées montrent « image absente » à leur place.",
                    ))
            }
        };
        // Le bouton reste, pour garder le clavier, et dit ce qui se passe.
        let label = match desk.asked() {
            Some(Asked::Save) if desk.working().is_none() => Some("Choix du fichier…"),
            Some(Asked::Save) => Some("Sauvegarde en cours…"),
            Some(Asked::Open) => None,
            None if desk.busy() => None,
            None => Some("Choisir où enregistrer…"),
        };
        if let Some(label) = label {
            let export = self.button("exporter", label, colors, AppState::export_backup);
            panel = panel.child(row().child(export.primary()));
        }
        match desk.exported() {
            None => panel,
            Some(Err(cause)) => {
                panel.child(paragraph("echec-export", cause.clone()).text_color(colors.danger))
            }
            Some(Ok((path, summary))) => panel
                .child(paragraph(
                    "fichier",
                    format!("Sauvegarde enregistrée : {}", path.display()),
                ))
                .children(self.contents("export", summary, colors, cx)),
        }
    }

    /// Ce qu'une archive contient.
    fn contents(
        &self,
        id: &'static str,
        summary: &Summary,
        colors: Palette,
        cx: &App,
    ) -> [gpui::Stateful<Div>; 3] {
        let zone = self.state.read(cx).profile().map(|p| p.details.time_zone);
        let zone = zone.or_else(|| "Europe/Paris".parse::<TimeZone>().ok());
        let day = zone.and_then(|zone| zone.date_at(summary.created_utc));
        let when = day.map_or_else(String::new, |day| {
            format!(", sauvegardé le {}", labels::long_date(day))
        });
        let held = [
            count(summary.subjects, "matière"),
            count(summary.chapters, "chapitre"),
            count(summary.courses, "cours"),
            count(summary.cycles, "cycle"),
            count(summary.results, "résultat"),
            count(summary.exams, "contrôle"),
            count(summary.supports, "carte ou fiche"),
        ];
        let mut pictures = format!(
            "{} ({}). Taille du fichier : {}.",
            count(summary.pictures.count, "image"),
            size(summary.pictures.bytes),
            size(summary.bytes)
        );
        if summary.absent_pictures > 0 {
            let absent = count(summary.absent_pictures, "image");
            pictures.push_str(&format!(" Non emportées : {absent}."));
        }
        [
            paragraph(
                (id, 0_usize),
                format!("Profil « {} »{when}.", summary.profile_name),
            ),
            paragraph((id, 1_usize), format!("{}.", held.join(", "))),
            paragraph((id, 2_usize), pictures).text_color(colors.muted),
        ]
    }

    fn found(&self, preview: &Preview, colors: Palette, cx: &App) -> Div {
        let desk = self.state.read(cx).desk();
        let mut found = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(heading("titre-contenu", 3, "Contenu de cette sauvegarde"))
            .children(self.contents("lue", &preview.summary, colors, cx));
        for (rank, double) in preview.duplicates.iter().enumerate() {
            let mut why = Vec::new();
            if double.same_name {
                why.push("même nom".to_owned());
            }
            if double.shared > 0 {
                why.push(format!("{} en commun", count(double.shared, "élément")));
            }
            found = found.child(paragraph(
                ("double", rank),
                format!(
                    "Déjà sur cet appareil : « {} », {}.",
                    double.name,
                    why.join(", ")
                ),
            ));
        }
        if desk.busy() {
            return found;
        }
        // Un seul bouton à cette place : le clavier y reste d'une étape à l'autre.
        let action = if preview.duplicates.is_empty() {
            self.leaving("avancer", "Restaurer ce profil", colors, |state, cx| {
                state.restore_archive(OnDuplicate::Refuse, cx);
            })
            .primary()
        } else if desk.confirming() {
            found = found.child(paragraph(
                "accord",
                "Un second profil sera ajouté à côté. Rien n’est remplacé ni fusionné.",
            ));
            self.leaving("avancer", "Oui, garder les deux", colors, |state, cx| {
                state.restore_archive(OnDuplicate::KeepBoth, cx);
            })
            .primary()
        } else {
            self.button("avancer", "Garder les deux…", colors, |state, cx| {
                state.ask_to_keep_both(true, cx);
            })
        };
        let give_up = self.leaving("abandonner", "Annuler", colors, AppState::discard_archive);
        found.child(row().child(action).child(give_up))
    }

    fn restore(&self, colors: Palette, cx: &App) -> Div {
        let state = self.state.read(cx);
        let desk = state.desk();
        let mut panel = panel(colors)
            .child(heading("titre-restaurer", 2, "Restaurer une sauvegarde"))
            .child(paragraph(
                "ajout",
                "La sauvegarde ajoute un profil. Aucun profil de cet appareil n’est remplacé. \
                 Son contenu s’affiche avant toute écriture.",
            ));
        let label = match desk.asked() {
            Some(Asked::Open) if desk.working().is_none() => Some("Choix du fichier…"),
            Some(Asked::Open) => Some("Lecture en cours…"),
            Some(Asked::Save) => None,
            None if desk.working() == Some(Work::Restore) => Some("Restauration en cours…"),
            None if desk.busy() => None,
            None => Some("Choisir une sauvegarde…"),
        };
        if let Some(label) = label {
            let choose = self.button("choisir", label, colors, AppState::choose_archive);
            panel = panel.child(row().child(choose.tracked(&self.choose)));
        }
        if let Some(preview) = desk.found() {
            panel = panel.child(self.found(preview, colors, cx));
        }
        match desk.restored() {
            None => panel,
            Some(Err(cause)) => panel
                .child(paragraph("echec-restauration", cause.clone()).text_color(colors.danger)),
            Some(Ok(profile)) => {
                let done = format!("Profil « {} » ajouté à cet appareil.", profile.name);
                let id = profile.id.clone();
                let label = format!("Ouvrir {}", profile.name);
                let open = self.button("ouvrir-restaure", label, colors, move |state, cx| {
                    state.switch(&id, cx);
                });
                panel
                    .child(paragraph("restaure", done))
                    .child(row().child(open))
            }
        }
    }
}

fn count(number: usize, word: &str) -> String {
    let word = match (number, word) {
        (0 | 1, _) | (_, "cours") => word.to_owned(),
        (_, "carte ou fiche") => "cartes et fiches".to_owned(),
        _ => format!("{word}s"),
    };
    format!("{number} {word}")
}

/// Taille en unités décimales, comme le système l'affiche sur macOS.
fn size(bytes: u64) -> String {
    if bytes < 1_000 {
        return format!("{bytes} o");
    }
    let tenths = |unit: u64| (bytes + unit / 20) / (unit / 10);
    // Arrondie à mille, une taille passe à l'unité suivante.
    let (value, name) = [(1_000, "ko"), (1_000_000, "Mo")]
        .into_iter()
        .map(|(unit, name)| (tenths(unit), name))
        .find(|(value, _)| *value < 10_000)
        .unwrap_or_else(|| (tenths(1_000_000_000), "Go"));
    format!("{},{} {name}", value / 10, value % 10)
}

impl Render for Backup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let revision = self.state.read(cx).revision();
        if self.weighed != Some(revision) {
            self.weighed = Some(revision);
            self.state.update(cx, AppState::weigh_pictures);
        }
        let state = self.state.read(cx);
        let colors = state.colors();
        let open = state.profile().is_some();
        let progress = state.desk().working().map(|work| {
            let text = match work {
                Work::Export => "Sauvegarde en cours…",
                Work::Read => "Lecture de la sauvegarde…",
                Work::Restore => "Restauration en cours…",
            };
            let waiting = if work == Work::Read {
                ""
            } else {
                " Tu peux changer d’écran, mais rien ne s’enregistre avant la fin."
            };
            let text = format!("{text} Laisse Memora ouvert.{waiting}");
            paragraph("en-cours", text).role(gpui::Role::Status)
        });
        let back = (!open).then(|| {
            let back = self.button("retour", "Revenir aux profils", colors, |state, cx| {
                state.visit(profiles::SECTION.id, cx);
            });
            row().child(back)
        });
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, "Sauvegarde"))
            .children(back)
            .children(progress)
            .children(open.then(|| self.save(colors, cx)))
            .child(self.restore(colors, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_counts_read_well() {
        assert_eq!(size(999), "999 o");
        assert_eq!(size(1_250), "1,3 ko");
        assert_eq!(size(12_000_000), "12,0 Mo");
        assert_eq!(size(999_949), "999,9 ko");
        assert_eq!(size(999_950), "1,0 Mo");
        assert_eq!(size(999_950_000), "1,0 Go");
        assert_eq!(count(1, "image"), "1 image");
        assert_eq!(count(2, "cours"), "2 cours");
        assert_eq!(count(3, "carte ou fiche"), "3 cartes et fiches");
    }
}
