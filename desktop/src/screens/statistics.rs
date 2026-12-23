//! Statistiques : la moyenne générale des notes et sa courbe, puis, à part, l'historique des
//! J. La moyenne ne figure nulle part ailleurs.
use super::{Section, history::HistoryView, review::is_first, row, today::plural, unreadable};
use crate::{
    labels,
    session::Statistics,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, FIGURE, caption, heading, named_icon, options, panel, paragraph},
        palette::{Palette, paint},
    },
};
use chrono::{Months, NaiveDate};
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, Hsla, PathBuilder, Pixels, Point, Role,
    Subscription, Window, canvas, div, point, prelude::*, px, relative, rems,
};
use memora::domain::{
    average::{self, Period, Window as Days},
    exam::ExamId,
};

pub const SECTION: Section = Section {
    id: "ecran-statistiques",
    title: "Statistiques",
    order: 600,
    build: |state, _, cx| cx.new(|cx| StatisticsScreen::new(state, cx)).into(),
};

/// Écart, en jours, au-delà duquel deux points ne sont plus reliés : la courbe laisse voir la
/// lacune.
const GAP: i64 = 14;
/// Haut du repère vertical, en centièmes sur 20.
const TOP: f32 = 2000.;

const PERIODS: [(Period, &str); 3] = [
    (Period::Month, "1 mois"),
    (Period::Quarter, "3 mois"),
    (Period::Year, "1 an"),
];

fn months(period: Period) -> u32 {
    match period {
        Period::Month => 1,
        Period::Quarter => 3,
        Period::Year => 12,
    }
}

struct StatisticsScreen {
    state: Entity<AppState>,
    period: Period,
    /// Nombre de durées de recul depuis aujourd'hui.
    back: u32,
    statistics: Loaded<Statistics>,
    /// Point survolé ou choisi. Sans lui, le dernier.
    chosen: Option<NaiveDate>,
    /// Historique des J, affiché à la place de la moyenne.
    history: Option<Entity<HistoryView>>,
    revision: u64,
    _changes: Subscription,
}

