//! Aujourd'hui : les J en retard, ceux du jour, ceux déjà faits et les prochains.
use super::{Section, invite, new_course, review::ReviewView, row, subjects, unreadable};
use crate::{
    labels,
    session::Agenda,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, back_to_top, focus_on, heading, panel, paragraph, swatch},
        palette::Palette,
    },
};
use chrono::NaiveDate;
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Subscription, Window, div,
    prelude::*,
};
use memora::domain::{color::Color, course::ChapterId, group::Group, planning::Entry};

pub const SECTION: Section = Section {
    id: "ecran-aujourdhui",
    title: "Aujourd’hui",
    order: 100,
    build: |state, _, cx| cx.new(|cx| Today::new(state, cx)).into(),
};

/// Prochains J affichés, tous jours confondus.
const AHEAD: usize = 10;

struct Today {
    state: Entity<AppState>,
    agenda: Loaded<Agenda>,
    revision: u64,
    returns: u64,
    /// Séance affichée à la place de la liste.
    review: Option<(Entity<ReviewView>, Subscription)>,
    /// Premier J à faire, où le clavier revient après une séance.
    first: FocusHandle,
    _changes: Subscription,
}

fn read(state: &AppState) -> Loaded<Agenda> {
    state.load_with(|session| session.agenda())
}

