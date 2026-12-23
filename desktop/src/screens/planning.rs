//! Planning : la charge et les J d'une semaine ou d'un mois, et la redistribution proposée
//! quand un jour proche est trop chargé.
use super::{
    Section, redistribution,
    reschedule::{Closed, MoveView},
    review::{is_deliberate, is_first},
    row,
    today::{line, preparation_line},
    unreadable,
};
use crate::{
    labels,
    session::{Calendar, PlannedDay, day_preparations},
    state::{AppState, Loaded},
    ui::{
        controls::{
            Button, SMALL, back_to_top, focus_on, heading, options, panel, paragraph,
            reveal_on_focus,
        },
        palette::Palette,
    },
    window::page_size,
};
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Hsla, Role, Stateful, Subscription,
    Text, Window, div, prelude::*, px, relative, rems,
};
use memora::{
    domain::{
        cycle::CycleId,
        engine::Step,
        planning::{Card, Mark, View},
        redistribution::Proposal,
    },
    usecases::redistribution::Outcome,
};
use std::collections::HashMap;

pub const SECTION: Section = Section {
    id: "ecran-planning",
    title: "Planning",
    order: 150,
    build: |state, window, cx| cx.new(|cx| Planning::new(state, window, cx)).into(),
};

/// Largeur de page, en pixels logiques, à partir de laquelle un mois tient en sept colonnes.
const GRID: f32 = 700.;
/// Hauteur du graphique, en rem.
const CHART: f32 = 9.;
/// Part de cette hauteur prise par la barre la plus haute. Son nombre tient au-dessus.
const TALLEST: f32 = 0.8;

/// Noms des boutons « Déplacer », distincts même pour deux J d'un même chapitre.
fn move_names<'a>(cards: impl Iterator<Item = (&'a Card, Step)>) -> HashMap<CycleId, String> {
    let (cycles, names): (Vec<_>, Vec<_>) = cards
        .map(|(card, step)| {
            let step = labels::step_of(step, card.course_date);
            let name = format!(
                "Déplacer : {}, {}, {step}",
                card.subject_name, card.chapter_title
            );
            (card.cycle_id.clone(), name)
        })
        .unzip();
    cycles.into_iter().zip(labels::distinct(names)).collect()
}

/// Pourquoi une proposition en remplace une autre.
fn outdated(latest: &Proposal) -> &'static str {
    if latest.is_empty() {
        "ta charge, tes plafonds ou le jour ont changé : aucun J n’a été déplacé, et plus \
         aucun jour proche n’est trop chargé"
    } else {
        "ta charge, tes plafonds ou le jour ont changé : aucun J n’a été déplacé. Voici la \
         nouvelle proposition"
    }
}

struct Planning {
    state: Entity<AppState>,
    view: View,
    /// Un jour de la période affichée. Absent, elle suit le jour courant.
    date: Option<NaiveDate>,
    calendar: Loaded<Calendar>,
    /// Proposition affichée à la place du planning.
    deciding: Option<Proposal>,
    /// Déplacement d'un J, affiché à la place du planning.
    moving: Option<(Entity<MoveView>, Subscription)>,
    /// Change avec la proposition : un appui commencé sur l'une n'accepte pas l'autre.
    round: usize,
    /// Ce qui vient de s'afficher : Tab repart de là.
    landing: FocusHandle,
    /// Jour choisi dans le mois, qui porte `landing` au lieu de la période.
    chosen: Option<NaiveDate>,
    revision: u64,
    _changes: Subscription,
}

