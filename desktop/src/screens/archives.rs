//! J finis : le dossier et ses filtres, la lecture d'un J fini, les anciens cours proposés et
//! la réactivation, qui demande toujours un accord.
use super::{
    Section,
    review::{is_deliberate, is_first},
    row, unreadable,
};
use crate::{
    labels,
    session::{ArchiveBoard, Catalog, Opened},
    state::{AppState, Loaded},
    ui::{
        controls::{Button, back_to_top, heading, options, panel, paragraph},
        palette::Palette,
    },
};
use chrono::Datelike;
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Role, Stateful, Subscription,
    Window, div, prelude::*,
};
use memora::domain::{
    archive::{ArchivedCycle, Filter, Reactivation},
    cycle::{CycleId, Target},
    subject::SubjectId,
};

pub const SECTION: Section = Section {
    id: "ecran-j-finis",
    title: "J finis",
    order: 500,
    build: |state, window, cx| cx.new(|cx| Archives::new(state, window, cx)).into(),
};

enum Mode {
    List,
    Open(Box<Opened>),
    /// La réactivation demandée, avant l'accord.
    Confirm(Reactivation, Box<ArchivedCycle>),
}

struct Archives {
    state: Entity<AppState>,
    board: Loaded<ArchiveBoard>,
    filter: Filter,
    /// Déclaré par l'élève, jamais enregistré.
    on_holiday: bool,
    mode: Mode,
    /// Change avec ce qui attend un accord : un appui commencé avant ne vaut plus.
    round: usize,
    /// Ce qui vient de s'afficher : Tab repart de là.
    landing: FocusHandle,
    revision: u64,
    _changes: Subscription,
}

