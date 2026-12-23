//! Fenêtre principale : menus, raccourcis, navigation et cadre des écrans.
use crate::{
    screens::{self, Section},
    state::AppState,
    ui::{
        controls::{Button, PageScroll, heading, paragraph},
        palette::Palette,
        text_field,
    },
};
use gpui::{
    Action, AnyView, App, Bounds, Context, Div, Entity, FocusHandle, KeyBinding, Menu, MenuItem,
    Pixels, QuitMode, Rems, Role, Size, Stateful, Subscription, Window, WindowBounds,
    WindowOptions, actions, canvas, div, prelude::*, px, rems, size,
};
use memora::domain::profile::ProfileId;
use std::path::PathBuf;

actions!(
    memora,
    [
        NextControl,
        PreviousControl,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Quit
    ]
);

/// Affiche l'écran de ce rang dans le menu.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = memora, no_json)]
pub struct Show(usize);

const TITLE: &str = "Memora";
const START: Size<Pixels> = size(px(1180.), px(760.));
const SMALLEST: Size<Pixels> = size(px(420.), px(420.));
/// Largeur du menu vertical, en rem.
const MENU: f32 = 14.;
/// En dessous, en rem, le menu passe au-dessus de l'écran et défile avec lui.
const ROOMY: Size<f32> = size(46., 26.);
const BASE: f32 = 16.;

