//! Profils : ouvrir, créer ou changer de profil. Seul écran sans profil ouvert.
use super::{FORM, Section, Submit, backup};
use crate::{
    draft::{self, Choices, Medicine, Stage, Texts},
    labels,
    state::AppState,
    ui::{
        controls::{Button, focus_on, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Div, Entity, Focusable, Subscription, Window, div,
    prelude::*,
};
use memora::domain::{
    profile::Profile,
    program::{CollegeGrade, LyceeGrade, LyceeTrack},
    time_zone::TimeZone,
};

pub const SECTION: Section = Section {
    id: "ecran-profils",
    title: "Profils",
    order: 900,
    build: |state, _, cx| cx.new(|cx| Profiles::new(state, cx)).into(),
};

/// Zone du système si le cœur la connaît, sinon celle des profils historiques.
fn time_zone() -> String {
    iana_time_zone::get_timezone()
        .ok()
        .filter(|name| name.parse::<TimeZone>().is_ok())
        .unwrap_or_else(|| "Europe/Paris".into())
}

struct Fields {
    name: Entity<TextField>,
    specialties: Entity<TextField>,
    medicine_year: Entity<TextField>,
    course: Entity<TextField>,
    course_year: Entity<TextField>,
    modules: Entity<TextField>,
    establishment: Entity<TextField>,
    time_zone: Entity<TextField>,
}

impl Fields {
    fn new(cx: &mut Context<Profiles>) -> Self {
        let mut field = |label, content: &str| cx.new(|cx| TextField::new(label, content, cx));
        Self {
            name: field("Prénom ou surnom", ""),
            specialties: field("Spécialités, séparées par des virgules (facultatif)", ""),
            medicine_year: field("Numéro de l’année d’études", ""),
            course: field("Formation", ""),
            course_year: field("Année (facultatif)", ""),
            modules: field("Modules, séparés par des virgules (facultatif)", ""),
            establishment: field("Établissement (facultatif)", ""),
            time_zone: field("Fuseau horaire", &time_zone()),
        }
    }

    fn all(&self) -> [&Entity<TextField>; 8] {
        [
            &self.name,
            &self.specialties,
            &self.medicine_year,
            &self.course,
            &self.course_year,
            &self.modules,
            &self.establishment,
            &self.time_zone,
        ]
    }

    fn texts(&self, cx: &Context<Profiles>) -> Texts {
        let text = |field: &Entity<TextField>| field.read(cx).text();
        Texts {
            name: text(&self.name),
            specialties: text(&self.specialties),
            medicine_year: text(&self.medicine_year),
            course: text(&self.course),
            course_year: text(&self.course_year),
            modules: text(&self.modules),
            establishment: text(&self.establishment),
            time_zone: text(&self.time_zone),
        }
    }
}

struct Profiles {
    state: Entity<AppState>,
    choices: Choices,
    fields: Fields,
    /// Le formulaire est toujours ouvert tant qu'il n'y a aucun profil.
    creating: bool,
    _changes: Subscription,
}

impl Profiles {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: cx.observe(&state, |_, _, cx| cx.notify()),
            state,
            choices: Choices::default(),
            fields: Fields::new(cx),
            creating: false,
        }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let details = draft::details(&self.choices, self.fields.texts(cx));
        let created = self.state.update(cx, |state, cx| match details {
            Ok(details) => state.create(details, cx),
            Err(unusable) => {
                state.refuse(&unusable.to_string(), cx);
                false
            }
        });
        if created {
            // Ne pas laisser de quoi créer deux fois le même profil.
            self.choices = Choices::default();
            self.fields = Fields::new(cx);
            self.creating = false;
        }
    }

    /// Options d'un choix du formulaire.
    fn pick<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        (id, label): (&'static str, &'static str),
        values: [T; N],
        name: fn(T) -> &'static str,
        slot: fn(&mut Choices) -> &mut Option<T>,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = *slot(&mut self.choices.clone());
        let buttons = values.into_iter().enumerate().map(|(rank, value)| {
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                *slot(&mut this.choices) = Some(value);
                cx.notify();
            });
            Button::new((id, rank), name(value), colors, choose).option(chosen == Some(value))
        });
        options(id, label, colors, buttons.collect::<Vec<_>>())
    }

    fn form(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let fields = &self.fields;
        let stage = self.pick(
            ("niveau", "Niveau"),
            Stage::ALL,
            labels::stage,
            |c| &mut c.stage,
            colors,
            cx,
        );
        let mut form = panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, _, cx| this.submit(cx)))
            .child(heading("titre-nouveau", 2, "Nouveau profil"))
            .child(paragraph(
                "local",
                "Il reste sur cet appareil. Aucun compte ni connexion n’est nécessaire.",
            ))
            .child(fields.name.clone())
            .child(stage);
        form = match self.choices.stage {
            None => form,
            Some(Stage::College) => form.child(self.pick(
                ("college", "Classe"),
                CollegeGrade::ALL,
                labels::college,
                |c| &mut c.college,
                colors,
                cx,
            )),
            Some(Stage::Lycee) => form
                .child(self.pick(
                    ("lycee", "Classe"),
                    LyceeGrade::ALL,
                    labels::lycee,
                    |c| &mut c.lycee,
                    colors,
                    cx,
                ))
                .child(self.pick(
                    ("voie", "Voie (facultatif)"),
                    LyceeTrack::ALL,
                    labels::track,
                    |c| &mut c.track,
                    colors,
                    cx,
                ))
                .child(fields.specialties.clone()),
            Some(Stage::Medicine) => form
                .child(self.pick(
                    ("medecine", "Parcours"),
                    Medicine::ALL,
                    labels::medicine,
                    |c| &mut c.medicine,
                    colors,
                    cx,
                ))
                .when(self.choices.medicine == Some(Medicine::Year), |el| {
                    el.child(fields.medicine_year.clone())
                }),
            Some(Stage::Other) => form
                .child(fields.course.clone())
                .child(fields.course_year.clone())
                .child(fields.modules.clone()),
        };
        let create = cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx));
        form.child(fields.establishment.clone())
            .child(fields.time_zone.clone())
            .child(
                div()
                    .flex()
                    .child(Button::new("creer", "Créer ce profil", colors, create).primary()),
            )
    }

    fn others(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let state = self.state.read(cx);
        let current = state.profile().map(|p| p.id.clone());
        let known = state.session().ok()?.profiles().to_vec();
        let others: Vec<_> = known
            .into_iter()
            .filter(|p| Some(&p.id) != current.as_ref())
            .enumerate()
            .map(|(rank, profile)| {
                let open = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.state
                        .update(cx, |state, cx| state.switch(&profile.id, cx));
                });
                Button::new(
                    ("ouvrir", rank),
                    format!("Ouvrir {}", profile.name),
                    colors,
                    open,
                )
            })
            .collect();
        let title = if current.is_some() {
            "Changer de profil"
        } else {
            "Profils de cet appareil"
        };
        (!others.is_empty()).then(|| {
            panel(colors)
                .child(heading("titre-autres", 2, title))
                .child(div().flex().flex_wrap().gap_2().children(others))
        })
    }
}