impl Archives {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe_in(&state, window, |this, state, window, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
                this.follow(window, cx);
            }
            cx.notify();
        });
        let mut archives = Self {
            board: Err("".into()),
            filter: Filter::default(),
            on_holiday: false,
            mode: Mode::List,
            round: 0,
            landing: cx.focus_handle(),
            revision: 0,
            _changes: changes,
            state,
        };
        archives.reload(cx);
        archives
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.board = state.load_with(|s| s.archive_board(&self.filter, self.on_holiday));
        cx.notify();
    }

    /// Un accord demandé ne reste pas à l'écran s'il ne vaut plus.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Confirm(request, _) = &self.mode else {
            return;
        };
        let state = self.state.read(cx);
        match state.load_with(|s| s.prepare_reactivation(&request.cycle_id)) {
            Ok(latest) if latest == *request => {}
            _ => self.show(Mode::List, window, cx),
        }
    }

    fn show(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        self.round += 1;
        back_to_top(cx);
        self.landing.focus(window, cx);
        cx.notify();
    }

    fn open(&mut self, id: &CycleId, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self.state.update(cx, |state, cx| {
            state.consult(cx, |session| session.open_archive(id))
        });
        if let Ok(opened) = opened {
            self.show(Mode::Open(Box::new(opened)), window, cx);
        }
    }

    fn prepare(&mut self, entry: &ArchivedCycle, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.state.update(cx, |state, cx| {
            state.consult(cx, |session| session.prepare_reactivation(&entry.cycle.id))
        });
        if let Ok(request) = request {
            self.show(Mode::Confirm(request, Box::new(entry.clone())), window, cx);
        }
    }

    fn reactivate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Confirm(request, _) = &self.mode else {
            return;
        };
        let request = request.clone();
        // Pendant une sauvegarde, la demande reste : elle se confirme ensuite.
        if self.state.update(cx, AppState::writes_blocked) {
            return;
        }
        // Refusée, la demande ne reste pas : le message dit pourquoi.
        self.state.update(cx, |state, cx| {
            if state
                .run(cx, |session| session.reactivate(&request))
                .is_ok()
            {
                let text = "J d’entretien ouvert : son J1 est à faire aujourd’hui.";
                state.announce(text.into(), None, cx);
            }
        });
        self.show(Mode::List, window, cx);
    }

    fn refine(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.reload(cx);
    }

    /// Boutons d'un choix de filtre. Le premier, « Toutes » ou « Tous », le retire.
    fn choices<T: Clone + PartialEq + 'static>(
        key: &'static str,
        any: &'static str,
        values: Vec<(T, String)>,
        chosen: Option<&T>,
        apply: fn(&mut Filter, Option<T>),
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Button> {
        let all = std::iter::once((None, any.to_owned()));
        let values = values.into_iter().map(|(value, name)| (Some(value), name));
        let buttons = all.chain(values).enumerate().map(|(rank, (value, name))| {
            let selected = value.as_ref() == chosen;
            let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    let mut filter = this.filter.clone();
                    apply(&mut filter, value.clone());
                    this.refine(filter, cx);
                }
            });
            Button::new((key, rank), name, colors, choose).option(selected)
        });
        buttons.collect()
    }

    fn filters(&self, board: &ArchiveBoard, colors: Palette, cx: &mut Context<Self>) -> Div {
        let mut years: Vec<i32> = board.all.iter().filter_map(year).collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        let years = years.into_iter().map(|y| (y, y.to_string())).collect();
        let used = |id: &SubjectId| board.all.iter().any(|e| e.subject_id == *id);
        let subjects = board.catalog.iter().filter(|(s, _)| used(&s.id));
        let subjects = subjects.map(|(s, _)| (s.id.clone(), s.details.name.clone()));
        let subjects = subjects.collect();
        let chapters = board
            .catalog
            .iter()
            .filter(|(s, _)| Some(&s.id) == self.filter.subject.as_ref())
            .flat_map(|(_, chapters)| chapters)
            .filter(|(c, _)| board.all.iter().any(|e| e.chapter_id == c.id))
            .map(|(c, _)| (c.id.clone(), c.details.title.clone()))
            .collect::<Vec<_>>();
        let years = Self::choices(
            "annee",
            "Toutes les années",
            years,
            self.filter.year.as_ref(),
            |filter, value| filter.year = value,
            colors,
            cx,
        );
        let subjects = Self::choices(
            "matiere",
            "Toutes les matières",
            subjects,
            self.filter.subject.as_ref(),
            |filter, value| {
                filter.subject = value;
                filter.chapter = None;
            },
            colors,
            cx,
        );
        let chapters = (!chapters.is_empty()).then(|| {
            Self::choices(
                "chapitre",
                "Tous les chapitres",
                chapters,
                self.filter.chapter.as_ref(),
                |filter, value| filter.chapter = value,
                colors,
                cx,
            )
        });
        panel(colors)
            .child(div().child(options("annees", "Année de fin", colors, years)))
            .child(div().child(options("matieres", "Matière", colors, subjects)))
            .children(
                chapters.map(|chapters| {
                    div().child(options("chapitres", "Chapitre", colors, chapters))
                }),
            )
    }

    /// Une ligne du dossier ou des propositions, avec ses actions.
    fn card(
        key: &'static str,
        rank: usize,
        name: String,
        entry: &ArchivedCycle,
        open: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut actions = Vec::new();
        if open {
            let id = entry.cycle.id.clone();
            let read = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.open(&id, window, cx);
                }
            });
            actions.push(
                Button::new((key, rank * 2), "Ouvrir", colors, read)
                    .quiet()
                    .spoken(format!("Ouvrir : {name}")),
            );
        }
        let chosen = entry.clone();
        let prepare = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.prepare(&chosen, window, cx);
            }
        });
        // Un même J peut être proposé et figurer au dossier : deux noms distincts.
        let verb = if open {
            "Réactiver"
        } else {
            "Réactiver l’ancien cours"
        };
        actions.push(
            Button::new((key, rank * 2 + 1), "Réactiver", colors, prepare)
                .quiet()
                .spoken(format!("{verb} : {name}")),
        );
        div()
            .id((key, rank))
            .flex()
            .flex_col()
            .gap_1()
            .child(paragraph("nom", name))
            .child(row().children(actions))
    }

    fn list(&self, board: &ArchiveBoard, colors: Palette, cx: &mut Context<Self>) -> Div {
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .track_focus(&self.landing)
            .child(heading("titre", 1, SECTION.title));
        if board.all.is_empty() {
            return page.child(paragraph(
                "vide",
                "Aucun J fini pour l’instant. Un J rejoint ce dossier quand son dernier palier \
                 est validé.",
            ));
        }
        let holiday = cx.listener(|this, event: &ClickEvent, _, cx| {
            if is_first(event) {
                this.on_holiday = !this.on_holiday;
                this.reload(cx);
            }
        });
        let names = labels::distinct(
            board
                .suggestions
                .iter()
                .map(|e| name(&board.catalog, e))
                .collect(),
        );
        let offered = board.suggestions.iter().zip(names).enumerate();
        let offered = offered.map(|(rank, (entry, name))| {
            Self::card("proposition", rank, name, entry, false, colors, cx)
        });
        let offered: Vec<_> = offered.collect();
        let none = offered.is_empty().then(|| {
            paragraph(
                "aucune",
                "Aucun ancien cours à proposer aujourd’hui. Les propositions viennent les jours \
                 légers, ou pendant les vacances que tu déclares, pour des J finis une année \
                 passée.",
            )
        });
        let suggestions = panel(colors)
            .child(heading("titre-propositions", 2, "À ressortir ?"))
            .child(
                row().child(
                    Button::new("vacances", "Je suis en vacances", colors, holiday)
                        .check(self.on_holiday),
                ),
            )
            .children(none)
            .children(offered);
        let names = labels::distinct(
            board
                .entries
                .iter()
                .map(|e| name(&board.catalog, e))
                .collect(),
        );
        let entries = board.entries.iter().zip(names).enumerate();
        let entries = entries
            .map(|(rank, (entry, name))| Self::card("fini", rank, name, entry, true, colors, cx));
        let entries: Vec<_> = entries.collect();
        let empty = entries.is_empty();
        page.child(suggestions)
            .child(self.filters(board, colors, cx))
            .child(
                panel(colors)
                    .child(heading(
                        "titre-dossier",
                        2,
                        format!("Dossier ({})", entries.len()),
                    ))
                    .when(empty, |el| {
                        el.child(paragraph("filtre-vide", "Aucun J fini pour ce tri."))
                    })
                    .children(entries),
            )
    }

    fn reading(
        &self,
        board: &ArchiveBoard,
        opened: &Opened,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let entry = &opened.archive.entry;
        let target = match &entry.cycle.target {
            Target::Chapter(_) => None,
            Target::Course(id) => board
                .catalog
                .iter()
                .flat_map(|(_, chapters)| chapters)
                .flat_map(|(_, courses)| courses)
                .find(|c| c.id == *id)
                .and_then(|c| c.details.title.as_ref())
                .map(|title| format!("Cours : {title}.")),
            Target::Notion(id) => opened
                .notions
                .iter()
                .find(|n| n.id == *id)
                .map(|n| format!("Notion : {}.", n.details.title)),
        };
        let attempts = opened.archive.attempts.iter().enumerate();
        let attempts = attempts.map(|(rank, attempt)| {
            let day = labels::capitalized(&labels::long_date(attempt.date));
            paragraph(
                ("essai", rank),
                format!("{day} · {}.", labels::attempt(attempt)),
            )
        });
        let reviews = opened.reviews.iter().enumerate();
        let reviews = reviews.filter(|(_, review)| !review.items.is_empty());
        let reviews = reviews.map(|(rank, review)| {
            let items = review.items.iter().map(|item| {
                let checked = if item.checked {
                    "cochée"
                } else {
                    "non cochée"
                };
                let difficult = if item.difficult { ", difficile" } else { "" };
                format!("{} : {checked}{difficult}", item.title)
            });
            let items: Vec<_> = items.collect();
            paragraph(
                ("seance", rank),
                format!("Séance {} : {}.", rank + 1, items.join(" ; ")),
            )
        });
        let reviews: Vec<_> = reviews.collect();
        let back = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.show(Mode::List, window, cx);
            }
        });
        let chosen = entry.clone();
        let prepare = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.prepare(&chosen, window, cx);
            }
        });
        div()
            .flex()
            .flex_col()
            .gap_5()
            .track_focus(&self.landing)
            .child(heading("titre", 1, "J fini, en lecture"))
            .child(
                panel(colors)
                    .child(paragraph("nom", name(&board.catalog, entry)))
                    .children(target.map(|text| paragraph("cible", text)))
                    .child(paragraph(
                        "lecture",
                        "Consulter ce J ne change rien : aucune échéance n’est créée.",
                    )),
            )
            .child(
                panel(colors)
                    .child(heading("titre-essais", 2, "Essais"))
                    .when(opened.archive.attempts.is_empty(), |el| {
                        el.child(paragraph("sans-essai", "Aucun essai enregistré."))
                    })
                    .children(attempts),
            )
            .when(!reviews.is_empty(), |el| {
                el.child(
                    panel(colors)
                        .child(heading("titre-seances", 2, "Cases des séances"))
                        .children(reviews),
                )
            })
            .child(
                row()
                    .child(Button::new("reactiver", "Réactiver ce J", colors, prepare))
                    .child(Button::new("revenir", "Revenir aux J finis", colors, back)),
            )
    }

    fn confirmation(
        &self,
        board: &ArchiveBoard,
        entry: &ArchivedCycle,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let round = self.round;
        let confirm = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) && this.round == round {
                this.reactivate(window, cx);
            }
        });
        let back = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.show(Mode::List, window, cx);
            }
        });
        let first = format!(
            "Un J d’entretien s’ouvre, distinct de l’apprentissage. Son J1 est à faire \
             aujourd’hui, {}, avec des seuils plus élevés.",
            labels::long_date(board.today)
        );
        div()
            .id("confirmation")
            .role(Role::Group)
            .aria_label("Aperçu de la réactivation")
            .track_focus(&self.landing)
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, "Réactiver ce J ?"))
            .child(paragraph("vise", name(&board.catalog, entry)))
            .child(paragraph("effets", first))
            .child(paragraph(
                "intact",
                "Le J fini et son historique restent tels quels. Rien ne change tant que tu \
                 n’acceptes pas.",
            ))
            .child(
                row()
                    .child(
                        Button::new(
                            ("confirmer", round),
                            "Réactiver en entretien",
                            colors,
                            confirm,
                        )
                        .primary(),
                    )
                    .child(Button::new("renoncer", "Ne rien changer", colors, back)),
            )
    }
}

