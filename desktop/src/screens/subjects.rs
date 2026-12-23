//! Matières : celles du profil, celles proposées pour son niveau, et la saisie libre.
use super::{FORM, Section, Submit, invite, new_course, row, unreadable};
use crate::{
    labels,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, heading, options, panel, paragraph, swatch},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Role, Subscription,
    Window, div, prelude::*,
};
use memora::domain::subject::{PALETTE, Subject, SubjectDetails};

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

struct Subjects {
    state: Entity<AppState>,
    lists: Loaded<Lists>,
    revision: u64,
    name: Entity<TextField>,
    /// Rang dans `PALETTE`. Sans choix, les couleurs viennent à tour de rôle.
    color: Option<usize>,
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
                // Au double-clic, la proposition suivante a déjà pris la place.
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

fn added(subjects: &[Subject], colors: Palette) -> Div {
    let names = subjects.iter().enumerate().map(|(rank, subject)| {
        let details = &subject.details;
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(swatch(details.color, colors))
            .child(paragraph(("matiere", rank), details.name.clone()).min_w_0())
    });
    let empty = subjects.is_empty();
    panel(colors)
        .child(heading("titre-matieres", 2, "Tes matières"))
        .when(empty, |el| {
            el.child(paragraph("aucune", "Aucune matière pour l’instant."))
        })
        .children(names)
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
        page.child(added(&lists.added, colors))
            .children(self.suggestions(lists, colors, cx))
            .child(self.form(colors, cx))
            .children(next)
    }
}
