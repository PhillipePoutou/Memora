//! Rappels facultatifs (#33) : pour chaque type, activé ou non et à quelle heure, et où
//! en sont les envois.
use super::{FORM, Section, Submit, row, unreadable};
use crate::{
    draft,
    reminders::Status,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, heading, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{AppContext, ClickEvent, Context, Div, Entity, Subscription, Window, div, prelude::*};
use memora::domain::reminder::{Kind, Setting, Settings};

pub const SECTION: Section = Section {
    id: "ecran-rappels",
    title: "Rappels",
    order: 750,
    build: |state, _, cx| cx.new(|cx| Reminders::new(state, cx)).into(),
};

/// Nom d'un type, et les jours où il rappelle.
fn described(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::DueReviews => ("J à faire", "Les jours où au moins un J est à faire."),
        Kind::Exams => (
            "Contrôles",
            "La veille d’un contrôle, et les jours où une préparation reste à faire.",
        ),
        Kind::Reorganisation => (
            "Réorganisation",
            "Quand une nouvelle répartition de tes J attend ta réponse.",
        ),
    }
}

struct Reminders {
    state: Entity<AppState>,
    settings: Loaded<Settings>,
    revision: u64,
    /// L'heure saisie de chaque type, dans l'ordre de `Kind::ALL`.
    times: [Entity<TextField>; 3],
    _changes: Subscription,
}

impl Reminders {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            let revision = state.read(cx).revision();
            if this.revision != revision {
                this.revision = revision;
                this.reload(cx);
            }
            cx.notify();
        });
        let settings = state.read(cx).load_with(|session| session.reminders());
        let times = Kind::ALL.map(|kind| {
            // Trois champs : chacun dit le rappel qu'il règle.
            let label = match kind {
                Kind::DueReviews => "Heure des J à faire (HH:MM)",
                Kind::Exams => "Heure des contrôles (HH:MM)",
                Kind::Reorganisation => "Heure de la réorganisation (HH:MM)",
            };
            let at = settings.as_ref().map(|s| s.get(kind).at.to_string());
            let at = at.unwrap_or_default();
            cx.new(|cx| TextField::new(label, &at, cx))
        });
        Self {
            revision: state.read(cx).revision(),
            settings,
            times,
            state,
            _changes: changes,
        }
    }

    /// Une heure en cours de saisie reste : seule une heure enregistrée qui change la
    /// remplace.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let fresh = self.state.read(cx).load_with(|session| session.reminders());
        if let Ok(fresh) = &fresh {
            for (kind, field) in Kind::ALL.into_iter().zip(&self.times) {
                let before = self.settings.as_ref().map(|s| s.get(kind).at);
                let at = fresh.get(kind).at;
                if before.is_ok_and(|before| before != at) || before.is_err() {
                    field.update(cx, |field, cx| field.set_text(&at.to_string(), cx));
                }
            }
        }
        self.settings = fresh;
    }

    /// Vrai si le réglage est enregistré.
    fn save(&self, kind: Kind, setting: Setting, done: String, cx: &mut Context<Self>) -> bool {
        self.state.update(cx, |state, cx| {
            let saved = state.run(cx, |session| session.set_reminder(kind, setting));
            if saved.is_ok() {
                state.announce(done, None, cx);
            }
            saved.is_ok()
        })
    }

    /// Activer ou couper garde l'heure enregistrée.
    fn switch(&mut self, rank: usize, cx: &mut Context<Self>) {
        let kind = Kind::ALL[rank];
        let Ok(settings) = &self.settings else { return };
        let mut setting = settings.get(kind);
        setting.enabled = !setting.enabled;
        let name = described(kind).0;
        // L'heure enregistrée, qu'une saisie en cours ne change pas.
        let done = if setting.enabled {
            format!("Rappel « {name} » activé, à {}.", setting.at)
        } else {
            format!("Rappel « {name} » coupé.")
        };
        self.save(kind, setting, done, cx);
    }

    fn set_time(&mut self, rank: usize, cx: &mut Context<Self>) {
        let kind = Kind::ALL[rank];
        let Ok(settings) = &self.settings else { return };
        let mut setting = settings.get(kind);
        let Some(at) = draft::clock(&self.times[rank].read(cx).text()) else {
            return self.state.update(cx, |state, cx| {
                state.refuse("écris l’heure comme 17:30", cx);
            });
        };
        setting.at = at;
        let name = described(kind).0;
        let done = format!("Rappel « {name} » : {at}.");
        // Écrite comme elle est enregistrée. Refusée, la saisie reste.
        if self.save(kind, setting, done, cx) {
            self.times[rank].update(cx, |field, cx| field.set_text(&at.to_string(), cx));
        }
    }

    fn kind(&self, rank: usize, setting: Setting, colors: Palette, cx: &mut Context<Self>) -> Div {
        let kind = Kind::ALL[rank];
        let (name, when) = described(kind);
        let toggle = cx.listener(move |this, _: &ClickEvent, _, cx| this.switch(rank, cx));
        let toggle = Button::new(("activer", rank), "Activé", colors, toggle)
            .spoken(format!("Rappel « {name} » activé"))
            .check(setting.enabled);
        let keep = cx.listener(move |this, _: &ClickEvent, _, cx| this.set_time(rank, cx));
        let keep = Button::new(("heure", rank), "Enregistrer l’heure", colors, keep)
            .spoken(format!("Enregistrer l’heure du rappel « {name} »"));
        panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(move |this, _: &Submit, _, cx| this.set_time(rank, cx)))
            .child(heading(
                ["titre-j", "titre-controles", "titre-reorganisation"][rank],
                2,
                name,
            ))
            .child(paragraph(("quand", rank), when))
            .child(
                paragraph(
                    ("texte", rank),
                    format!(
                        "Texte visible sur l’écran verrouillé : « {} »",
                        kind.message()
                    ),
                )
                .text_color(colors.muted),
            )
            .child(row().child(toggle))
            .child(self.times[rank].clone())
            .child(row().child(keep))
    }
}