impl Today {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            let state = state.read(cx);
            if this.revision != state.revision() {
                this.revision = state.revision();
                let before = this.agenda.as_ref().ok().map(|agenda| agenda.today);
                this.agenda = read(state);
                let today = this.agenda.as_ref().ok().map(|agenda| agenda.today);
                let back = this.returns != state.returns();
                this.returns = state.returns();
                if let Some(today) = today.filter(|_| back || today != before) {
                    this.follow(today, cx);
                }
            }
            cx.notify();
        });
        Self {
            agenda: read(state.read(cx)),
            revision: state.read(cx).revision(),
            returns: state.read(cx).returns(),
            review: None,
            first: cx.focus_handle().tab_stop(true),
            _changes: changes,
            state,
        }
    }

    /// Au retour dans la fenêtre ou un autre jour, la séance affichée se met à jour, ou
    /// laisse place aux listes.
    fn follow(&mut self, today: NaiveDate, cx: &mut Context<Self>) {
        if let Some((view, _)) = &self.review
            && !view.update(cx, |view, cx| view.follow(today, cx))
        {
            self.review = None;
        }
    }

    fn open(&mut self, chapter: &ChapterId, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self.state.update(cx, |state, cx| {
            state.run(cx, |session| session.open_bubble(chapter))
        });
        let Ok(bubble) = opened else { return };
        let view = cx.new(|cx| ReviewView::new(self.state.clone(), bubble, cx));
        let closed = cx.subscribe_in(&view, window, |this, _, _, window, cx| {
            this.review = None;
            back_to_top(cx);
            focus_on(&this.first, window, cx);
            cx.notify();
        });
        back_to_top(cx);
        view.update(cx, |view, cx| view.focus(window, cx));
        self.review = Some((view, closed));
        cx.notify();
    }

    /// J à faire, une bulle par chapitre, qui ouvre leurs séances.
    fn open_list(
        &self,
        (id, title): (&'static str, String),
        groups: &[&Group],
        holds_first: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let buttons = groups.iter().enumerate().map(|(rank, group)| {
            let chapter = group.chapter.clone();
            let open = cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.open(&chapter, window, cx);
            });
            let button = Button::new((id, rank), labels::group(group), colors, open)
                .when_some(group.items.first(), |button, item| {
                    button.swatch(item.card.subject_color)
                });
            if holds_first && rank == 0 {
                button.tracked(&self.first)
            } else {
                button
            }
        });
        let buttons: Vec<_> = buttons.collect();
        let cycles: usize = groups.iter().map(|group| group.cycles()).sum();
        (!buttons.is_empty()).then(|| {
            panel(colors)
                .child(heading(id, 2, format!("{title} ({cycles})")))
                .children(buttons)
        })
    }

    fn list(&self, agenda: &Agenda, colors: Palette, cx: &mut Context<Self>) -> Div {
        let Agenda {
            today,
            groups,
            done,
            upcoming,
            has_subject,
        } = agenda;
        let page = div().flex().flex_col().gap_5();
        if groups.is_empty() && done.is_empty() && upcoming.is_empty() {
            return page.child(if *has_subject {
                invite(
                    "Aucun J pour l’instant. Saisis un cours : son J0 apparaîtra ici.",
                    ("vers-nouveau", "Saisir un cours"),
                    new_course::SECTION.id,
                    &self.state,
                    colors,
                )
            } else {
                invite(
                    "Bienvenue ! Commence par ajouter une matière, puis saisis ton premier cours.",
                    ("vers-matieres", "Ajouter une matière"),
                    subjects::SECTION.id,
                    &self.state,
                    colors,
                )
            });
        }
        // Une bulle qui contient un retard passe devant, avec tous ses J.
        let is_late = |group: &&Group| group.items.iter().any(|i| i.measures.days_late > 0);
        let (late, due): (Vec<_>, Vec<_>) = groups.iter().partition(is_late);
        // Un jour vide n'est pas une journée achevée.
        let rest = match (groups.is_empty(), done.is_empty()) {
            (false, _) => None,
            (true, true) => Some("Rien à faire aujourd’hui."),
            (true, false) => Some("Tous les J du jour sont terminés."),
        };
        page.children(rest.map(|text| panel(colors).child(paragraph("repos", text))))
            .children(self.open_list(("retard", "En retard".into()), &late, true, colors, cx))
            .children(self.open_list(
                ("a-faire", "À faire aujourd’hui".into()),
                &due,
                late.is_empty(),
                colors,
                cx,
            ))
            .children((!done.is_empty()).then(|| {
                let title = format!("Terminés aujourd’hui ({})", done.len());
                panel(colors)
                    .child(heading("titre-faits", 2, title))
                    .children(done.iter().enumerate().map(|(rank, entry)| {
                        line(("fait", rank), entry, labels::entry(entry), colors)
                    }))
            }))
            .children((!upcoming.is_empty()).then(|| {
                let all = upcoming
                    .iter()
                    .flat_map(|day| day.entries.iter().map(|entry| (day.date, entry)));
                let more = all.clone().count().saturating_sub(AHEAD);
                let shown = all.take(AHEAD).enumerate().map(|(rank, (date, entry))| {
                    let day = labels::day_from(*today, date);
                    let text = labels::sentence(&format!("{day} : {}", labels::entry(entry)));
                    line(("prochain", rank), entry, text, colors)
                });
                panel(colors)
                    .child(heading("titre-prochains", 2, "Prochaines échéances"))
                    .children(shown)
                    .when(more > 0, |el| {
                        let text = format!("Et {more} autre{} ensuite.", plural(more));
                        el.child(paragraph("suite", text).text_color(colors.muted))
                    })
            }))
    }
}

pub(super) fn plural(count: usize) -> &'static str {
    if count > 1 { "s" } else { "" }
}

pub(super) fn line(id: (&'static str, usize), entry: &Entry, text: String, colors: Palette) -> Div {
    line_of(id, entry.card.subject_color, text, colors)
}

/// Un J avec la pastille de sa matière.
pub(super) fn line_of(
    id: (&'static str, usize),
    color: Color,
    text: String,
    colors: Palette,
) -> Div {
    row()
        .flex_nowrap()
        .child(swatch(color, colors))
        .child(paragraph(id, text).min_w_0())
}

impl Render for Today {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((review, _)) = &self.review {
            return div().child(review.clone());
        }
        let colors = self.state.read(cx).colors();
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title));
        match &self.agenda {
            Ok(agenda) => page
                .child(paragraph(
                    "date",
                    labels::sentence(&labels::long_date(agenda.today)),
                ))
                .child(self.list(agenda, colors, cx)),
            Err(cause) => page.child(unreadable(cause.clone(), &self.state, colors)),
        }
    }
}
