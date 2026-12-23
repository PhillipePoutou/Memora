//! Contrôles accessibles au clavier et aux lecteurs d'écran.
use super::{
    drawing::{Drawing, colored},
    palette::{Palette, paint},
};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle, Global, Hsla, Pixels,
    RenderOnce, Role, ScrollHandle, SharedString, Size, Stateful, Toggled, Window, canvas, div,
    linear_color_stop, linear_gradient, point, prelude::*, px, relative, rems, svg,
};
use memora::domain::{
    color::Color, preferences::Theme, subject::IconId, subject_icon::subject_mark,
};

/// Échelle des textes, en rem. Le courant est `BODY`, posé sur la fenêtre.
pub const TITLE: f32 = 1.7;
pub const SUBTITLE: f32 = 1.0625;
pub const BODY: f32 = 0.9375;
pub const SMALL: f32 = 0.8125;
/// Un nombre à lire en premier : une moyenne, un score.
pub const FIGURE: f32 = 2.25;

const TICK: &str = include_str!("../../../assets/interface/coche.svg");

/// Zone défilante de la page, pour que Tab n'emmène jamais hors de l'écran.
#[derive(Default)]
pub struct PageScroll {
    pub handle: ScrollHandle,
    /// Vrai entre un déplacement au clavier et l'affichage du contrôle atteint.
    pub follow_focus: bool,
    /// Place d'un écran sans défilement, menu et marges exclus.
    pub room: Size<Pixels>,
}

impl Global for PageScroll {}

/// À placer dans un contrôle de la page : le fait défiler à l'écran s'il vient de
/// recevoir le focus au clavier.
pub fn reveal_on_focus(focus: FocusHandle, window: &Window) -> impl IntoElement {
    let focused = focus.is_focused(window);
    let follow = canvas(
        move |bounds, window, cx| {
            if focused && cx.default_global::<PageScroll>().follow_focus {
                reveal(bounds, window, cx);
            }
        },
        |_, _, _, _| {},
    )
    .size_full();
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .when(focused, |el| el.debug_selector(|| "focus".into()))
        .child(follow)
}

pub fn reveal(control: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let page = cx.global_mut::<PageScroll>();
    page.follow_focus = false;
    let (view, offset) = (page.handle.bounds(), page.handle.offset());
    let spare = (view.size.height - control.size.height) / 2.;
    let margin = px(24.).min(spare).max(px(0.));
    let shift = if control.top() < view.top() + margin {
        view.top() + margin - control.top()
    } else if control.bottom() > view.bottom() - margin {
        // Plus haut que la page, un contrôle montre son début plutôt que sa fin.
        let start = view.top() + margin - control.top();
        (view.bottom() - margin - control.bottom()).max(start)
    } else {
        return;
    };
    let lowest = -page.handle.max_offset().y;
    let y = (offset.y + shift).max(lowest).min(px(0.));
    if y != offset.y {
        page.handle.set_offset(point(offset.x, y));
        window.defer(cx, |window, _| window.refresh());
    }
}

/// Donne le clavier à un contrôle et l'amène à l'écran.
pub fn focus_on(control: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus(control, cx);
    cx.default_global::<PageScroll>().follow_focus = true;
}

/// Revient en haut de la page, quand son contenu est remplacé.
pub fn back_to_top(cx: &mut App) {
    let page = cx.default_global::<PageScroll>();
    page.handle.set_offset(Default::default());
}

/// Fait défiler la page de presque une hauteur, vers le bas si `pages` est positif : du
/// texte sans contrôle se lit ainsi sans souris.
pub fn scroll_page(pages: f32, cx: &mut App) {
    let handle = &cx.default_global::<PageScroll>().handle;
    let offset = handle.offset();
    let y = offset.y - handle.bounds().size.height * 0.85 * pages;
    let y = y.max(-handle.max_offset().y).min(px(0.));
    handle.set_offset(point(offset.x, y));
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Primary,
    /// Action répétée sur chaque ligne : le texte seul, sans fond au repos.
    Quiet,
    /// Une option d'un groupe, choisie ou non.
    Option(bool),
    /// Une case, cochée ou non.
    Check(bool),
    /// Une rubrique du menu, affichée ou non.
    Link(bool),
    /// Un écran de la rubrique affichée.
    Tab(bool),
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    in_page: bool,
    disabled: bool,
    spoken: Option<SharedString>,
    swatch: Option<Color>,
    icon: Option<(IconId, Color)>,
    drawing: Option<Drawing>,
    before: Option<Div>,
    /// Remplace le libellé à l'écran : un titre et sa précision.
    lines: Option<(SharedString, SharedString)>,
    focus: Option<FocusHandle>,
    colors: Palette,
    on_click: OnClick,
}

