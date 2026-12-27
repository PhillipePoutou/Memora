//! Fenêtre principale : menus, raccourcis, navigation et cadre des écrans.
use crate::{
    audio, files, motion,
    reminders::{self, Service},
    screens::{self, Section},
    session::Clock,
    state::{AppState, Notice},
    ui::{
        controls::{
            BODY, Button, PageScroll, back_to_top, caption, heading, paragraph, scroll_page,
        },
        drawing::{ECHO, LOGO, colored, sky},
        palette::Palette,
        slider, text_field,
    },
};
use gpui::{
    Action, AnyView, App, Bounds, Context, Div, Entity, FocusHandle, KeyBinding, Menu, MenuItem,
    Pixels, QuitMode, Rems, Role, Size, Stateful, Subscription, Task, Window, WindowBounds,
    WindowOptions, actions, canvas, div, prelude::*, px, relative, rems, size,
};
use memora::domain::{preferences::Theme, profile::ProfileId, support::Filter};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

actions!(
    memora,
    [
        NextControl,
        PreviousControl,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        PageDown,
        PageUp,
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
const ROOMY: Size<f32> = size(46., 46.);
/// Largeur d'une page, marges comprises, en rem.
const WIDEST: f32 = 60.;
const BASE: f32 = 16.;

pub fn run(folder: Option<PathBuf>, clock: Clock) {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            prepare(cx);
            // Les tests ne passent pas par ici : ils ne font aucun bruit.
            cx.set_global(audio::Outlet(Box::new(audio::Speakers::new())));
            // Ni aucune notification.
            cx.set_global(reminders::Outlet(Arc::new(reminders::System)));
            cx.set_reduce_motion(motion::reduced_by_system());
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
            let opening = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Shell::new(folder, clock, window, cx))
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
    cx.bind_keys(slider::key_bindings());
    cx.bind_keys(screens::key_bindings());
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, None),
        KeyBinding::new("shift-tab", PreviousControl, None),
        KeyBinding::new("pagedown", PageDown, None),
        KeyBinding::new("pageup", PageUp, None),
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
    /// L'écran affiché, sans le menu : Tab y repart de son premier contrôle.
    content: FocusHandle,
    echo_open: bool,
    sections: Vec<Section>,
    /// Écrans du profil ouvert, construits à leur premier affichage.
    screens: Vec<Option<AnyView>>,
    shown: usize,
    owner: Option<ProfileId>,
    rounds: Option<Rounds>,
    _subscriptions: [Subscription; 3],
}

/// Les passages du service de rappels : un à chaque changement de données, puis à
/// l'heure du prochain rappel.
struct Rounds {
    service: Arc<Mutex<Service>>,
    revision: u64,
    /// En attente. La remplacer relance un passage.
    _next: Task<()>,
}

fn round(
    service: Arc<Mutex<Service>>,
    state: Entity<AppState>,
    cx: &mut Context<Shell>,
) -> Task<()> {
    cx.spawn(async move |_, cx| {
        loop {
            let checked = service.clone();
            let (status, wait) = cx
                .background_executor()
                .spawn(async move {
                    let mut service = checked.lock().unwrap_or_else(PoisonError::into_inner);
                    service.check()
                })
                .await;
            state.update(cx, |state, cx| state.set_delivery(status, cx));
            cx.background_executor().timer(wait).await;
        }
    })
}