impl Planning {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe_in(&state, window, |this, state, window, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
                this.follow(window, cx);
            }
            cx.notify();
        });
        let mut planning = Self {
            view: View::Week,
            date: None,
            calendar: Err("".into()),
            deciding: None,
            moving: None,
            round: 0,
            landing: cx.focus_handle(),
            chosen: None,
            revision: 0,
            _changes: changes,
            state,
        };
        planning.reload(cx);
        planning
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.calendar = state.load_with(|session| session.calendar(self.view, self.date));
        cx.notify();
    }

    /// Une proposition affichée ne reste pas à l'écran si elle ne vaut plus.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(shown), Ok(calendar)) = (&self.deciding, &self.calendar) else {
            return;
        };
        if *shown != calendar.overload {
            let latest = calendar.overload.clone();
            self.state
                .update(cx, |state, cx| state.refuse(outdated(&latest), cx));
            self.decide(Some(latest), window, cx);
        }
    }

    fn display(&mut self, view: View, date: Option<NaiveDate>, cx: &mut Context<Self>) {
        (self.view, self.date, self.chosen) = (view, date, None);
        self.reload(cx);
    }

    /// Période suivante ou précédente, sans sortir du calendrier.
    fn turn(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Ok(calendar) = &self.calendar else { return };
        let date = self.date.unwrap_or(calendar.today);
        let next = match (self.view, forward) {
            (View::Month, true) => date.checked_add_months(Months::new(1)),
            (View::Month, false) => date.checked_sub_months(Months::new(1)),
            (_, true) => date.checked_add_days(Days::new(7)),
            (_, false) => date.checked_sub_days(Days::new(7)),
        };
        if let Some(next) = next.filter(|next| self.view.bounds(*next).is_ok()) {
            self.display(self.view, Some(next), cx);
        }
    }

    /// Montre la semaine d'un jour choisi dans le mois, clavier sur ce jour.
    fn open_day(&mut self, date: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        self.display(View::Week, Some(date), cx);
        self.chosen = Some(date);
        focus_on(&self.landing, window, cx);
    }

    /// Le clavier quitte le bouton d'accord : une proposition ne s'accepte pas sans avoir
    /// été lue.
    fn decide(&mut self, proposal: Option<Proposal>, window: &mut Window, cx: &mut Context<Self>) {
        (self.deciding, self.chosen) = (proposal, None);
        self.round += 1;
        back_to_top(cx);
        self.landing.focus(window, cx);
        cx.notify();
    }

    fn open_move(&mut self, cycle: CycleId, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| MoveView::new(self.state.clone(), cycle, cx));
        let closed = cx.subscribe_in(&view, window, |this, _, event: &Closed, window, cx| {
            this.moving = None;
            if let Some(date) = event.0.filter(|date| View::Week.bounds(*date).is_ok()) {
                this.display(View::Week, Some(date), cx);
                this.chosen = Some(date);
            }
            back_to_top(cx);
            focus_on(&this.landing, window, cx);
            cx.notify();
        });
        (self.deciding, self.chosen) = (None, None);
        back_to_top(cx);
        view.update(cx, |view, cx| view.focus(window, cx));
        self.moving = Some((view, closed));
        cx.notify();
    }

    /// Bouton qui ouvre le déplacement d'un J.
    fn mover(card: &Card, name: String, colors: Palette, cx: &mut Context<Self>) -> Button {
        let cycle = card.cycle_id.clone();
        let key = format!("deplacer-{}", cycle.as_str());
        let open = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.open_move(cycle.clone(), window, cx);
            }
        });
        Button::new(key, "Déplacer", colors, open)
            .quiet()
            .spoken(name)
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(proposal) = self.deciding.clone() else {
            return;
        };
        let outcome = self.state.update(cx, |state, cx| {
            let outcome = state.run(cx, |session| session.accept(&proposal));
            match &outcome {
                Ok(Outcome::Applied) => {
                    let text = match proposal.moves.len() {
                        1 => "1\u{a0}J déplacé.".into(),
                        count => format!("{count}\u{a0}J déplacés."),
                    };
                    state.announce(text, None, cx);
                }
                Ok(Outcome::Outdated(latest)) => state.refuse(outdated(latest), cx),
                Err(_) => {}
            }
            outcome
        });
        match outcome {
            Ok(Outcome::Applied) => self.decide(None, window, cx),
            Ok(Outcome::Outdated(latest)) => self.decide(Some(latest), window, cx),
            // La proposition reste affichée sous le message.
            Err(_) => {}
        }
    }

    fn proposal(
        &self,
        proposal: &Proposal,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let round = self.round;
        let accept = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) && this.round == round {
                this.accept(window, cx);
            }
        });
        let close = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.decide(None, window, cx);
            }
        });
        let label = match proposal.moves.len() {
            0 => None,
            1 => Some("Accepter ce déplacement".into()),
            count => Some(format!("Accepter les {count} déplacements")),
        };
        let refuse = match label {
            Some(_) => "Refuser, ne rien déplacer",
            None => "Revenir au planning",
        };
        let accept = label
            .map(|label| Button::new(("accepter", self.round), label, colors, accept).primary());
        let choices = proposal.conflicts.iter().flat_map(|c| &c.choices);
        let names = move_names(choices.map(|c| (&c.item.card, c.item.step)));
        div()
            .id("proposition")
            .role(Role::Group)
            .aria_label("Proposition de répartition")
            .track_focus(&self.landing)
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, "Répartition des J"))
            .children(accept.is_some().then(|| {
                paragraph(
                    "accord",
                    "Rien ne change tant que tu n’acceptes pas. La proposition s’accepte ou se \
                     refuse en entier.",
                )
            }))
            .child(redistribution::contents(
                proposal,
                &self.state,
                colors,
                |choice| {
                    let card = &choice.item.card;
                    let name = names.get(&card.cycle_id).cloned().unwrap_or_default();
                    Self::mover(card, name, colors, cx)
                },
            ))
            .child(
                row()
                    .children(accept)
                    .child(Button::new("refuser", refuse, colors, close)),
            )
    }

    fn overload(
        &self,
        proposal: &Proposal,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if proposal.is_empty() {
            return None;
        }
        let open = cx.listener(|this, event: &ClickEvent, window, cx| {
            if let (true, Ok(calendar)) = (is_first(event), &this.calendar) {
                let proposal = calendar.overload.clone();
                this.decide(Some(proposal), window, cx);
            }
        });
        let label = if proposal.moves.is_empty() {
            "Voir ce qui est à trancher"
        } else {
            "Voir la répartition proposée"
        };
        Some(
            panel(colors)
                .border_color(colors.danger)
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .child(
                    paragraph(
                        "surcharge",
                        "Aujourd’hui ou l’un des six jours suivants est trop chargé.",
                    )
                    .min_w_0(),
                )
                .child(Button::new("voir", label, colors, open).primary()),
        )
    }

    fn controls(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let views = [(View::Week, "Semaine"), (View::Month, "Mois")];
        let views = views.into_iter().enumerate().map(|(rank, (view, name))| {
            let show = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.display(view, this.date, cx);
            });
            Button::new(("vue", rank), name, colors, show).option(self.view == view)
        });
        let views: Vec<_> = views.collect();
        let [before, now, after] = match self.view {
            View::Month => ["Mois précédent", "Mois en cours", "Mois suivant"],
            _ => ["Semaine précédente", "Semaine en cours", "Semaine suivante"],
        };
        let back = cx.listener(|this, _: &ClickEvent, _, cx| this.turn(false, cx));
        let reset = cx.listener(|this, _: &ClickEvent, _, cx| this.display(this.view, None, cx));
        let forward = cx.listener(|this, _: &ClickEvent, _, cx| this.turn(true, cx));
        // Côte à côte tant que la place le permet.
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap_3()
            .child(options("vues", "Afficher", colors, views))
            .child(
                row()
                    .min_w_0()
                    .child(Button::new("avant", before, colors, back))
                    .child(Button::new("maintenant", now, colors, reset))
                    .child(Button::new("apres", after, colors, forward)),
            )
    }

    fn period(&self, calendar: &Calendar) -> String {
        let days = (calendar.days.first(), calendar.days.last());
        let (Some(first), Some(last)) = days else {
            return String::new();
        };
        match self.view {
            View::Month => labels::month(first.day.date),
            _ => format!(
                "Du {} au {}",
                labels::long_date(first.day.date),
                labels::long_date(last.day.date)
            ),
        }
    }

    /// Un jour de la semaine : sa charge en toutes lettres, puis ses J.
    fn day(
        &self,
        planned: &PlannedDay,
        today: NaiveDate,
        names: &HashMap<CycleId, String>,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let date = planned.day.date;
        let title = day_title(date, today);
        let entries = planned.day.entries.iter().enumerate();
        let entries = entries.map(|(rank, entry)| {
            let done = matches!(entry.mark, Mark::Done { .. });
            let state = if done { "Terminé : " } else { "" };
            let text = format!("{state}{}", labels::entry(entry));
            let mover = (!done).then(|| {
                let name = names.get(&entry.card.cycle_id).cloned();
                Self::mover(&entry.card, name.unwrap_or_default(), colors, cx)
            });
            row()
                .justify_between()
                .child(line(("j", rank), entry, None, text, colors))
                .children(mover)
        });
        let entries: Vec<_> = entries.collect();
        let over = planned.load.as_ref().is_some_and(|load| load.excess() > 0);
        let preparations = day_preparations(&planned.day);
        let preparations = preparations.iter().enumerate();
        let preparations = preparations.map(|(rank, found)| {
            row().child(preparation_line(("preparation", rank), found, colors))
        });
        panel(colors)
            // Un jour sans J tient sur une ligne.
            .py_4()
            .id(("jour", date.num_days_from_ce() as usize))
            .role(Role::Group)
            .aria_label(title.clone())
            .child(
                row()
                    .justify_between()
                    .child(heading("titre-jour", 2, title))
                    .child(
                        paragraph("charge", labels::sentence(&labels::planned(planned)))
                            .text_size(rems(SMALL))
                            .text_color(if over { colors.danger } else { colors.muted }),
                    ),
            )
            .children(entries)
            .children(preparations)
            .when(self.chosen == Some(date), |el| {
                el.relative()
                    .track_focus(&self.landing)
                    .focus(|style| style.border_color(colors.focus))
                    .child(reveal_on_focus(self.landing.clone(), window))
            })
    }

    /// Un mois : un bouton par jour, en calendrier si la place le permet, sinon en liste.
    fn month(
        &self,
        calendar: &Calendar,
        width: f32,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let grid = width >= GRID;
        let mut cells = Vec::new();
        for planned in &calendar.days {
            let date = planned.day.date;
            let open = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.open_day(date, window, cx);
                }
            });
            let title = day_title(date, calendar.today);
            let full = format!("{title} : {}", labels::planned(planned));
            let label = if grid { in_cell(planned) } else { full.clone() };
            let button = Button::new(("date", date.day() as usize), label, colors, open);
            let button = button.spoken(full);
            cells.push(div().min_w_0().child(if date == calendar.today {
                button.primary()
            } else {
                button
            }));
        }
        let page = panel(colors)
            .child(heading("titre-jours", 2, "Jour par jour"))
            .child(paragraph(
                "aide-mois",
                "Choisis un jour pour voir ses J dans sa semaine.",
            ));
        let first = calendar.days.first().map(|planned| planned.day.date);
        let Some(first) = first.filter(|_| grid) else {
            return page.child(div().flex().flex_col().gap_2().children(cells));
        };
        let names = first.iter_days().take(7);
        let mut names: Vec<_> = names
            .map(|date| (date.weekday().num_days_from_monday(), date))
            .collect();
        names.sort();
        let names = names.into_iter().map(|(_, date)| {
            div()
                .text_color(colors.muted)
                .child(silent(labels::short_weekday(date)))
        });
        let blanks = (0..first.weekday().num_days_from_monday()).map(|_| div());
        page.child(
            div()
                .grid()
                .grid_cols(7)
                .gap_1()
                .children(names)
                .children(blanks)
                .children(cells),
        )
    }
}

