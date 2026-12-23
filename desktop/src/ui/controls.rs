//! Contrôles accessibles au clavier et aux lecteurs d'écran.
use super::palette::{Palette, paint};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle, Global, Pixels, RenderOnce,
    Role, ScrollHandle, SharedString, Size, Stateful, Toggled, Window, canvas, div, point,
    prelude::*, px, rems, svg,
};
use memora::domain::{color::Color, subject::IconId, subject_icon::subject_mark};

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

enum Kind {
    Plain,
    Primary,
    /// Une option d'un groupe, choisie ou non.
    Option(bool),
    /// Une case, cochée ou non.
    Check(bool),
    /// Un écran du menu, affiché ou non.
    Link(bool),
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    in_page: bool,
    spoken: Option<SharedString>,
    swatch: Option<Color>,
    icon: Option<(IconId, Color)>,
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
            spoken: None,
            swatch: None,
            icon: None,
            focus: None,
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

    pub fn check(mut self, checked: bool) -> Self {
        self.kind = Kind::Check(checked);
        self
    }

    /// Nom lu par les lecteurs d'écran, quand le texte affiché ne suffit pas.
    pub fn spoken(mut self, name: impl Into<SharedString>) -> Self {
        self.spoken = Some(name.into());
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
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = self.colors;
        let own = window.use_keyed_state(self.id.clone(), cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        });
        let focus = self.focus.unwrap_or_else(|| own.read(cx).clone());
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
            .flex()
            .items_center()
            .gap_2()
            .max_w_full()
            .px_3()
            // Les quatorze entrées du menu tiennent ainsi dans la plus basse fenêtre où il
            // reste vertical.
            .map(|el| match self.kind {
                Kind::Link(_) => el.py_1(),
                _ => el.py_2(),
            })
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
                Kind::Check(checked) => el.role(Role::CheckBox).aria_toggled(if checked {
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
            .aria_label(self.spoken.unwrap_or_else(|| self.label.clone()))
            .when(filled, |el| el.bg(c.accent).text_color(c.on_accent))
            .hover(|style| style.border_color(c.text))
            .focus(|style| style.border_color(c.focus).shadow(ring(c)))
            .on_click(self.on_click)
            .when_some(self.swatch, |el, color| el.child(swatch(color, c)))
            // Sur son propre fond : la teinte reste lisible sur un bouton choisi.
            .when_some(self.icon, |el, (icon, color)| {
                let ground = div().flex_none().rounded_sm().p(rems(0.1)).bg(c.background);
                el.child(ground.child(subject_icon(&icon, color, c)))
            })
            .when_some(
                match self.kind {
                    Kind::Check(checked) => Some(checked),
                    _ => None,
                },
                |el, checked| el.child(tick(checked, c)),
            )
            .child(div().min_w_0().child(gpui::Text::new_inaccessible(
                format!("{mark}{}", self.label).into(),
            )))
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
        .rounded_sm()
        .border_2()
        .border_color(colors.text)
        .when(checked, |el| {
            el.child(div().size(rems(0.55)).bg(colors.accent))
        })
}

pub fn swatch(color: Color, colors: Palette) -> Div {
    div()
        .flex_none()
        .size(rems(1.))
        .rounded_full()
        .border_1()
        .border_color(colors.text)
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
