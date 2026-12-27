//! Dessins de drawing(0..12), docs/maquettes/web/memora/matieres.js @ c0e51dd.
//! Le rendu en couleur utilise le même cache que les dessins de navigation.
use super::*;
use crate::ui::drawing::{Drawing, colored};
use gpui::{FontWeight, ObjectFit, img, linear_color_stop, linear_gradient, relative, rgb, rgba};
macro_rules! designs {
    ($($id:literal => $name:literal),*) => {
        [$(($name, Drawing {
            name: concat!("livre-", $id),
            svg: include_str!(concat!($id, ".svg")),
        })),*]
    };
}
pub const DESIGNS: [(&str, Drawing); 12] = designs!(
    "0" => "Règle et équerre",
    "1" => "Parchemin et plume",
    "2" => "Cabine londonienne",
    "3" => "Erlenmeyer",
    "4" => "Microscope et feuille",
    "5" => "Sablier et carte",
    "6" => "Éventail",
    "7" => "Clavier de piano",
    "8" => "Ordinateur et code",
    "9" => "Palette et pinceau",
    "10" => "Balance de la justice",
    "11" => "Oméga"
);

#[test]
fn books_render_twelve_distinct_illustrations() {
    let mut rendered = Vec::new();
    for (name, drawing) in DESIGNS {
        let pixels = crate::ui::drawing::tests::seen(&drawing, 144, 64);
        assert!(pixels.len() > 900, "{name}");
        assert!(!rendered.contains(&pixels), "{name}");
        rendered.push(pixels);
    }
}

pub fn default_cover(s: &Subject, index: usize) -> Cover {
    let name = s.details.name.to_lowercase();
    let motif = match s.details.icon.as_str() {
        _ if name.contains("espagn") => 6,
        _ if name.contains("anglai") => 2,
        _ if name.contains("math") => 0,
        _ if name.contains("français") => 1,
        _ if name.contains("physique") || name.contains("chimie") => 3,
        _ if name == "svt" => 4,
        _ if name.contains("histoire") || name.contains("géographie") => 5,
        _ if name.contains("musique") => 7,
        _ if name.contains("technologie") => 8,
        _ if name.contains("arts plastiques") => 9,
        _ if name == "emc" => 10,
        _ if name.contains("grec") => 11,
        "mathematics" => 0,
        "french" => 1,
        "languages" => 2,
        "physics-chemistry" => 3,
        "life-earth-science" => 4,
        "history-geography" => 5,
        "music" => 7,
        "computing" | "technology" => 8,
        "arts" => 9,
        "civics" => 10,
        "ancient-languages" => 11,
        _ => index % DESIGNS.len(),
    };
    Cover {
        motif,
        tint: s.details.color,
        photo: None,
    }
}
pub fn binder(s: &Subject, index: usize, d: &Cover) -> Div {
    let tint = paint(d.tint);
    let mut dark = tint;
    dark.l *= 0.42;
    let mut light = tint;
    light.l += (1. - light.l) * 0.16;
    let gradient =
        |angle, a, b| linear_gradient(angle, linear_color_stop(a, 0.), linear_color_stop(b, 1.));
    let layer = |offset: f32, color: gpui::Hsla| {
        div()
            .absolute()
            .left(rems(offset * 0.4))
            .top(rems(offset))
            .size_full()
            .rounded_l_md()
            .rounded_r_xl()
            .bg(color)
    };
    let stud = || {
        div()
            .size(rems(0.44))
            .rounded_full()
            .bg(rgb(0xe8e4f8))
            .shadow_sm()
    };
    let illustration = match &d.photo {
        Some(p) => div().size_full().child(
            img(super::super::sheet_view::image(p))
                .size_full()
                .object_fit(ObjectFit::Cover),
        ),
        None => div()
            .absolute()
            .right(relative(0.05))
            .top(rems(0.38))
            .child(colored(DESIGNS[d.motif].1, 9.)),
    };
    div()
        .relative()
        .w_full()
        .h(rems(12.5))
        .text_color(rgb(0xffffff))
        .child(layer(0.8, dark).shadow_lg())
        .child(layer(0.61, rgb(0xdfdbef).into()))
        .child(layer(0.48, rgb(0x908ca9).into()))
        .child(layer(0.36, rgb(0xd9d4eb).into()))
        .child(layer(0.18, dark))
        .child(
            layer(0., tint)
                .overflow_hidden()
                .bg(gradient(135., light, dark))
                .child(illustration)
                .child(div().absolute().inset_0().bg(gradient(
                    180.,
                    rgba(0x0d062400).into(),
                    rgba(0x0d0624c9).into(),
                )))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(relative(0.11))
                        .border_r_1()
                        .border_color(rgba(0xffffff44))
                        .bg(gradient(
                            90.,
                            rgba(0xffffff33).into(),
                            rgba(0x12063177).into(),
                        ))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_between()
                        .py(rems(2.5))
                        .child(stud())
                        .child(stud()),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(0.17))
                        .top(rems(1.))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("{:02}", index + 1)),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(0.17))
                        .right_2()
                        .bottom(rems(1.2))
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .child(s.details.name.clone()),
                ),
        )
}