impl Shell {
    pub fn new(
        folder: Option<PathBuf>,
        clock: Clock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Ce qui a servi à imprimer ne reste ni d'un lancement ni d'une fermeture à l'autre.
        if let Some(folder) = &folder {
            files::clear_prints(folder);
        }
        let printed = folder.clone();
        // Sur l'application : à la fermeture, la fenêtre et sa racine sont déjà parties.
        let app: &mut App = cx;
        app.on_app_quit(move |_| {
            if let Some(folder) = &printed {
                files::clear_prints(folder);
            }
            std::future::ready(())
        })
        .detach();
        let notifier = cx.try_global::<reminders::Outlet>().map(|o| o.0.clone());
        let service = folder
            .clone()
            .zip(notifier)
            .map(|(folder, notifier)| Arc::new(Mutex::new(Service::new(folder, clock, notifier))));
        let state = cx.new(|_| AppState::open(folder, clock));
        let rounds = service.map(|service| Rounds {
            revision: state.read(cx).revision(),
            _next: round(service.clone(), state.clone(), cx),
            service,
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let content = cx.focus_handle();
        let sections = screens::sections();
        let subscriptions = [
            cx.observe_in(&state, window, Self::state_changed),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.state.update(cx, AppState::refresh);
                }
            }),
            // Un contrôle disparu ne doit pas emporter le clavier avec lui.
            cx.on_focus_lost(window, |this, window, cx| this.content.focus(window, cx)),
        ];
        let owner = state.read(cx).profile().map(|p| p.id.clone());
        Self {
            screens: sections.iter().map(|_| None).collect(),
            shown: home(&sections, owner.is_some()),
            state,
            focus,
            content,
            echo_open: false,
            sections,
            owner,
            rounds,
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
        // Les données ont pu changer : la file des rappels est reprise.
        let revision = state.read(cx).revision();
        if let Some(rounds) = &mut self.rounds
            && rounds.revision != revision
        {
            rounds.revision = revision;
            rounds._next = round(rounds.service.clone(), state.clone(), cx);
        }
        let owner = state.read(cx).profile().map(|p| p.id.clone());
        if owner != self.owner {
            // Rien de ce qu'affichait un profil ne passe au suivant.
            self.owner = owner;
            self.screens.fill(None);
            state.update(cx, |state, _| {
                state.release_all();
                state.clear_desk();
            });
            self.show(home(&self.sections, self.owner.is_some()), window, cx);
        }
        let destination = state.update(cx, |state, _| state.take_destination());
        if let Some(id) = destination {
            let rank = self.sections.iter().position(|section| section.id == id);
            self.show(rank.unwrap_or(self.shown), window, cx);
        }
        cx.notify();
    }

    /// Choix de l'élève, au menu ou par un raccourci.
    fn browse(&mut self, rank: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.show(rank, window, cx) {
            self.state.update(cx, |state, cx| {
                state.dismiss(cx);
                state.refresh(cx);
            });
        }
    }