fn day_title(date: NaiveDate, today: NaiveDate) -> String {
    let day = labels::capitalized(&labels::long_date(date));
    let now = if date == today {
        " · aujourd’hui"
    } else {
        ""
    };
    format!("{day}{now}")
}

/// Texte court d'une case du mois. Le lecteur d'écran reçoit le texte complet.
fn in_cell(planned: &PlannedDay) -> String {
    let load = planned.load.as_ref();
    let todo = load.map_or(0, |load| load.tasks.len());
    let excess = load.map_or(0, |load| load.excess());
    let mut parts = Vec::new();
    match labels::done(planned) {
        0 => {}
        1 => parts.push("1 fait".into()),
        count => parts.push(format!("{count} faits")),
    }
    if todo > 0 {
        match load.map_or(0, labels::preparations) {
            0 => parts.push(format!("{todo}\u{a0}J")),
            count if count == todo => parts.push(format!("{count}\u{a0}prép.")),
            count => {
                parts.push(format!("{}\u{a0}J", todo - count));
                parts.push(format!("{count}\u{a0}prép."));
            }
        }
    }
    if excess > 0 {
        parts.push(format!("{excess} de trop"));
    } else if load.is_some_and(|load| load.is_unavailable()) {
        parts.push("indispo.".into());
    }
    let day = planned.day.date.day();
    match parts.is_empty() {
        true => day.to_string(),
        false => format!("{day} : {}", parts.join(", ")),
    }
}