impl Button {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        colors: Palette,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Plain,
            in_page: true,
            disabled: false,
            spoken: None,
            swatch: None,
            icon: None,
            drawing: None,
            before: None,
            lines: None,
            focus: None,
            colors,
            on_click: Box::new(on_click),
        }
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn quiet(mut self) -> Self {
        self.kind = Kind::Quiet;
        self
    }

    pub fn option(mut self, chosen: bool) -> Self {
        self.kind = Kind::Option(chosen);
        self
    }

    pub fn check(mut self, checked: bool) -> Self {
        self.kind = Kind::Check(checked);
        self
    }

    /// Sans effet pour l'instant. Le bouton garde sa place et le clavier, et se dit
    /// indisponible : l'élève au clavier ne le voit pas disparaître sous lui.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Nom lu par les lecteurs d'écran, quand le texte affiché ne suffit pas.
    pub fn spoken(mut self, name: impl Into<SharedString>) -> Self {
        self.spoken = Some(name.into());
        self
    }

    /// Affiche un titre et sa précision, sur toute la largeur. Les lecteurs d'écran gardent
    /// le libellé.
    pub fn lines(
        mut self,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
    ) -> Self {
        self.lines = Some((title.into(), detail.into()));
        self
    }

    /// Pastille de la couleur d'une matière. Elle ne remplace jamais son nom.
    pub fn swatch(mut self, color: Color) -> Self {
        self.swatch = Some(color);
        self
    }

    /// Pictogramme d'une matière, dans sa couleur. Il ne remplace jamais son nom.
    pub fn icon(mut self, icon: IconId, color: Color) -> Self {
        self.icon = Some((icon, color));
        self
    }

    /// Dessin d'une seule teinte, avant le texte ou à sa place.
    pub fn before(mut self, drawn: Div) -> Self {
        self.before = Some(drawn);
        self
    }

    /// Icône Relief d'une rubrique, à côté de son nom.
    pub fn drawing(mut self, drawing: Drawing) -> Self {
        self.drawing = Some(drawing);
        self
    }

    /// Permet à l'écran de donner lui-même le clavier à ce bouton.
    pub fn tracked(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Hors de la zone défilante, donc toujours visible.
    pub fn pinned(mut self, pinned: bool) -> Self {
        self.in_page = !pinned;
        self
    }

    pub fn link(mut self, shown: bool) -> Self {
        self.kind = Kind::Link(shown);
        self
    }

    pub fn tab(mut self, shown: bool) -> Self {
        self.kind = Kind::Tab(shown);
        self
    }
}