impl Render for Reminders {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let colors = state.colors();
        let zone = state.profile().map(|p| p.details.time_zone.name());
        let delivery = state.delivery().cloned();
        for field in &self.times {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let delivery = delivery.map(|status| match status {
            Status::Off => (
                "Aucun rappel activé : Memora ne demande rien à ton système.".to_owned(),
                colors.muted,
            ),
            Status::Ready(about) => (about.to_owned(), colors.muted),
            Status::Refused => (
                "Ton système a coupé les notifications : aucun rappel ne part. Réactive-les \
                 dans ses réglages. Le reste de Memora fonctionne."
                    .to_owned(),
                colors.danger,
            ),
            Status::Unreadable => (
                "Memora n’a pas pu relire tes données pour les rappels : aucun ne part tant que \
                 cela dure. Il réessaie chaque minute."
                    .to_owned(),
                colors.danger,
            ),
            Status::Failed(cause) => (
                format!(
                    "Un rappel n’est pas parti. Le reste de Memora fonctionne. Détail \
                     technique : {cause}"
                ),
                colors.danger,
            ),
        });
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title))
            .child(paragraph(
                "quand-ouverte",
                "Les rappels partent quand Memora est ouverte. Fermée, rien ne part.",
            ))
            .children(delivery.map(|(text, color)| paragraph("envois", text).text_color(color)));
        let settings = match &self.settings {
            Ok(settings) => *settings,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        let kinds: Vec<_> = Kind::ALL
            .into_iter()
            .enumerate()
            .map(|(rank, kind)| self.kind(rank, settings.get(kind), colors, cx))
            .collect();
        page.children(zone.map(|zone| {
            paragraph(
                "fuseau",
                format!("Heures dans le fuseau de ton profil : {zone}."),
            )
            .text_color(colors.muted)
        }))
        .children(kinds)
    }
}
