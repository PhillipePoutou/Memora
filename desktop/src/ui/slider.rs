//! Curseur de 0 à 100 %, au clavier comme à la souris. Il ne vaut rien tant que l'élève
//! n'y a pas touché.
use super::{
    controls::{reveal_on_focus, ring},
    palette::{Palette, palette},
};
use gpui::{
    AccessibleAction, App, Bounds, Context, FocusHandle, Focusable, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Role, SharedString, Window, actions, canvas, div,
    prelude::*, px, relative, rems,
};
use memora::domain::preferences::Theme;

actions!(slider, [Less, More, MuchLess, MuchMore, Lowest, Highest]);

const STEP: i16 = 1;
const LEAP: i16 = 10;
/// Diamètre du bouton, en rem.
const THUMB: f32 = 1.5;

pub fn key_bindings() -> [KeyBinding; 10] {
    let context = Some("Slider");
    [
        KeyBinding::new("left", Less, context),
        KeyBinding::new("down", Less, context),
        KeyBinding::new("right", More, context),
        KeyBinding::new("up", More, context),
        KeyBinding::new("shift-left", MuchLess, context),
        KeyBinding::new("pagedown", MuchLess, context),
        KeyBinding::new("shift-right", MuchMore, context),
        KeyBinding::new("pageup", MuchMore, context),
        KeyBinding::new("home", Lowest, context),
        KeyBinding::new("end", Highest, context),
    ]
}

pub struct Slider {
    focus: FocusHandle,
    label: SharedString,
    colors: Palette,
    percent: Option<u8>,
    /// Course du bouton, relevée à l'affichage.
    track: Option<Bounds<Pixels>>,
    dragging: bool,
}

impl Slider {
    pub fn new(label: &'static str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            label: label.into(),
            colors: palette(Theme::default()),
            percent: None,
            track: None,
            dragging: false,
        }
    }

    /// Absent tant que rien n'a été choisi.
    pub fn percent(&self) -> Option<u8> {
        self.percent
    }

    pub fn set_colors(&mut self, colors: Palette, cx: &mut Context<Self>) {
        if self.colors != colors {
            self.colors = colors;
            cx.notify();
        }
    }

    fn set(&mut self, percent: i16, cx: &mut Context<Self>) {
        self.percent = u8::try_from(percent.clamp(0, 100)).ok();
        cx.notify();
    }

    fn shift(&mut self, by: i16, cx: &mut Context<Self>) {
        self.set(i16::from(self.percent.unwrap_or(0)) + by, cx);
    }

    fn follow(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(track) = self.track.filter(|track| track.size.width > px(0.)) {
            let share = (x - track.left()) / track.size.width;
            self.set((share.clamp(0., 1.) * 100.).round() as i16, cx);
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.dragging = true;
        self.follow(event.position.x, cx);
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // Le bouton a pu être relâché hors de la fenêtre.
        self.dragging &= event.pressed_button == Some(MouseButton::Left);
        if self.dragging {
            self.follow(event.position.x, cx);
        }
    }
}