    fn show(&mut self, rank: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(wanted) = self.sections.get(rank) else {
            return false;
        };
        // Sans profil ouvert, seuls les profils et la restauration.
        let open = rank == home(&self.sections, false) || wanted.id == screens::backup::SECTION.id;
        if self.owner.is_none() && !open {
            return false;
        }
        self.shown = rank;
        let section = self.sections[rank].id;
        self.state
            .update(cx, |state, _| state.set_on_screen(section));
        // Le filtre passe des cartes aux fiches et retour, et s'oublie ailleurs.
        if ![screens::supports::CARDS.id, screens::supports::SHEETS.id].contains(&section) {
            self.state
                .update(cx, |state, _| state.shelf = Filter::default());
        }
        // Aujourd'hui rouvre sur ses bulles, pas sur une séance quittée en chemin : son
        // score confirmé et ses cases sont enregistrés. De même, Planning rouvre sur la
        // semaine en cours, pas sur une proposition laissée sans réponse, et Évaluations sur
        // sa liste, comme J finis, les cartes, les fiches et l'emploi du temps : une carte
        // retournée ou un accord laissé sans réponse ne reste pas. Une saisie en cours, elle,
        // est retrouvée.
        let state = self.state.read(cx);
        for (section, screen) in self.sections.iter().zip(&mut self.screens) {
            let reopened = [
                screens::today::SECTION.id,
                screens::planning::SECTION.id,
                screens::exams::SECTION.id,
                screens::archives::SECTION.id,
                screens::timetable::SECTION.id,
                screens::supports::CARDS.id,
                screens::supports::SHEETS.id,
            ];
            if reopened.contains(&section.id) && !state.holds(section.id) {
                *screen = None;
            }
        }
        self.echo_open = false;
        self.content.focus(window, cx);
        back_to_top(cx);
        cx.notify();
        true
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

    /// Le thème de l'autre bout du ciel : soleil en sombre, lune en clair. Retenu dans le
    /// profil, comme depuis l'écran Affichage.
    fn sky(&self, compact: bool, colors: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = colors.theme == Theme::Dark;
        let other = if dark { Theme::Light } else { Theme::Dark };
        let turn = cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |state, cx| {
                let mut preferences = state.preferences();
                preferences.theme = other;
                state.set_preferences(preferences, cx);
            });
        });
        let name = if dark {
            "Passer au thème clair"
        } else {
            "Passer au thème sombre"
        };
        Button::new("ciel", "", colors, turn)
            .quiet()
            .spoken(name)
            .before(sky(dark, colors))
            .pinned(!compact)
    }

    fn menu(&self, compact: bool, colors: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let shown = screens::topic_of(self.sections[self.shown].id).map(|topic| topic.id);
        let rank_of = |id: &str| self.sections.iter().position(|section| section.id == id);
        let mut groups = Vec::new();
        for (name, topics) in &screens::TOPICS {
            let mut links = Vec::new();
            for topic in topics.iter() {
                let Some(rank) = topic.sections.first().and_then(|id| rank_of(id)) else {
                    continue;
                };
                let show = cx.listener(move |this, _, window, cx| this.browse(rank, window, cx));
                links.push(
                    Button::new(topic.id, topic.title, colors, show)
                        .link(shown == Some(topic.id))
                        .drawing(topic.drawing)
                        .pinned(!compact),
                );
            }
            groups.push((name, links));
        }
        let brand = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(colored(LOGO, if compact { 1.75 } else { 2.25 }))
            .when(!compact, |el| {
                el.child(
                    div()
                        .text_size(rems(1.25))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(gpui::Text::new_inaccessible(TITLE.into())),
                )
            });
        let menu = div()
            .id("menu")
            .role(Role::TabList)
            .aria_label("Rubriques")
            .flex()
            .flex_none()
            .bg(colors.panel)
            .border_color(colors.line);
        if compact {
            // À la suite, en rangées : le menu défile avec la page.
            let links = groups.into_iter().flat_map(|(_, links)| links);
            return menu
                .flex_wrap()
                .items_center()
                .gap_1()
                .p_2()
                .w_full()
                .border_b_1()
                .child(brand)
                .child(self.sky(compact, colors, cx))
                .children(links);
        }
        let last = groups.len() - 1;
        let groups = groups.into_iter().enumerate().map(|(rank, (name, links))| {
            div()
                .id(*name)
                .role(Role::Group)
                .aria_label(*name)
                .flex()
                .flex_col()
                .gap(rems(0.125))
                // Les réglages, moins fréquents, restent en bas.
                .when(rank == last, |el| el.mt_auto())
                .when(rank != last, |el| {
                    el.child(caption(*name, colors).px_2().pb(rems(0.125)))
                })
                .children(links)
        });
        menu.flex_col()
            .gap_4()
            .px_3()
            .py_4()
            .w(rems(MENU))
            .h_full()
            .border_r_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_2()
                    .child(brand)
                    .child(self.sky(compact, colors, cx)),
            )
            .children(groups)
    }

    /// Écrans de la rubrique affichée, quand elle en a plusieurs.
    fn siblings(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let shown = self.sections[self.shown].id;
        let topic = screens::topic_of(shown).filter(|topic| topic.sections.len() > 1)?;
        let mut tabs = Vec::new();
        for id in topic.sections {
            let Some(rank) = self.sections.iter().position(|section| section.id == *id) else {
                continue;
            };
            let show = cx.listener(move |this, _, window, cx| this.browse(rank, window, cx));
            tabs.push(Button::new(*id, self.sections[rank].title, colors, show).tab(*id == shown));
        }
        Some(
            div()
                .id("onglets")
                .role(Role::TabList)
                .aria_label(topic.title)
                .flex()
                .flex_wrap()
                .gap_1()
                .mb_4()
                .pb_3()
                .border_b_1()
                .border_color(colors.line)
                .children(tabs),
        )
    }

    fn notice(
        &self,
        tallest: Pixels,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let Notice { text, good } = self.state.read(cx).notice()?.clone();
        let (ink, line) = if good {
            (colors.text, colors.accent)
        } else {
            (colors.danger, colors.danger)
        };
        let close = cx.listener(|this, _, _, cx| this.state.update(cx, AppState::dismiss));
        let notice = div()
            .id("message")
            .role(if good { Role::Status } else { Role::Alert })
            .aria_label(text.clone())
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_2()
            .border_color(line)
            .bg(colors.panel)
            .text_color(ink)
            .child(
                // Un long message défile au lieu de couvrir une petite fenêtre.
                paragraph("texte-message", text)
                    .min_w_0()
                    .max_h(tallest)
                    .overflow_y_scroll(),
            )
            .child(
                Button::new("fermer-message", "Fermer", colors, close)
                    .quiet()
                    .pinned(true),
            );
        Some(notice)
    }

    fn echo(&self, compact: bool, colors: Palette, cx: &mut Context<Self>) -> Div {
        let toggle = cx.listener(|this, _, _, cx| {
            this.echo_open = !this.echo_open;
            cx.notify();
        });
        let label = if self.echo_open {
            "Fermer Écho"
        } else {
            "Écho"
        };
        div().flex().flex_col().items_end().gap_2().py_1().pr_3()
            .when(self.echo_open, |el| el.child(
                paragraph("aide-echo", "Tab pour avancer, Maj + Tab pour revenir et Entrée pour choisir. Dans Aujourd’hui, Commencer ouvre le J prioritaire.")
                    .role(Role::Status).max_w(rems(24.)).p_3().rounded_xl().bg(colors.soft)
            ))
            .child(Button::new("echo", label, colors, toggle).drawing(ECHO).quiet().pinned(!compact))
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
        let title = self.sections[self.shown].title;
        let siblings = menu.then(|| self.siblings(colors, cx)).flatten();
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
            .on_action(cx.listener(|_, _: &PageDown, _, cx| {
                scroll_page(1., cx);
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &PageUp, _, cx| {
                scroll_page(-1., cx);
                cx.notify();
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
                this.browse(show.0, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_color(colors.text)
            .text_size(rems(BODY))
            .line_height(relative(1.5))
            .children(self.notice(window.viewport_size().height * 0.3, colors, cx))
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
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .id("page")
                                    .min_h_0()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&scroll)
                                    .when(menu && compact, |el| {
                                        el.child(self.menu(compact, colors, cx))
                                    })
                                    .child(
                                        div()
                                            .id("ecran")
                                            .role(Role::Main)
                                            .aria_label(title)
                                            .track_focus(&self.content)
                                            .p(margin)
                                            .w_full()
                                            .max_w(rems(WIDEST))
                                            .mx_auto()
                                            .child(measure(menu && compact, margin))
                                            .children(siblings)
                                            .child(page)
                                            .when(menu && compact, |el| {
                                                el.child(self.echo(compact, colors, cx))
                                            }),
                                    ),
                            )
                            .when(menu && !compact, |el| {
                                el.child(self.echo(compact, colors, cx))
                            }),
                    ),
            )
    }
}

/// Premier écran d'un profil ouvert, ou celui des profils quand aucun ne l'est.
fn home(sections: &[Section], open: bool) -> usize {
    let profiles = |section: &Section| section.id == screens::profiles::SECTION.id;
    let profiles = sections.iter().position(profiles);
    if open { 0 } else { profiles.unwrap_or(0) }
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
