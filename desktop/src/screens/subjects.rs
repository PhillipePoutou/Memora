//! Matières : celles du profil, celles proposées pour son niveau, et la saisie libre.
use super::{FORM, Section, Submit, invite, new_course, row, unreadable};
use crate::{
    labels,
    session::Problem,
    state::{AppState, Loaded},
    ui::{
        controls::{
            Button, focus_on, heading, named_icon, options, panel, paragraph, subject_icon,
        },
        palette::{Palette, paint},
        text_field::TextField,
    },
};
use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Role, Subscription,
    Window, div, prelude::*, rems, svg,
};
use memora::domain::{
    subject::{IconId, PALETTE, Subject, SubjectDetails, SubjectId},
    subject_icon::{CATALOG, subject_mark},
};

pub const SECTION: Section = Section {
    id: "ecran-matieres",
    title: "Matières",
    order: 300,
    build: |state, _, cx| cx.new(|cx| Subjects::new(state, cx)).into(),
};

struct Lists {
    added: Vec<Subject>,
    suggested: Vec<SubjectDetails>,
}

struct Editing {
    subject: SubjectId,
    version: i64,
    icon: IconId,
    /// Rang de l'option qui reçoit le clavier à l'ouverture. Il ne suit pas la coche :
    /// l'option choisie perdrait le clavier qu'elle a.
    entry: usize,
}

struct Subjects {
    state: Entity<AppState>,
    lists: Loaded<Lists>,
    revision: u64,
    name: Entity<TextField>,
    /// Rang dans `PALETTE`. Sans choix, les couleurs viennent à tour de rôle.
    color: Option<usize>,
    /// Matière dont le pictogramme se choisit.
    editing: Option<Editing>,
    /// Dernière matière dont le choix s'est ouvert, et son « Changer l'icône », où revient
    /// le clavier.
    last: Option<SubjectId>,
    opener: FocusHandle,
    /// Le pictogramme coché à l'ouverture du choix.
    chosen: FocusHandle,
    /// Les propositions, où le clavier revient après un ajout.
    suggestions: FocusHandle,
    _changes: Subscription,
}

fn read(state: &AppState) -> Loaded<Lists> {
    state.load_with(|session| {
        Ok(Lists {
            added: session.subjects()?,
            suggested: session.suggested_subjects()?,
        })
    })
}