/// Texte affiché, déjà dit autrement aux lecteurs d'écran.
fn silent(text: String) -> Text {
    Text::new_inaccessible(text.into())
}

/// J et préparations d'un jour, du bas vers le haut de sa barre.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bar {
    within: usize,
    excess: usize,
    done: usize,
    /// Préparations à faire, comprises dans `within` et `excess`.
    preparations: usize,
    limit: Option<usize>,
}

impl Bar {
    fn new(planned: &PlannedDay) -> Self {
        let load = planned.load.as_ref();
        let excess = load.map_or(0, |load| load.excess());
        Self {
            within: load.map_or(0, |load| load.tasks.len()) - excess,
            excess,
            done: labels::done(planned),
            preparations: load.map_or(0, labels::preparations),
            limit: load.and_then(|load| load.capacity.map(|l| l.revisions() as usize)),
        }
    }

    fn total(self) -> usize {
        self.within + self.excess + self.done
    }
}

/// Nombre de J en haut de l'échelle. Un plafond très au-dessus des barres ne les écrase pas.
fn scale(bars: &[Bar]) -> usize {
    let most = bars.iter().map(|bar| bar.total()).max().unwrap_or(0).max(1);
    let limits = bars.iter().filter_map(|bar| bar.limit);
    limits
        .filter(|l| *l <= 2 * most)
        .max()
        .unwrap_or(0)
        .max(most)
}