impl StatisticsScreen {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
            }
            cx.notify();
        });
        let mut screen = Self {
            statistics: Err("".into()),
            period: Period::Month,
            back: 0,
            chosen: None,
            history: None,
            revision: 0,
            _changes: changes,
            state,
        };
        screen.reload(cx);
        screen
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        let months = months(self.period) * self.back;
        self.statistics = state.load_with(|session| {
            let until = match months {
                0 => None,
                months => session.today()?.checked_sub_months(Months::new(months)),
            };
            session.statistics(self.period, until)
        });
        cx.notify();
    }

    fn display(&mut self, period: Period, back: u32, cx: &mut Context<Self>) {
        (self.period, self.back, self.chosen) = (period, back, None);
        self.reload(cx);
    }

    /// Jamais après aujourd'hui, ni avant la première note.
    fn can_slide(&self, forward: bool) -> bool {
        let Ok(found) = &self.statistics else {
            return false;
        };
        let first = found.averages.noted_days.map(|(first, _)| first);
        if forward {
            self.back > 0
        } else {
            first.is_some_and(|first| first < found.averages.window.from)
        }
    }

    /// Fait glisser d'une durée.
    fn slide(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.can_slide(forward) {
            let back = if forward {
                self.back - 1
            } else {
                self.back + 1
            };
            self.display(self.period, back, cx);
        }
    }

    fn controls(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let periods = PERIODS
            .into_iter()
            .enumerate()
            .map(|(rank, (period, name))| {
                let show = cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if is_first(event) {
                        this.display(period, 0, cx);
                    }
                });
                Button::new(("duree", rank), name, colors, show).option(self.period == period)
            });
        let periods: Vec<_> = periods.collect();
        let back = cx.listener(|this, event: &ClickEvent, _, cx| {
            if is_first(event) {
                this.slide(false, cx);
            }
        });
        let forward = cx.listener(|this, event: &ClickEvent, _, cx| {
            if is_first(event) {
                this.slide(true, cx);
            }
        });
        let reset = cx.listener(|this, _: &ClickEvent, _, cx| this.display(this.period, 0, cx));
        panel(colors)
            .child(div().child(options("durees", "Durée", colors, periods)))
            .child(
                row()
                    .child(
                        Button::new("avant", "Période précédente", colors, back)
                            .disabled(!self.can_slide(false)),
                    )
                    .child(
                        Button::new("apres", "Période suivante", colors, forward)
                            .disabled(!self.can_slide(true)),
                    )
                    .child(Button::new(
                        "maintenant",
                        "Jusqu’à aujourd’hui",
                        colors,
                        reset,
                    )),
            )
    }

    fn averages(&self, found: &Statistics, colors: Palette, cx: &mut Context<Self>) -> Div {
        let averages = &found.averages;
        let window = averages.window;
        let period = format!(
            "Du {} au {}.",
            labels::long_date(window.from),
            labels::long_date(window.to)
        );
        let general = match averages.general {
            Some(value) => {
                let value = labels::on_twenty(value);
                div()
                    .id("generale")
                    .role(Role::Paragraph)
                    .aria_label(format!("Moyenne générale : {value}."))
                    .child(caption("Moyenne générale", colors))
                    .child(
                        div()
                            .text_size(rems(FIGURE))
                            .line_height(relative(1.2))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(gpui::Text::new_inaccessible(value.into())),
                    )
            }
            None => paragraph(
                "generale",
                "Pas de moyenne sur cette durée : aucune note ne compte.",
            ),
        };
        let subjects = averages.subjects.iter().enumerate().map(|(rank, subject)| {
            let known = found.subjects.iter().find(|s| s.id == subject.subject);
            let name = known.map_or("", |s| s.details.name.as_str());
            let value = labels::on_twenty(subject.average);
            let icon = known.map(|s| {
                let id = ("icone-matiere", rank);
                named_icon(id, &s.details.icon, s.details.color, colors)
            });
            let share = subject.average.hundredths() as f32 / TOP;
            let tint = known.map_or(colors.accent, |s| {
                paint(s.details.color.readable_on(colors.theme))
            });
            let line = div()
                .id(("matiere", rank))
                .role(Role::Paragraph)
                .aria_label(format!("{name} : {value}."))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_x_3()
                        .child(gpui::Text::new_inaccessible(name.to_owned().into()))
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(gpui::Text::new_inaccessible(value.into())),
                        ),
                )
                // La barre redit la valeur écrite.
                .child(
                    div().h(rems(0.375)).rounded_full().bg(colors.raised).child(
                        div()
                            .h_full()
                            .w(relative(share.clamp(0., 1.)))
                            .rounded_full()
                            .bg(tint),
                    ),
                );
            row().gap_3().flex_nowrap().children(icon).child(line)
        });
        let left = averages.without_coefficient.iter().enumerate();
        let left = left.map(|(rank, id)| {
            let exam = exam_name(found, id);
            paragraph(
                ("sans-coefficient", rank),
                format!("Sans coefficient, laissée de côté : {exam}. Ajoute-le dans Évaluations."),
            )
            .text_color(colors.danger)
        });
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.controls(colors, cx))
            .child(
                panel(colors)
                    .child(heading("titre-moyenne", 2, "Moyenne des notes"))
                    .child(paragraph("periode", period).text_color(colors.muted))
                    .child(general)
                    .children(subjects)
                    .children(left),
            );
        let rules = labels::AVERAGE_RULES.into_iter().enumerate();
        let rules =
            rules.map(|(rank, rule)| paragraph(("regle", rank), rule).text_color(colors.muted));
        let rules = panel(colors)
            .child(heading("titre-regles", 2, "Comment c’est calculé"))
            .children(rules);
        if averages.points.is_empty() {
            return page.child(rules);
        }
        let points = averages
            .points
            .iter()
            .enumerate()
            .map(|(rank, point)| paragraph(("point", rank), described(found, point)));
        page.child(self.chart(found, colors, cx))
            .child(
                panel(colors)
                    .child(heading("titre-valeurs", 2, "Jours notés"))
                    .children(points),
            )
            .child(rules)
    }

    /// La courbe. Elle répète en image les valeurs écrites dessous.
    fn chart(&self, found: &Statistics, colors: Palette, cx: &mut Context<Self>) -> Div {
        let averages = &found.averages;
        let window = averages.window;
        let places: Vec<_> = averages
            .points
            .iter()
            .map(|p| (p.date, spot(window, p)))
            .collect();
        let selected = averages.points.iter().find(|p| Some(p.date) == self.chosen);
        let selected = selected.or(averages.points.last());
        let readout = selected.map(|p| described(found, p)).unwrap_or_default();
        let line = places.clone();
        let (grid, curve) = (colors.line, colors.accent);
        let lines = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let at = |(x, y): (f32, f32)| {
                    bounds.origin + point(bounds.size.width * x, bounds.size.height * y)
                };
                for level in [0., 0.5, 1.] {
                    stroke(&[at((0., level)), at((1., level))], px(1.), grid, window);
                }
                for pair in line.windows(2) {
                    let [(from, a), (to, b)] = [pair[0], pair[1]];
                    if (to - from).num_days() <= GAP {
                        stroke(&[at(a), at(b)], px(2.), curve, window);
                    }
                }
            },
        )
        .size_full();
        let dots = places
            .into_iter()
            .enumerate()
            .map(|(rank, (date, (x, y)))| {
                let shown = selected.is_some_and(|p| p.date == date);
                let hover = cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.chosen = Some(date);
                        cx.notify();
                    }
                });
                let touch = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.chosen = Some(date);
                    cx.notify();
                });
                div()
                    .id(("repere", rank))
                    .absolute()
                    .left(relative(x))
                    .top(relative(y))
                    .ml(rems(-0.45))
                    .mt(rems(-0.45))
                    .size(rems(0.9))
                    .rounded_full()
                    .border_2()
                    .border_color(colors.text)
                    .bg(if shown { colors.text } else { colors.accent })
                    .on_hover(hover)
                    .on_click(touch)
            });
        let scale = div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .text_color(colors.muted)
            .children(["20", "10", "0"].map(|mark| gpui::Text::new_inaccessible(mark.into())));
        let count = averages.points.len();
        let s = plural(count);
        let summary = format!(
            "Courbe de la moyenne générale sur 20, {count} jour{s} noté{s}. Les valeurs sont \
             écrites sous la courbe."
        );
        panel(colors)
            .child(heading("titre-courbe", 2, "Courbe"))
            .child(
                div()
                    .id("courbe")
                    .role(Role::Image)
                    .aria_label(summary)
                    .flex()
                    .gap_3()
                    .h(rems(12.))
                    .p_2()
                    .child(scale)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .h_full()
                            .child(lines)
                            .children(dots),
                    ),
            )
            .child(paragraph("choisi", readout))
            .child(
                paragraph(
                    "lacunes",
                    "Un trait relie deux jours notés à deux semaines d’écart au plus. Ailleurs, \
                     rien n’est supposé.",
                )
                .text_color(colors.muted),
            )
    }
}