impl Subjects {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            let state = state.read(cx);
            if this.revision != state.revision() {
                this.revision = state.revision();
                this.lists = read(state);
            }
            cx.notify();
        });
        Self {
            lists: read(state.read(cx)),
            revision: state.read(cx).revision(),
            name: cx.new(|cx| TextField::new("Nom de la matière", "", cx)),
            color: None,
            editing: None,
            last: None,
            opener: cx.focus_handle().tab_stop(true),
            chosen: cx.focus_handle().tab_stop(true),
            suggestions: cx.focus_handle(),
            _changes: changes,
            state,
        }
    }

    fn color(&self) -> usize {
        let added = self.lists.as_ref().map_or(0, |lists| lists.added.len());
        self.color.unwrap_or(added % PALETTE.len())
    }

    fn add(&mut self, details: SubjectDetails, cx: &mut Context<Self>) -> bool {
        self.state.update(cx, |state, cx| {
            let added = state.run(cx, |session| session.add_subject(details));
            if let Ok(subject) = &added {
                let text = format!("Matière ajoutée : {}.", subject.details.name);
                state.announce(text, None, cx);
            }
            added.is_ok()
        })
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let details = SubjectDetails::new(self.name.read(cx).text(), PALETTE[self.color()]);
        if self.add(details, cx) {
            self.color = None;
            self.name.update(cx, |name, cx| name.set_text("", cx));
        }
    }

    fn edit(&mut self, subject: &Subject, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = Some(Editing {
            subject: subject.id.clone(),
            version: subject.version,
            icon: subject.details.icon.clone(),
            // Une icône inconnue fait entrer par la générique.
            entry: CATALOG
                .iter()
                .position(|entry| entry.id == subject.details.icon.as_str())
                .unwrap_or(0),
        });
        self.last = Some(subject.id.clone());
        focus_on(&self.chosen, window, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        focus_on(&self.opener, window, cx);
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = &self.editing else { return };
        let Editing {
            subject,
            version,
            icon,
            ..
        } = editing;
        let changed = self.state.update(cx, |state, cx| {
            let changed = state.run(cx, |session| session.change_icon(subject, *version, icon));
            if let Ok(subject) = &changed {
                let text = format!("Icône enregistrée : {}.", subject.details.name);
                state.announce(text, None, cx);
            }
            changed
        });
        match changed {
            Ok(_) => self.close(window, cx),
            // Modifiée ailleurs : le choix repart de ce qui est enregistré.
            Err(Problem::Conflict | Problem::NotFound) => self.close(window, cx),
            Err(_) => {}
        }
    }

    /// Aperçu, puis le catalogue. Rien n'est écrit avant « Enregistrer l'icône ».
    fn picker(
        &self,
        subject: &Subject,
        (chosen, entry_rank): (&IconId, usize),
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let details = &subject.details;
        let preview = subject_mark(chosen, details.color, colors.theme);
        let large = svg()
            .data(preview.icon.svg.as_bytes())
            .size(rems(3.))
            .flex_none()
            .text_color(paint(preview.tint));
        let choices = CATALOG.iter().enumerate().map(|(rank, entry)| {
            // Une icône inconnue se montre comme la générique, sans être cochée.
            let checked = entry.id == chosen.as_str();
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let (Some(editing), Ok(icon)) = (&mut this.editing, entry.id.parse()) {
                    editing.icon = icon;
                    cx.notify();
                }
            });
            let icon = entry.id.parse().unwrap_or_else(|_| chosen.clone());
            let button = Button::new(("icone", rank), entry.label, colors, choose)
                .option(checked)
                .icon(icon, details.color);
            if rank == entry_rank {
                button.tracked(&self.chosen)
            } else {
                button
            }
        });
        let choices: Vec<_> = choices.collect();
        let save = cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx));
        let cancel = cx.listener(|this, _: &ClickEvent, window, cx| this.close(window, cx));
        panel(colors)
            .child(heading(
                "titre-icone",
                2,
                format!("Icône de {}", details.name),
            ))
            .child(
                row()
                    .child(
                        div()
                            .id("apercu-icone")
                            .role(Role::Image)
                            .aria_label(format!("Aperçu : {}", preview.icon.alt))
                            .child(large),
                    )
                    .child(subject_icon(chosen, details.color, colors))
                    .child(paragraph("apercu-nom", details.name.clone()).min_w_0()),
            )
            .child(options("icones", "Icône", colors, choices))
            .child(
                row()
                    .child(
                        Button::new("enregistrer-icone", "Enregistrer l’icône", colors, save)
                            .primary(),
                    )
                    .child(Button::new("annuler-icone", "Annuler", colors, cancel)),
            )
    }

    fn added(&self, subjects: &[Subject], colors: Palette, cx: &mut Context<Self>) -> Div {
        let empty = subjects.is_empty();
        let names = subjects.iter().enumerate().map(|(rank, subject)| {
            let details = &subject.details;
            let change = {
                let subject = subject.clone();
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.edit(&subject, window, cx);
                })
            };
            let change = Button::new(("changer-icone", rank), "Changer l’icône", colors, change)
                .quiet()
                .spoken(format!("Changer l’icône de {}", details.name));
            let change = if self.last.as_ref() == Some(&subject.id) {
                change.tracked(&self.opener)
            } else {
                change
            };
            row()
                .justify_between()
                .child(
                    row()
                        .flex_nowrap()
                        .min_w_0()
                        .child(named_icon(
                            ("icone-matiere", rank),
                            &details.icon,
                            details.color,
                            colors,
                        ))
                        .child(paragraph(("matiere", rank), details.name.clone()).min_w_0()),
                )
                .child(change)
        });
        let names: Vec<_> = names.collect();
        panel(colors)
            .child(heading("titre-matieres", 2, "Tes matières"))
            .when(empty, |el| {
                el.child(paragraph("aucune", "Aucune matière pour l’instant."))
            })
            .children(names)
    }

    fn suggestions(
        &self,
        lists: &Lists,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mut buttons = Vec::new();
        for details in lists.suggested.iter().cloned() {
            let (name, color) = (details.name.clone(), details.color);
            let add = cx.listener(move |this, event: &ClickEvent, window, cx| {
                // Au double-clic, une autre proposition a pu prendre la place.
                if event.click_count() < 2 && this.add(details.clone(), cx) {
                    this.suggestions.focus(window, cx);
                }
            });
            // Repérée par son nom : un second appui n'ajoute pas la suivante.
            buttons.push(
                Button::new(format!("proposition-{name}"), name.clone(), colors, add)
                    .spoken(format!("Ajouter {name}"))
                    .swatch(color),
            );
        }
        (!buttons.is_empty()).then(|| {
            panel(colors)
                .id("propositions")
                .role(Role::Group)
                .aria_label("Propositions")
                .track_focus(&self.suggestions)
                .child(heading(
                    "titre-propositions",
                    2,
                    "Proposées pour ton niveau",
                ))
                .child(paragraph(
                    "aide-propositions",
                    "Choisis-en une pour l’ajouter.",
                ))
                .child(row().children(buttons))
                .into_any_element()
        })
    }

    fn form(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let chosen = self.color();
        let choices = PALETTE.into_iter().zip(labels::COLORS).enumerate();
        let choices = choices.map(|(rank, (color, name))| {
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.color = Some(rank);
                cx.notify();
            });
            Button::new(("couleur", rank), name, colors, choose)
                .option(rank == chosen)
                .swatch(color)
        });
        let choices: Vec<_> = choices.collect();
        let add = cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx));
        panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, _, cx| this.submit(cx)))
            .child(heading("titre-autre", 2, "Autre matière"))
            .child(self.name.clone())
            .child(options("couleurs", "Couleur", colors, choices))
            .child(
                row().child(Button::new("ajouter", "Ajouter cette matière", colors, add).primary()),
            )
    }
}

impl Render for Subjects {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        self.name.update(cx, |name, cx| name.set_colors(colors, cx));
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title));
        let lists = match &self.lists {
            Ok(lists) => lists,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        let next = (!lists.added.is_empty()).then(|| {
            invite(
                "Tes cours se saisissent matière par matière.",
                ("saisir", "Saisir un cours"),
                new_course::SECTION.id,
                &self.state,
                colors,
            )
        });
        let picker = self.editing.as_ref().and_then(|editing| {
            let subject = lists.added.iter().find(|s| s.id == editing.subject)?;
            let choice = (&editing.icon, editing.entry);
            Some(self.picker(subject, choice, colors, cx))
        });
        page.child(self.added(&lists.added, colors, cx))
            .children(picker)
            .children(self.suggestions(lists, colors, cx))
            .child(self.form(colors, cx))
            .children(next)
    }
}