/// Hauteur, en J, où écrire le nombre d'une barre : juste au-dessus d'elle, ou du trait du
/// plafond s'il le barrerait.
fn above(total: usize, limit: Option<usize>, scale: f32) -> usize {
    let hidden = |limit: &usize| {
        let gap = limit.saturating_sub(total) as f32 / scale * TALLEST * CHART;
        *limit >= total && gap < 1.8
    };
    limit.filter(hidden).unwrap_or(total)
}

/// Charge par jour. Les jours détaillés plus bas en sont l'équivalent textuel.
fn chart(calendar: &Calendar, width: f32, colors: Palette) -> Option<Div> {
    let bars: Vec<_> = calendar.days.iter().map(Bar::new).collect();
    let busiest = calendar.days.iter().zip(&bars);
    let (busiest, most) = busiest.rev().max_by_key(|(_, bar)| bar.total())?;
    if most.total() == 0 {
        return Some(panel(colors).child(paragraph("vide", "Aucun J sur cette période.")));
    }
    let scale = scale(&bars) as f32;
    let height = |count: usize| relative(count as f32 / scale * TALLEST);
    // Panneau et espaces déduits.
    let column = (width - 40.) / bars.len() as f32;
    let columns = calendar.days.iter().zip(&bars).map(|(planned, bar)| {
        let segment = |count: usize, color: Hsla| {
            let part = count as f32 / bar.total().max(1) as f32;
            (count > 0).then(|| div().w_full().h(relative(part)).bg(color))
        };
        let limit = bar.limit.filter(|l| *l > 0 && *l as f32 <= scale);
        let date = planned.day.date;
        let label = if column >= 60. {
            format!("{} {}", labels::short_weekday(date), date.day())
        } else if column >= 18. || date.day() % 7 == 1 {
            date.day().to_string()
        } else {
            String::new()
        };
        let total = Some(bar.total()).filter(|total| *total > 0 && column >= 18.);
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(rems(CHART))
                    .border_b_1()
                    .border_color(colors.border)
                    .when(bar.limit == Some(0), |el| {
                        el.bg(colors.border.opacity(0.3)).border_1()
                    })
                    .flex()
                    .flex_col()
                    .justify_end()
                    .items_center()
                    .children(total.map(|total| {
                        div()
                            .absolute()
                            .left_0()
                            .w_full()
                            .bottom(height(above(total, limit, scale)))
                            .mb(px(2.))
                            .flex()
                            .justify_center()
                            .child(silent(total.to_string()))
                    }))
                    .child(
                        div()
                            .w_full()
                            .max_w(rems(1.5))
                            .h(height(bar.total()))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .gap(px(2.))
                            .children(segment(bar.done, colors.muted))
                            .children(segment(bar.excess, colors.danger))
                            .children(segment(bar.within, colors.accent)),
                    )
                    .children(limit.map(|limit| {
                        div()
                            .absolute()
                            .left_0()
                            .w_full()
                            .bottom(height(limit))
                            .h(px(2.))
                            .bg(colors.text)
                    })),
            )
            .child(
                div()
                    .h(rems(1.5))
                    .whitespace_nowrap()
                    .text_color(colors.muted)
                    .child(silent(label)),
            )
    });
    let shows = |test: fn(&Bar) -> bool| bars.iter().any(test);
    let key = |mark: Div, text: &str| {
        let text = div().min_w_0().child(silent(text.into()));
        row().flex_nowrap().child(mark).child(text)
    };
    let square = |color: Hsla| div().flex_none().size(rems(0.8)).rounded_sm().bg(color);
    let line = div().flex_none().w(rems(0.8)).h(px(2.)).bg(colors.text);
    let drawn = |limit: usize| limit > 0 && limit as f32 <= scale;
    let legend = [
        shows(|b| b.within > 0).then(|| key(square(colors.accent), "À faire")),
        shows(|b| b.excess > 0).then(|| key(square(colors.danger), "Au-delà du plafond")),
        shows(|b| b.done > 0).then(|| key(square(colors.muted), "Terminés")),
        bars.iter()
            .any(|b| b.limit.is_some_and(drawn))
            .then(|| key(line, "Plafond")),
        shows(|b| b.limit == Some(0)).then(|| {
            let mark = square(colors.border.opacity(0.3));
            key(
                mark.border_1().border_color(colors.border),
                "Jour indisponible",
            )
        }),
    ];
    let sum = |count: fn(&Bar) -> usize| bars.iter().map(count).sum::<usize>();
    let spoken = format!(
        "Graphique de charge. À faire : {}, terminés : {}. Jour le plus chargé : {}, {}. \
         Chaque jour est détaillé plus bas.",
        labels::amount(sum(|b| b.within + b.excess), sum(|b| b.preparations)),
        sum(|b| b.done),
        labels::long_date(busiest.day.date),
        labels::amount(most.total(), most.preparations),
    );
    let drawing = div()
        .id("graphique")
        .role(Role::Image)
        .aria_label(spoken)
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .gap(px(if column >= 18. { 4. } else { 1. }))
                .children(columns),
        )
        .child(row().gap_4().children(legend.into_iter().flatten()));
    let title = if shows(|b| b.preparations > 0) {
        "J et préparations par jour"
    } else {
        "Nombre de J par jour"
    };
    let title = heading("titre-graphique", 2, title);
    Some(panel(colors).child(title).child(drawing))
}