fn summary(profile: &Profile, colors: Palette) -> Div {
    let details = &profile.details;
    let program = details.program.as_ref();
    panel(colors)
        .child(heading("titre-actuel", 2, details.name.clone()))
        .child(paragraph(
            "programme",
            program.map_or("Niveau à compléter".into(), labels::program),
        ))
        .children(
            details
                .establishment
                .clone()
                .map(|name| paragraph("etablissement", name)),
        )
        .child(
            paragraph(
                "fuseau",
                format!("Fuseau horaire : {}", details.time_zone.name()),
            )
            .text_color(colors.muted),
        )
}

impl Render for Profiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let colors = state.colors();
        let current = state.profile().map(|profile| summary(profile, colors));
        let known = state.session().is_ok_and(|s| !s.profiles().is_empty());
        for field in self.fields.all() {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let title = if current.is_some() {
            "Profils"
        } else {
            "Bienvenue dans Memora"
        };
        let start = cx.listener(|this, _: &ClickEvent, window, cx| {
            this.creating = true;
            let name = this.fields.name.read(cx).focus_handle(cx);
            focus_on(&name, window, cx);
            cx.notify();
        });
        // Sur un appareil neuf, sans menu, la restauration part d'ici.
        let restore = self.state.read(cx).profile().is_none().then(|| {
            let state = self.state.clone();
            let go = move |_: &ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                state.update(cx, |state, cx| state.visit(backup::SECTION.id, cx));
            };
            div().flex().child(Button::new(
                "restaurer",
                "Restaurer une sauvegarde",
                colors,
                go,
            ))
        });
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, title))
            .children(current)
            .children(self.others(colors, cx))
            .child(if self.creating || !known {
                self.form(colors, cx)
            } else {
                div()
                    .flex()
                    .child(Button::new("nouveau", "Nouveau profil", colors, start))
            })
            .children(restore)
    }
}