/// Fond, contour et encre au repos, puis fond au survol.
fn paints(kind: Kind, c: Palette) -> (gpui::Background, Hsla, Hsla, gpui::Background) {
    let none = gpui::transparent_black();
    let filled = linear_gradient(
        180.,
        linear_color_stop(c.accent_light, 0.),
        linear_color_stop(c.accent, 1.),
    );
    match kind {
        Kind::Primary => (filled, none, c.on_accent, c.accent_light.into()),
        Kind::Option(true) => (
            c.accent.into(),
            c.accent,
            c.on_accent,
            c.accent_light.into(),
        ),
        Kind::Option(false) => (none.into(), c.border, c.text, c.soft.into()),
        Kind::Plain | Kind::Check(_) => (c.raised.into(), c.line, c.text, c.soft.into()),
        Kind::Quiet => (none.into(), none, c.accent, c.raised.into()),
        Kind::Link(true) | Kind::Tab(true) => (c.soft.into(), none, c.text, c.soft.into()),
        Kind::Link(false) | Kind::Tab(false) => (none.into(), none, c.muted, c.raised.into()),
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let kind = self.kind;
        let own = window.use_keyed_state(self.id.clone(), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        });
        let focus = self.focus.unwrap_or_else(|| own.read(cx).clone());
        let (ground, line, ink, hovered) = paints(kind, c);
        let (ground, line, ink) = if self.disabled {
            (gpui::transparent_black().into(), c.line, c.muted)
        } else {
            (ground, line, ink)
        };
        let toggled = |on| if on { Toggled::True } else { Toggled::False };
        let strong = !matches!(
            kind,
            Kind::Plain | Kind::Check(_) | Kind::Option(false) | Kind::Tab(false)
        );
        let wide = self.lines.is_some();
        let text = match self.lines {
            Some((title, detail)) => div()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(gpui::Text::new_inaccessible(title)),
                )
                .when(!detail.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(rems(SMALL))
                            .text_color(c.muted)
                            .child(gpui::Text::new_inaccessible(detail)),
                    )
                }),
            None => div().child(gpui::Text::new_inaccessible(self.label.clone())),
        };
        div()
            .id(self.id)
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap_2()
            .max_w_full()
            .map(|el| match kind {
                Kind::Link(_) => el.gap_3().px_2().py(rems(0.3)),
                Kind::Quiet => el.px_2().py(rems(0.3)),
                _ => el.px_3().py(rems(0.4)),
            })
            .when(wide, |el| el.w_full().py(rems(0.55)))
            .rounded(rems(0.625))
            .border_1()
            .border_color(line)
            .bg(ground)
            .text_color(ink)
            .when(strong, |el| el.font_weight(gpui::FontWeight::MEDIUM))
            .map(|el| match kind {
                Kind::Option(chosen) => el.role(Role::RadioButton).aria_toggled(toggled(chosen)),
                Kind::Check(checked) => el.role(Role::CheckBox).aria_toggled(toggled(checked)),
                Kind::Link(shown) | Kind::Tab(shown) => el.role(Role::Tab).aria_selected(shown),
                Kind::Plain | Kind::Primary | Kind::Quiet => el.role(Role::Button),
            })
            .aria_label(self.spoken.clone().unwrap_or_else(|| self.label.clone()))
            .map(|el| {
                if self.disabled {
                    el.aria_description("Indisponible").cursor_default()
                } else {
                    el.cursor_pointer()
                        .hover(|style| style.bg(hovered))
                        .active(|style| style.opacity(0.8))
                        .on_click(self.on_click)
                }
            })
            .focus(|style| style.border_color(c.focus).shadow(ring(c)))
            // La rubrique affichée se repère aussi sans les couleurs.
            .when(kind == Kind::Link(true), |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(relative(0.22))
                        .h(relative(0.56))
                        .w(rems(0.2))
                        .rounded_full()
                        .bg(c.accent),
                )
            })
            .children(self.drawing.map(|drawing| colored(drawing, 1.5)))
            .children(self.before)
            .when_some(self.swatch, |el, color| el.child(swatch(color, c)))
            // Sur son propre fond : la teinte reste lisible sur un bouton choisi.
            .when_some(self.icon, |el, (icon, color)| {
                let ground = div()
                    .flex_none()
                    .rounded_md()
                    .p(rems(if wide { 0.4 } else { 0.15 }))
                    .bg(c.background);
                el.child(ground.child(subject_icon(&icon, color, c)))
            })
            .when_some(
                match kind {
                    Kind::Check(checked) => Some(checked),
                    _ => None,
                },
                |el, checked| el.child(tick(checked, c)),
            )
            .when(wide || !self.label.is_empty(), |el| {
                el.child(text.min_w_0())
            })
            .map(|el| {
                if self.in_page {
                    el.child(reveal_on_focus(focus, window))
                } else {
                    // Pour les tests : `reveal_on_focus` le fait dans la page.
                    el.when(focus.is_focused(window), |el| {
                        el.debug_selector(|| "focus".into())
                    })
                }
            })
    }
}

/// Case dessinée, sans dépendre des caractères de la police.
fn tick(checked: bool, colors: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(rems(1.1))
        .rounded(rems(0.3))
        .border_1()
        .border_color(if checked {
            colors.accent
        } else {
            colors.border
        })
        .when(checked, |el| {
            el.bg(colors.accent).child(
                svg()
                    .data(TICK.as_bytes())
                    .size(rems(0.8))
                    .text_color(colors.on_accent),
            )
        })
}

pub fn swatch(color: Color, colors: Palette) -> Div {
    div()
        .flex_none()
        .size(rems(0.8))
        .rounded_full()
        .border_1()
        .border_color(colors.muted)
        .bg(paint(color))
}

/// Second trait autour du contour, visible aussi sur un bouton plein.
pub fn ring(colors: Palette) -> Vec<gpui::BoxShadow> {
    let shadow = |color, spread| gpui::BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    };
    vec![shadow(colors.focus, 4.), shadow(colors.background, 2.)]
}

pub fn heading(id: &'static str, level: usize, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(text.clone())
        .font_weight(if level == 1 {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::SEMIBOLD
        })
        .text_size(rems(if level == 1 { TITLE } else { SUBTITLE }))
        .line_height(relative(1.25))
        .min_w_0()
        .placed(&text)
        .child(gpui::Text::new_inaccessible(text))
}