/// Place d'un point, en part de la largeur et de la hauteur.
fn spot(window: Days, point: &average::Point) -> (f32, f32) {
    let width = (window.to - window.from).num_days().max(1);
    let x = (point.date - window.from).num_days() as f32 / width as f32;
    (x, 1. - point.general.hundredths() as f32 / TOP)
}

fn stroke(points: &[Point<Pixels>], width: Pixels, color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(width);
    let Some((first, rest)) = points.split_first() else {
        return;
    };
    path.move_to(*first);
    for next in rest {
        path.line_to(*next);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn exam_name(found: &Statistics, id: &ExamId) -> String {
    let Some(exam) = found.exams.iter().find(|e| e.id == *id) else {
        return String::new();
    };
    let subject = found.subjects.iter().find(|s| s.id == exam.details.subject);
    let subject = subject.map_or("", |s| s.details.name.as_str());
    format!(
        "{} de {subject} du {}",
        labels::exam_kind(exam.details.kind),
        labels::short_date(exam.details.date)
    )
}

/// Un jour noté : la moyenne atteinte et les notes reçues, sur 20.
fn described(found: &Statistics, point: &average::Point) -> String {
    let marks = point.marks.iter().map(|mark| {
        let subject = found.subjects.iter().find(|s| s.id == mark.subject);
        let subject = subject.map_or("", |s| s.details.name.as_str());
        format!("{subject} {}", labels::on_twenty(mark.value))
    });
    let marks: Vec<_> = marks.collect();
    format!(
        "{} : moyenne générale {}. Notes du jour : {}.",
        labels::capitalized(&labels::long_date(point.date)),
        labels::on_twenty(point.general),
        marks.join(", ")
    )
}

impl Render for StatisticsScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let views = [(false, "Moyenne des notes"), (true, "Historique des J")];
        let views = views
            .into_iter()
            .enumerate()
            .map(|(rank, (history, name))| {
                let show = cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if is_first(event) && history != this.history.is_some() {
                        let state = this.state.clone();
                        this.history = history.then(|| cx.new(|cx| HistoryView::new(state, cx)));
                        cx.notify();
                    }
                });
                Button::new(("vue", rank), name, colors, show)
                    .option(self.history.is_some() == history)
            });
        let views: Vec<_> = views.collect();
        let page: Div = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title))
            .child(div().child(options("vues", "Afficher", colors, views)));
        if let Some(history) = &self.history {
            return page.child(history.clone());
        }
        match &self.statistics {
            Ok(found) => page.child(self.averages(found, colors, cx)),
            Err(cause) => page.child(unreadable(cause.clone(), &self.state, colors)),
        }
    }
}