pub fn run(folder: Option<PathBuf>) {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            prepare(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, START, cx))),
                window_min_size: Some(SMALLEST),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(TITLE.into()),
                    ..Default::default()
                }),
                app_id: Some("memora".into()),
                ..Default::default()
            };
            let opening = cx.open_window(options, |window, cx| {
                cx.new(|cx| Shell::new(folder, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    // Sans fenêtre, l'application resterait invisible.
                    eprintln!("Memora ne peut pas ouvrir de fenêtre : {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}

/// Raccourcis et menus, communs à la fenêtre et aux tests.
pub fn prepare(cx: &mut App) {
    cx.set_global(PageScroll::default());
    cx.bind_keys(text_field::key_bindings());
    cx.bind_keys(screens::profiles::key_bindings());
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, None),
        KeyBinding::new("shift-tab", PreviousControl, None),
    ]);
    // Commande sur macOS, Contrôle ailleurs.
    macro_rules! bind {
        ($($key:literal => $action:expr),* $(,)?) => {
            cx.bind_keys(if cfg!(target_os = "macos") {
                [$(KeyBinding::new(concat!("cmd-", $key), $action, None)),*]
            } else {
                [$(KeyBinding::new(concat!("ctrl-", $key), $action, None)),*]
            })
        };
    }
    bind![
        "=" => ZoomIn, "+" => ZoomIn, "shift-=" => ZoomIn, "shift-+" => ZoomIn,
        "-" => ZoomOut, "0" => ZoomReset, "q" => Quit, "w" => Quit,
        "1" => Show(0), "2" => Show(1), "3" => Show(2), "4" => Show(3), "5" => Show(4),
        "6" => Show(5), "7" => Show(6), "8" => Show(7), "9" => Show(8),
    ];
    cx.on_action(|_: &Quit, cx| cx.quit());
    let screens = screens::sections().into_iter().enumerate();
    cx.set_menus([
        Menu::new(TITLE).items([MenuItem::action("Quitter Memora", Quit)]),
        Menu::new("Présentation").items(
            screens
                .map(|(rank, section)| MenuItem::action(section.title, Show(rank)))
                .chain([
                    MenuItem::separator(),
                    MenuItem::action("Agrandir", ZoomIn),
                    MenuItem::action("Réduire", ZoomOut),
                    MenuItem::action("Taille normale", ZoomReset),
                ]),
        ),
    ]);
}

pub struct Shell {
    state: Entity<AppState>,
    focus: FocusHandle,
    sections: Vec<Section>,
    /// Écrans du profil ouvert, construits à leur premier affichage.
    screens: Vec<Option<AnyView>>,
    shown: usize,
    owner: Option<ProfileId>,
    _subscriptions: [Subscription; 3],
}

impl Shell {
    pub fn new(folder: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|_| AppState::open(folder));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let sections = screens::sections();
        let subscriptions = [
            cx.observe_in(&state, window, Self::state_changed),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.state.update(cx, AppState::refresh);
                }
            }),
            // Un contrôle disparu ne doit pas emporter le clavier avec lui.
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
        ];
        let owner = state.read(cx).profile().map(|p| p.id.clone());
        Self {
            screens: sections.iter().map(|_| None).collect(),
            state,
            focus,
            sections,
            shown: 0,
            owner,
            _subscriptions: subscriptions,
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> &Entity<AppState> {
        &self.state
    }

    fn state_changed(
        &mut self,
        state: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = state.read(cx).profile().map(|p| p.id.clone());
        if owner != self.owner {
            // Rien de ce qu'affichait un profil ne passe au suivant.
            self.owner = owner;
            self.screens.fill(None);
            self.show(0, window, cx);
        }
        cx.notify();
    }

    fn show(&mut self, rank: usize, window: &mut Window, cx: &mut Context<Self>) {
        if rank >= self.sections.len() || self.owner.is_none() && rank != 0 {
            return;
        }
        self.shown = rank;
        self.focus.focus(window, cx);
        let page = &cx.global::<PageScroll>().handle;
        page.set_offset(Default::default());
        cx.notify();
    }

    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if forward {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        cx.global_mut::<PageScroll>().follow_focus = true;
        cx.notify();
    }

    fn screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyView {
        let (state, section) = (&self.state, &self.sections[self.shown]);
        self.screens[self.shown]
            .get_or_insert_with(|| (section.build)(state.clone(), window, cx))
            .clone()
    }

    fn menu(&self, compact: bool, colors: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let links = self.sections.iter().enumerate().map(|(rank, section)| {
            let show = cx.listener(move |this, _, window, cx| this.show(rank, window, cx));
            Button::new(section.id, section.title, colors, show)
                .link(rank == self.shown)
                .pinned(!compact)
        });
        div()
            .id("menu")
            .role(Role::TabList)
            .aria_label("Écrans")
            .flex()
            .flex_none()
            .gap_2()
            .p_3()
            .bg(colors.panel)
            .border_color(colors.border)
            .map(|el| {
                if compact {
                    el.flex_wrap().w_full().border_b_1()
                } else {
                    el.flex_col().w(rems(MENU)).h_full().border_r_1()
                }
            })
            .children(links)
    }

    fn notice(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let text = self.state.read(cx).notice()?.clone();
        let close = cx.listener(|this, _, _, cx| this.state.update(cx, AppState::dismiss));
        let notice = div()
            .id("message")
            .role(Role::Alert)
            .aria_label(text.clone())
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .border_b_2()
            .border_color(colors.danger)
            .bg(colors.panel)
            .text_color(colors.danger)
            .child(paragraph("texte-message", text).min_w_0())
            .child(Button::new("fermer-message", "Fermer", colors, close).pinned(true));
        Some(notice)
    }

    fn unavailable(&self, cause: String, colors: Palette, cx: &mut Context<Self>) -> Div {
        let retry = cx.listener(|this, _, _, cx| this.state.update(cx, AppState::retry));
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_4()
            .child(heading("titre", 1, "Memora ne peut pas ouvrir tes données"))
            .child(paragraph(
                "explication",
                "Elles n’ont pas été modifiées. Voici ce que répond le système :",
            ))
            .child(paragraph("cause", cause).text_color(colors.danger))
            .child(Button::new("reessayer", "Réessayer", colors, retry).primary())
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let colors = state.colors();
        let failure = state.session().err().map(ToString::to_string);
        window.set_rem_size(px(BASE * f32::from(state.zoom_percent()) / 100.));
        let compact = is_compact(window);

        let margin = rems(if compact { 0.75 } else { 1.5 });
        let menu = self.owner.is_some() && failure.is_none();
        let page = match failure {
            Some(cause) => self.unavailable(cause, colors, cx).into_any_element(),
            None => self.screen(window, cx).into_any_element(),
        };
        let scroll = cx.global::<PageScroll>().handle.clone();
        div()
            .id("memora")
            .role(Role::Application)
            .aria_label(TITLE)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NextControl, window, cx| {
                this.move_focus(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousControl, window, cx| {
                this.move_focus(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.state.update(cx, AppState::zoom_in);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.state.update(cx, AppState::zoom_out);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.state.update(cx, AppState::zoom_reset);
            }))
            .on_action(cx.listener(|this, show: &Show, window, cx| {
                this.show(show.0, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_color(colors.text)
            .text_size(rems(1.))
            .children(self.notice(colors, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(menu && !compact, |el| {
                        el.child(self.menu(compact, colors, cx))
                    })
                    .child(
                        div()
                            .id("page")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .when(menu && compact, |el| {
                                el.child(self.menu(compact, colors, cx))
                            })
                            .child(
                                div()
                                    .p(margin)
                                    .max_w(rems(60.))
                                    .child(measure(menu && compact, margin))
                                    .child(page),
                            ),
                    ),
            )
    }
}

/// Dimensions de la fenêtre en pixels logiques, avant zoom.
fn unzoomed(window: &Window) -> Size<f32> {
    let zoom = window.rem_size() / px(BASE);
    let view = window.viewport_size();
    size(view.width / px(1.) / zoom, view.height / px(1.) / zoom)
}

fn is_compact(window: &Window) -> bool {
    let view = unzoomed(window);
    view.width < ROOMY.width * BASE || view.height < ROOMY.height * BASE
}

/// Retient la place réelle d'un écran, et redessine si elle a changé.
fn measure(under_menu: bool, margin: Rems) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            let margins = margin.to_pixels(window.rem_size()) * 2.;
            let page = cx.global_mut::<PageScroll>();
            let menu = page.handle.bounds_for_item(0).filter(|_| under_menu);
            let taken = menu.map_or(px(0.), |menu| menu.size.height);
            let view = page.handle.bounds().size;
            let room = size(view.width - margins, view.height - margins - taken);
            if room != page.room {
                page.room = room;
                window.defer(cx, |window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

/// Place offerte à un écran, en pixels logiques avant zoom.
pub fn page_size(window: &Window, cx: &App) -> Size<f32> {
    let (room, zoom) = (cx.global::<PageScroll>().room, window.rem_size() / px(BASE));
    size(room.width / px(1.) / zoom, room.height / px(1.) / zoom)
}