impl Focusable for Slider {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Slider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        let share = f32::from(self.percent.unwrap_or(0)) / 100.;
        let shown = match self.percent {
            Some(percent) => format!("{percent}\u{a0}%"),
            None => "Pas encore choisi".into(),
        };
        let slider = cx.entity();
        // Suivi dans toute la fenêtre : le pointeur quitte vite une barre fine.
        let follow = canvas(
            {
                let slider = slider.clone();
                move |bounds, _, cx| slider.update(cx, |slider, _| slider.track = Some(bounds))
            },
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() && slider.read(cx).dragging {
                        slider.update(cx, |slider, cx| slider.mouse_move(event, cx));
                    }
                });
            },
        );
        let adjust = |by| {
            let slider = cx.entity();
            move |_: Option<&_>, _: &mut Window, cx: &mut App| {
                slider.update(cx, |slider, cx| slider.shift(by, cx));
            }
        };
        let line = || {
            div()
                .absolute()
                .left_0()
                .top(relative(0.5))
                .mt(px(-2.))
                .h(px(4.))
                .rounded_full()
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .child(
                div()
                    .text_size(rems(1.6))
                    .child(gpui::Text::new_inaccessible(shown.clone().into())),
            )
            .child(
                div()
                    .id("curseur")
                    .role(Role::Slider)
                    .aria_label(self.label.clone())
                    .aria_value(shown)
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(100.)
                    .aria_numeric_value_step(STEP.into())
                    .when_some(self.percent, |el, p| el.aria_numeric_value(p.into()))
                    .on_a11y_action(AccessibleAction::Increment, adjust(STEP))
                    .on_a11y_action(AccessibleAction::Decrement, adjust(-STEP))
                    .key_context("Slider")
                    .track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &Less, _, cx| this.shift(-STEP, cx)))
                    .on_action(cx.listener(|this, _: &More, _, cx| this.shift(STEP, cx)))
                    .on_action(cx.listener(|this, _: &MuchLess, _, cx| this.shift(-LEAP, cx)))
                    .on_action(cx.listener(|this, _: &MuchMore, _, cx| this.shift(LEAP, cx)))
                    .on_action(cx.listener(|this, _: &Lowest, _, cx| this.set(0, cx)))
                    .on_action(cx.listener(|this, _: &Highest, _, cx| this.set(100, cx)))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .cursor_pointer()
                    .relative()
                    .w_full()
                    .h(rems(2.75))
                    .min_h(px(44.))
                    .rounded_lg()
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .focus(|style| style.border_color(c.focus).shadow(ring(c)))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(rems(THUMB / 2.))
                            .right(rems(THUMB / 2.))
                            .child(follow.absolute().size_full())
                            .child(line().w_full().bg(c.border))
                            .child(line().w(relative(share)).bg(c.accent))
                            .child(
                                div()
                                    .absolute()
                                    .left(relative(share))
                                    .top(relative(0.5))
                                    .ml(rems(-THUMB / 2.))
                                    .mt(rems(-THUMB / 2.))
                                    .size(rems(THUMB))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(c.accent)
                                    .bg(gpui::white()),
                            ),
                    )
                    .child(reveal_on_focus(self.focus.clone(), window)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, point};

    #[gpui::test]
    fn the_keyboard_and_the_mouse_reach_every_percent(cx: &mut TestAppContext) {
        cx.update(|cx| cx.bind_keys(key_bindings()));
        let (slider, cx) = cx.add_window_view(|_, cx| Slider::new("Score", cx));
        let value = |cx: &gpui::VisualTestContext| slider.read_with(cx, |s, _| s.percent());
        slider.update_in(cx, |slider, window, cx| slider.focus.focus(window, cx));
        assert_eq!(value(cx), None);
        for (keys, expected) in [
            ("left", 0),
            ("right right", 2),
            ("shift-right pageup", 22),
            ("down", 21),
            ("pagedown shift-left", 1),
            ("shift-left", 0),
            ("end", 100),
            ("up pageup", 100),
            ("home", 0),
        ] {
            cx.simulate_keystrokes(keys);
            assert_eq!(value(cx), Some(expected), "{keys}");
        }

        cx.run_until_parked();
        let track = slider.read_with(cx, |s, _| s.track.unwrap());
        let at = |share: f32| point(track.left() + track.size.width * share, track.center().y);
        cx.simulate_mouse_down(at(0.6), MouseButton::Left, Modifiers::default());
        assert_eq!(value(cx), Some(60));
        // Glisser au-delà du bout, et loin sous la barre.
        let below = at(1.) + point(px(500.), px(200.));
        cx.simulate_mouse_move(below, MouseButton::Left, Modifiers::default());
        assert_eq!(value(cx), Some(100));
        cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(0.2), None, Modifiers::default());
        assert_eq!(value(cx), Some(100));
    }
}