/// Paragraphe lu par les lecteurs d'écran.
pub fn paragraph(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Paragraph)
        .aria_label(text.clone())
        // Dans une rangée, le texte passe à la ligne plutôt que de sortir de la carte.
        .min_w_0()
        .placed(&text)
        .child(gpui::Text::new_inaccessible(text))
}

/// Retient, dans les tests, où chaque texte est posé. Sans effet dans l'application.
pub trait Placed: Sized {
    fn placed(self, text: &str) -> Self;
}

impl<E: ParentElement + Styled> Placed for E {
    #[cfg(not(test))]
    fn placed(self, _: &str) -> Self {
        self
    }

    #[cfg(test)]
    fn placed(self, text: &str) -> Self {
        let text = text.to_owned();
        let note = move |bounds, _: &mut Window, _: &mut App| {
            PLACES.with_borrow_mut(|places| places.push((text, bounds)));
        };
        let note = canvas(note, |_, _, _, _| {});
        self.relative().child(note.absolute().size_full())
    }
}

#[cfg(test)]
thread_local! {
    pub static PLACES: std::cell::RefCell<Vec<(String, Bounds<Pixels>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Options exclusives sous un même intitulé.
pub fn options(
    id: &'static str,
    label: &'static str,
    colors: Palette,
    options: impl IntoIterator<Item = Button>,
) -> AnyElement {
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(rems(0.375))
        .child(caption(label, colors))
        .child(div().flex().flex_wrap().gap_2().children(options))
        .into_any_element()
}

/// Intitulé d'un groupe ou d'un champ, déjà porté par lui pour les lecteurs d'écran.
pub fn caption(text: impl Into<SharedString>, colors: Palette) -> Div {
    div()
        .text_size(rems(SMALL))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(colors.muted)
        .child(gpui::Text::new_inaccessible(text.into()))
}

/// Carte : un sujet, ses textes et ses actions.
pub fn panel(colors: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_5()
        .rounded(rems(1.))
        .border_1()
        .border_color(colors.line)
        .bg(colors.panel)
        .when(colors.theme == Theme::Light, |el| {
            el.shadow(vec![gpui::BoxShadow {
                color: colors.text.opacity(0.06),
                offset: point(px(0.), px(2.)),
                blur_radius: px(8.),
                spread_radius: px(0.),
                inset: false,
            }])
        })
}

/// Petite étiquette, comme l'étape d'un J. Son texte est redit par ce qu'elle accompagne.
pub fn tag(text: impl Into<SharedString>, ink: Hsla, colors: Palette) -> Div {
    div()
        .flex_none()
        .px(rems(0.5))
        .py(rems(0.1))
        .rounded_full()
        .bg(colors.raised)
        .text_color(ink)
        .text_size(rems(SMALL))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(gpui::Text::new_inaccessible(text.into()))
}

/// Pictogramme d'une matière posé sur un carré arrondi de sa teinte.
pub fn tile(drawn: impl IntoElement, icon: &IconId, color: Color, colors: Palette) -> Div {
    let tint = paint(subject_mark(icon, color, colors.theme).tint);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(rems(2.))
        .rounded(rems(0.6))
        .bg(tint.opacity(TILE))
        .child(drawn)
}

/// Part de la teinte dans le fond de ce carré.
pub const TILE: f32 = 0.12;

/// Pictogramme d'une matière, de 16 px au zoom normal, le même sur tous les écrans.
pub fn subject_icon(icon: &IconId, color: Color, colors: Palette) -> Div {
    let mark = subject_mark(icon, color, colors.theme);
    let id = mark.icon.id;
    let drawing = svg().data(mark.icon.svg.as_bytes()).size_full();
    div()
        .flex_none()
        .size(rems(1.))
        .debug_selector(move || format!("icone-{id}"))
        .child(drawing.text_color(paint(mark.tint)))
}

/// Le même, annoncé aux lecteurs d'écran là où aucun contrôle ne le porte.
pub fn named_icon(
    id: impl Into<ElementId>,
    icon: &IconId,
    color: Color,
    colors: Palette,
) -> Stateful<Div> {
    let alt = subject_mark(icon, color, colors.theme).icon.alt;
    div()
        .id(id)
        .flex_none()
        .role(Role::Image)
        .aria_label(alt)
        .child(subject_icon(icon, color, colors))
}
