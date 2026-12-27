//! Les bulles des J du jour autour du centre, l'anneau de progression et l'arrivée d'un J
//! terminé. Le cerveau statique occupe le même cadre au repos et en activité.
use crate::{
    labels,
    orbit::Area,
    ui::{
        controls::{reveal_on_focus, ring, subject_icon},
        palette::{Palette, paint},
    },
};
use gpui::{
    Animation, AnimationExt, App, ClickEvent, Div, Hsla, IntoElement, PathBuilder, Pixels, Point,
    RenderOnce, Role, SharedString, Window, canvas, div, ease_in_out, point, prelude::*, rems,
};
use memora::domain::{
    color::Color, group::Group, preferences::CardSize, subject::IconId, today::Surface,
};
use std::{f32::consts::TAU, time::Duration};

/// Du départ du J terminé à sa place libérée.
pub const FLIGHT: Duration = Duration::from_millis(1650);
/// Part de l'animation où le J a atteint le centre, qui s'éclaire et fait avancer l'anneau.
const ARRIVAL: f32 = 0.65;

/// Point de remplacement par la scène interactive #52. Taille en rem, zoom compris.
pub fn brain(side: f32, resting: bool) -> Div {
    use crate::ui::drawing::{Drawing, colored};
    let network = Drawing {
        name: "reseau",
        svg: include_str!("../../../assets/interface/reseau.svg"),
    };
    div()
        .opacity(if resting { 0.58 } else { 1. })
        .child(colored(network, side))
}

/// Un J terminé qui rejoint le centre.
pub struct Flight {
    /// Distingue deux arrivées de suite.
    pub rank: usize,
    pub from: Area,
    pub color: Color,
    /// Progression affichée au départ.
    pub before: f32,
}

/// Une longueur de la surface, qui suit le zoom.
fn length(pixels: f32) -> gpui::Rems {
    rems(pixels / 16.)
}

fn at(area: Area) -> Div {
    div()
        .absolute()
        .left(length(area.x))
        .top(length(area.y))
        .w(length(area.width))
        .h(length(area.height))
}

fn middle(area: Area) -> (f32, f32) {
    (area.x + area.width / 2., area.y + area.height / 2.)
}

pub fn center(surface: Surface) -> Area {
    let side = surface.brain_diameter as f32;
    Area {
        x: (surface.width as f32 - side) / 2.,
        y: (surface.height as f32 - side) / 2.,
        width: side,
        height: side,
    }
}

/// Tout ce qui entoure le contenu du centre. `links` relie des bulles au centre, dans la
/// couleur de leur matière.
pub fn scene(
    surface: Surface,
    links: Vec<(Area, Color)>,
    progress: f32,
    flight: Option<Flight>,
    colors: Palette,
) -> Div {
    let disc = center(surface);
    let base = div()
        .relative()
        .flex_none()
        .mx_auto()
        .w(length(surface.width as f32))
        .h(length(surface.height as f32));
    // Halo fixe, sans horloge ni mouvement quand la journée est au repos.
    let base = base.children((0..12).map(|i| {
        let spread = (surface.height.min(surface.width) as f32 - disc.width) * i as f32 / 24.;
        at(Area {
            x: disc.x - spread,
            y: disc.y - spread,
            width: disc.width + 2. * spread,
            height: disc.height + 2. * spread,
        })
        .rounded_full()
        .bg(colors.accent.opacity(0.013))
    }));
    let links: Vec<(Area, Hsla)> = links
        .into_iter()
        .map(|(area, color)| (area, paint(color)))
        .collect();
    let Some(flight) = flight else {
        return base.child(drawing(disc, links, progress, colors));
    };
    let Flight {
        rank,
        from,
        color,
        before,
    } = flight;
    let color = paint(color);
    let animation = || Animation::new(FLIGHT);
    let mut linked = links;
    linked.push((from, color));
    base.child(div().absolute().size_full().with_animation(
        ("anneau", rank),
        animation(),
        move |el, time| {
            let progress = before + (progress - before) * arrived(time);
            el.child(drawing(disc, linked.clone(), progress, colors))
        },
    ))
    .child(
        at(disc)
            .rounded_full()
            .with_animation(("lueur", rank), animation(), move |el, time| {
                el.bg(color.opacity(0.4 * (arrived(time) * TAU / 2.).sin().max(0.)))
            }),
    )
    .child(
        div()
            .absolute()
            .rounded_full()
            .border_1()
            .border_color(colors.text)
            .bg(color)
            .with_animation(("arrivee", rank), animation(), move |el, time| {
                let way = ease_in_out((time / ARRIVAL).min(1.));
                let ((x, y), (to_x, to_y)) = (middle(from), middle(disc));
                let side = 44. - 28. * way;
                el.left(length(x + (to_x - x) * way - side / 2.))
                    .top(length(y + (to_y - y) * way - side / 2.))
                    .size(length(side))
                    .opacity(1. - arrived(time))
            }),
    )
}

/// 0 pendant le trajet, puis jusqu'à 1 une fois le centre atteint.
fn arrived(time: f32) -> f32 {
    ((time - ARRIVAL) / (1. - ARRIVAL)).clamp(0., 1.)
}