/// Année civile de la dernière séance, comme le filtre du cœur.
fn year(entry: &ArchivedCycle) -> Option<i32> {
    entry.finished_on.map(|day| day.year())
}

/// Matière, chapitre, cours et fin. Ni titre de cours ni notion : le J peut être ressorti.
fn name(catalog: &Catalog, entry: &ArchivedCycle) -> String {
    let subject = catalog.iter().find(|(s, _)| s.id == entry.subject_id);
    let subject_name = subject.map_or("", |(s, _)| s.details.name.as_str());
    let chapter = subject
        .into_iter()
        .flat_map(|(_, chapters)| chapters)
        .find(|(c, _)| c.id == entry.chapter_id);
    let title = chapter.map_or("", |(c, _)| c.details.title.as_str());
    let course = chapter
        .into_iter()
        .flat_map(|(_, courses)| courses)
        .find(|c| Some(&c.id) == entry.course_id.as_ref());
    let course = course.map_or_else(
        || " · chapitre entier".to_owned(),
        |c| format!(" · cours du {}", labels::short_date(c.details.date)),
    );
    let notion = match entry.cycle.target {
        Target::Notion(_) => " · une notion",
        _ => "",
    };
    let finished = entry.finished_on.map_or_else(
        || " · fini, date inconnue".to_owned(),
        |day| format!(" · fini le {}", labels::short_date(day)),
    );
    let step = labels::step(entry.cycle.step);
    format!("{subject_name} · {title}{course}{notion} · {step}{finished}")
}

impl Render for Archives {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let board = match &self.board {
            Ok(board) => board,
            Err(cause) => {
                return div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(heading("titre", 1, SECTION.title))
                    .child(unreadable(cause.clone(), &self.state, colors));
            }
        };
        match &self.mode {
            Mode::List => self.list(board, colors, cx),
            Mode::Open(opened) => self.reading(board, opened, colors, cx),
            Mode::Confirm(_, entry) => div().child(self.confirmation(board, entry, colors, cx)),
        }
    }
}
