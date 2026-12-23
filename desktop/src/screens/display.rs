//! Affichage : thème, taille des bulles, animations, mascotte et zoom.
use super::Section;
use crate::{
    labels, orbit,
    state::AppState,
    ui::controls::{Button, heading, options, panel, paragraph},
    window::page_size,
};
use gpui::{
    App, AppContext, Context, Div, Entity, Role, Stateful, Subscription, Window, div, prelude::*,
    px, relative, rems,
};
use memora::domain::{
    preferences::{CardSize, Preferences, Theme},
    today::{Surface, visible_capacity},
};

pub const SECTION: Section = Section {
    id: "ecran-affichage",
    title: "Affichage",
    order: 910,
    build: |state, _, cx| cx.new(|cx| Display::new(state, cx)).into(),
};

struct Display {
    state: Entity<AppState>,
    _changes: Subscription,
}

impl Display {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: cx.observe(&state, |_, _, cx| cx.notify()),
            state,
        }
    }

    fn change(&self, edit: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let mut preferences = state.preferences();
            edit(&mut preferences);
            state.set_preferences(preferences, cx);
        });
    }

    /// Cerveau et bulles aux proportions de la fenêtre. N'écrit rien.
    fn preview(&self, surface: Surface, size: CardSize, cx: &Context<Self>) -> Stateful<Div> {
        let colors = self.state.read(cx).colors();
        let (w, h) = (surface.width.max(1) as f32, surface.height.max(1) as f32);
        let brain = surface.brain_diameter as f32;
        let width = rems(32_f32.min(20. * w / h));
        let cards = orbit::place(surface, size);
        let label = format!("Aperçu : {}", visible(cards.len() as u32));
        let at = |x: f32, y: f32, width: f32, height: f32| {
            div()
                .absolute()
                .left(relative(x / w))
                .top(relative(y / h))
                .w(relative(width / w))
                .h(relative(height / h))
        };
        div()
            .id("apercu")
            .role(Role::Image)
            .aria_label(label)
            .relative()
            .w(width)
            .h(width * (h / w))
            .rounded_lg()
            .border_1()
            .border_color(colors.border)
            .bg(colors.background)
            .child(
                at((w - brain) / 2., (h - brain) / 2., brain, brain)
                    .rounded_full()
                    .border_2()
                    .border_color(colors.accent)
                    .bg(colors.accent.opacity(0.18)),
            )
            .children(cards.into_iter().map(|card| {
                at(card.x, card.y, card.width, card.height)
                    .rounded(px(6.))
                    .bg(colors.accent)
            }))
    }
}

fn visible(count: u32) -> String {
    match count {
        0 => "pas la place pour des bulles, les J restent en liste. Agrandis la fenêtre ou \
              réduis le zoom ou la taille des bulles"
            .into(),
        1 => "1 J visible à la fois".into(),
        n => format!("{n} J visibles à la fois"),
    }
}

impl Render for Display {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let (colors, preferences) = (state.colors(), state.preferences());
        let zoom = state.zoom_percent();
        let page = page_size(window, cx);
        let stage = |size| orbit::stage(page.width, page.height, size);
        let capacity = |size| stage(size).map_or(0, |surface| visible_capacity(surface, size));

        let themes = [
            (Theme::Dark, "theme-sombre"), //
            (Theme::Light, "theme-clair"),
        ]
        .map(|(theme, id)| {
            let choose = cx.listener(move |this, _, _, cx| this.change(|p| p.theme = theme, cx));
            Button::new(id, labels::theme(theme), colors, choose).option(theme == preferences.theme)
        });
        let sizes = CardSize::ALL.map(|size| {
            let choose = cx.listener(move |this, _, _, cx| this.change(|p| p.card_size = size, cx));
            let count = capacity(size);
            let label = format!("{} · {count}\u{a0}J", labels::card_size(size));
            Button::new(("taille", size as usize), label, colors, choose)
                .option(size == preferences.card_size)
        });
        let visible_now = capacity(preferences.card_size);
        let preview = stage(preferences.card_size)
            .map(|surface| self.preview(surface, preferences.card_size, cx));
        let motions = [
            (false, "animations-completes", "Complètes"),
            (true, "animations-reduites", "Réduites"),
        ]
        .map(|(reduced, id, label)| {
            let choose = move |_: &_, _: &mut Window, cx: &mut App| cx.set_reduce_motion(reduced);
            Button::new(id, label, colors, choose).option(reduced == cx.reduce_motion())
        });
        let shown = self.state.read(cx).shows_mascot();
        let mascots = [
            (true, "mascotte-montree", "Affichée"),
            (false, "mascotte-masquee", "Masquée"),
        ]
        .map(|(wanted, id, label)| {
            let choose = cx.listener(move |this, _, _, cx| {
                this.state.update(cx, |state, cx| {
                    let _ = state.run(cx, |session| session.show_mascot(wanted));
                });
            });
            Button::new(id, label, colors, choose).option(wanted == shown)
        });
        let zooming = |change: fn(&mut AppState, &mut Context<AppState>)| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.state.update(cx, change);
            })
        };

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, "Affichage"))
            .child(panel(colors).child(options("theme", "Thème", colors, themes)))
            .child(
                panel(colors)
                    .child(options("tailles", "Taille des bulles", colors, sizes))
                    .child(paragraph(
                        "nombre",
                        labels::sentence(&format!("Dans cette fenêtre : {}", visible(visible_now))),
                    ))
                    .children(preview),
            )
            .child(panel(colors).child(options("animations", "Animations", colors, motions)))
            .child(
                panel(colors)
                    .child(options("mascotte", "Mascotte", colors, mascots))
                    .child(
                        paragraph(
                            "mascotte-role",
                            "Elle t’accompagne à l’accueil, pendant une séance et en fin de \
                             journée. Masquée, rien d’autre ne change.",
                        )
                        .text_color(colors.muted),
                    ),
            )
            .child(
                panel(colors)
                    .child(paragraph("zoom", format!("Zoom : {zoom} %")))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(Button::new(
                                "reduire",
                                "Réduire",
                                colors,
                                zooming(AppState::zoom_out),
                            ))
                            .child(Button::new(
                                "agrandir",
                                "Agrandir",
                                colors,
                                zooming(AppState::zoom_in),
                            ))
                            .child(Button::new(
                                "normal",
                                "Taille normale",
                                colors,
                                zooming(AppState::zoom_reset),
                            )),
                    ),
            )
    }
}