/// Liaisons, disque et anneau. Le nombre de J terminés est écrit à part.
fn drawing(disc: Area, links: Vec<(Area, Hsla)>, progress: f32, colors: Palette) -> Div {
    let lines = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let scale = window.rem_size() / 16.;
            let place = |(x, y): (f32, f32)| bounds.origin + point(scale * x, scale * y);
            let (x, y) = middle(disc);
            let radius = disc.width / 2.;
            for (area, color) in links {
                let (from_x, from_y) = middle(area);
                let share = radius / (from_x - x).hypot(from_y - y).max(radius);
                let edge = (x + (from_x - x) * share, y + (from_y - y) * share);
                stroke(
                    &[place((from_x, from_y)), place(edge)],
                    scale * 2.,
                    color.opacity(0.8),
                    window,
                );
            }
            let radius = radius - 5.;
            let arc = |share: f32| -> Vec<Point<Pixels>> {
                (0..=96)
                    .map(|step| TAU * share * step as f32 / 96.)
                    .map(|turn| place((x + radius * turn.sin(), y - radius * turn.cos())))
                    .collect()
            };
            stroke(&arc(1.), scale * 5., colors.line, window);
            if progress > 0. {
                stroke(&arc(progress.min(1.)), scale * 5., colors.accent, window);
            }
        },
    );
    div()
        .absolute()
        .size_full()
        .child(at(disc).rounded_full().bg(gpui::linear_gradient(
            160.,
            gpui::linear_color_stop(colors.soft, 0.),
            gpui::linear_color_stop(colors.raised, 1.),
        )))
        .child(lines.absolute().size_full())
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

/// Contenu du centre, posé sur le disque.
pub fn core(surface: Surface, content: impl IntoElement) -> Div {
    at(center(surface))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(length(surface.brain_diameter as f32 * 0.12))
        .text_center()
        .debug_selector(|| "centre".into())
        .child(content)
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Un J, ou ceux d'un chapitre : matière, étape et retard, chapitre au survol et au focus.
#[derive(IntoElement)]
pub struct Bubble {
    area: Area,
    size: CardSize,
    id: SharedString,
    /// Le J en toutes lettres, pour les lecteurs d'écran.
    spoken: SharedString,
    subject: SharedString,
    color: Color,
    icon: IconId,
    step: SharedString,
    late: bool,
    chapter: SharedString,
    colors: Palette,
    on_click: OnClick,
}

impl Bubble {
    /// `None` pour un groupe vide, que le cœur ne rend jamais.
    pub fn new(
        group: &Group,
        (area, size): (Area, CardSize),
        colors: Palette,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Option<Self> {
        let card = &group.items.first()?.card;
        Some(Self {
            area,
            size,
            id: format!("bulle-{}", group.chapter.as_str()).into(),
            spoken: labels::group(group).into(),
            subject: card.subject_name.clone().into(),
            color: card.subject_color,
            icon: card.subject_icon.clone(),
            step: labels::short_step(group).into(),
            late: group.items.iter().any(|item| item.measures.days_late > 0),
            chapter: card.chapter_title.clone().into(),
            colors,
            on_click: Box::new(on_click),
        })
    }
}

impl RenderOnce for Bubble {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let own = window.use_keyed_state(self.id.clone(), cx, |_, cx| {
            (cx.focus_handle().tab_stop(true), false)
        });
        let (focus, hovered) = own.read(cx).clone();
        let (text, lines) = match self.size {
            CardSize::Compact => (0.78, 1),
            CardSize::Standard => (0.88, 2),
            CardSize::Large => (1., 3),
        };
        let chapter = (hovered || focus.is_focused(window)).then_some(self.chapter);
        let written = gpui::Text::new_inaccessible;
        at(self.area)
            .id(self.id)
            .track_focus(&focus)
            .role(Role::Button)
            .aria_label(self.spoken)
            .flex()
            .flex_col()
            .justify_center()
            .px_3()
            .rounded(rems(1.55))
            .border_1()
            .border_color(paint(self.color.readable_on(c.theme)))
            .bg(gpui::linear_gradient(
                145.,
                gpui::linear_color_stop(c.soft, 0.),
                gpui::linear_color_stop(c.panel, 1.),
            ))
            .text_size(rems(text))
            .line_height(rems(text * 1.25))
            .cursor_pointer()
            .hover(|style| style.bg(c.raised))
            .active(|style| style.opacity(0.8))
            .focus(|style| style.border_color(c.focus).shadow(ring(c)))
            .on_hover(move |hovered, _, cx| {
                own.update(cx, |own, cx| {
                    own.1 = *hovered;
                    cx.notify();
                });
            })
            .on_click(self.on_click)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(subject_icon(&self.icon, self.color, c))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(written(self.subject)),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .text_color(if self.late { c.danger } else { c.muted })
                    .child(written(self.step)),
            )
            .children(chapter.map(|title| {
                div()
                    .text_ellipsis()
                    .line_clamp(lines)
                    .child(written(title))
            }))
            .child(reveal_on_focus(focus, window))
    }
}
