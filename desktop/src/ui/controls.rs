//! Contrôles accessibles au clavier et aux lecteurs d'écran.
use super::palette::Palette;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle, Global, Pixels, RenderOnce,
    Role, ScrollHandle, SharedString, Size, Stateful, Toggled, Window, canvas, div, point,
    prelude::*, px, rems,
};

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

fn reveal(control: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let page = cx.global_mut::<PageScroll>();
    page.follow_focus = false;
    let (view, offset) = (page.handle.bounds(), page.handle.offset());
    let margin = px(24.);
    let shift = if control.top() < view.top() + margin {
        view.top() + margin - control.top()
    } else if control.bottom() > view.bottom() - margin {
        view.bottom() - margin - control.bottom()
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

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

enum Kind {
    Plain,
    Primary,
    /// Une option d'un groupe, choisie ou non.
    Option(bool),
    /// Un écran du menu, affiché ou non.
    Link(bool),
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    in_page: bool,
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
            colors,
            on_click: Box::new(on_click),
        }
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn option(mut self, chosen: bool) -> Self {
        self.kind = Kind::Option(chosen);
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
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let focus = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let filled = matches!(
            self.kind,
            Kind::Primary | Kind::Option(true) | Kind::Link(true)
        );
        let mark = match self.kind {
            Kind::Option(true) => "● ",
            Kind::Option(false) => "○ ",
            _ => "",
        };
        div()
            .id(self.id)
            .track_focus(&focus)
            .relative()
            .max_w_full()
            .px_3()
            .py_2()
            .rounded_lg()
            .border_2()
            .border_color(if filled { c.accent } else { c.border })
            .cursor_pointer()
            .map(|el| match self.kind {
                Kind::Option(chosen) => el.role(Role::RadioButton).aria_toggled(if chosen {
                    Toggled::True
                } else {
                    Toggled::False
                }),
                Kind::Link(shown) => el
                    .role(Role::Tab)
                    .aria_selected(shown)
                    .when(!shown, |el| el.border_color(gpui::transparent_black())),
                Kind::Plain | Kind::Primary => el.role(Role::Button),
            })
            .aria_label(self.label.clone())
            .when(filled, |el| el.bg(c.accent).text_color(c.on_accent))
            .hover(|style| style.border_color(c.text))
            .focus(|style| style.border_color(c.focus).shadow(ring(c)))
            .on_click(self.on_click)
            .child(div().min_w_0().child(gpui::Text::new_inaccessible(
                format!("{mark}{}", self.label).into(),
            )))
            .when(self.in_page, |el| el.child(reveal_on_focus(focus, window)))
    }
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
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_size(rems(if level == 1 { 1.6 } else { 1.15 }))
        .child(gpui::Text::new_inaccessible(text))
}

/// Paragraphe lu par les lecteurs d'écran.
pub fn paragraph(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Paragraph)
        .aria_label(text.clone())
        .child(gpui::Text::new_inaccessible(text))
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
        .gap_1()
        .child(
            div()
                .text_color(colors.muted)
                .child(gpui::Text::new_inaccessible(label.into())),
        )
        .child(div().flex().flex_wrap().gap_2().children(options))
        .into_any_element()
}

pub fn panel(colors: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .p_5()
        .rounded_xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.panel)
}