impl Render for Planning {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        if let Some((view, _)) = &self.moving {
            return div().child(view.clone());
        }
        if let Some(proposal) = &self.deciding {
            return div().child(self.proposal(proposal, colors, cx));
        }
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title));
        let calendar = match &self.calendar {
            Ok(calendar) => calendar,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        // Le cadre de l'écran ne dépasse pas 60 rem.
        let width = page_size(window, cx).width.min(960.);
        let period = self.period(calendar);
        let period = div()
            .id("periode")
            .role(Role::Group)
            .aria_label(period.clone())
            .child(heading("titre-periode", 2, period))
            .when(self.chosen.is_none(), |el| el.track_focus(&self.landing));
        let page = page
            .children(self.overload(&calendar.overload, colors, cx))
            .child(self.controls(colors, cx))
            .child(period)
            .children(chart(calendar, width, colors));
        match self.view {
            View::Month => page.child(self.month(calendar, width, colors, cx)),
            _ => {
                let days = calendar.days.iter();
                let entries = calendar.days.iter().flat_map(|d| &d.day.entries);
                let entries = entries.filter(|e| !matches!(e.mark, Mark::Done { .. }));
                let names = move_names(entries.map(|e| (&e.card, e.step)));
                let days =
                    days.map(|day| self.day(day, calendar.today, &names, colors, window, cx));
                page.children(days.collect::<Vec<_>>())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_far_limit_does_not_flatten_the_bars() {
        let bar = |within, limit| Bar {
            preparations: 0,
            within,
            excess: 0,
            done: 0,
            limit,
        };
        assert_eq!(scale(&[bar(3, None), bar(1, Some(5))]), 5);
        assert_eq!(scale(&[bar(3, Some(4_000_000_000)), bar(1, Some(0))]), 3);
        assert_eq!(scale(&[bar(0, None)]), 1);
    }

    #[test]
    fn a_limit_never_strikes_a_number_out() {
        assert_eq!(above(8, Some(9), 9.), 9);
        assert_eq!(above(3, Some(3), 3.), 3);
        assert_eq!(above(2, Some(9), 9.), 2);
        assert_eq!(above(8, Some(2), 8.), 8);
        assert_eq!(above(8, None, 8.), 8);
    }
}
