//! Dessins en couleur : icônes Relief des rubriques et logo. Chacun est calculé à la taille
//! exacte de l'écran, pour rester net à 16 px comme au zoom de 200 %. Les pictogrammes de
//! matières, d'une seule teinte, sont dans `controls`, et la mascotte dans `mascot`.
use super::palette::Palette;
use gpui::{
    App, DevicePixels, Div, Global, IntoElement, Rems, RenderImage, RenderOnce, SvgSize, Window,
    div, img, prelude::*, px, rems, size, svg,
};
use std::{collections::HashMap, sync::Arc};

/// Un dessin de `assets`, repéré par son nom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawing {
    pub name: &'static str,
    pub svg: &'static str,
}

macro_rules! relief {
    ($($name:ident = $file:literal),* $(,)?) => {
        // Agenda et Écho attendent leur écran.
        $(#[cfg_attr(not(test), allow(dead_code))]
        pub const $name: Drawing = Drawing {
            name: $file,
            svg: include_str!(concat!("../../../assets/navigation/", $file, ".svg")),
        };)*
        /// Les douze rubriques du produit, même celles qui n'ont pas encore d'écran.
        #[cfg(test)]
        pub const RELIEF: [Drawing; 12] = [$($name),*];
    };
}

relief! {
    TODAY = "aujourdhui",
    PLANNING = "planning",
    TIMETABLE = "emploi-du-temps",
    AGENDA = "agenda",
    COURSES = "mes-cours",
    EXAMS = "evaluations",
    CARDS = "flashcards",
    SHEETS = "fiches-memo",
    STATISTICS = "statistiques",
    ARCHIVES = "j-finis",
    ECHO = "echo",
    SETTINGS = "reglages",
}

pub const LOGO: Drawing = Drawing {
    name: "logo",
    svg: include_str!("../../../assets/logos/echo/indigo.svg"),
};

const SUN: &str = include_str!("../../../assets/interface/soleil.svg");
const MOON: &str = include_str!("../../../assets/interface/lune.svg");

/// Images déjà calculées, par dessin et par côté en pixels de l'écran.
#[derive(Default)]
struct Drawn(HashMap<(&'static str, i32), Arc<RenderImage>>);

impl Global for Drawn {}

/// Un zoom ou un changement d'écran donne d'autres tailles : on n'en garde pas sans fin.
const MOST: usize = 200;

#[derive(IntoElement)]
pub struct Colored {
    drawing: Drawing,
    side: Rems,
}

/// Le dessin, dans un carré de ce côté. Il accompagne toujours un texte : rien n'est dit aux
/// lecteurs d'écran. La mascotte, elle, porte sa description.
pub fn colored(drawing: Drawing, side: f32) -> Colored {
    Colored {
        drawing,
        side: rems(side),
    }
}

impl RenderOnce for Colored {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let side = self.side.to_pixels(window.rem_size());
        let device = DevicePixels((side * window.scale_factor() / px(1.)).ceil().max(1.) as i32);
        let name = self.drawing.name;
        let key = (name, device.0);
        let known = cx.default_global::<Drawn>().0.get(&key).cloned();
        let image = known.or_else(|| {
            let renderer = cx.svg_renderer();
            let parsed = renderer.parse_svg(self.drawing.svg.as_bytes()).ok()?;
            let exact = SvgSize::ExactSize(size(device, device));
            let image = renderer.render_parsed(&parsed, exact).ok()?;
            let drawn = &mut cx.default_global::<Drawn>().0;
            if drawn.len() >= MOST {
                drawn.clear();
            }
            drawn.insert(key, image.clone());
            Some(image)
        });
        div()
            .flex_none()
            .size(side)
            .debug_selector(move || format!("dessin-{name}"))
            .children(image.map(|image| img(image).size_full()))
    }
}

/// Soleil vers le thème clair, lune vers le sombre.
pub fn sky(sun: bool, colors: Palette) -> Div {
    let drawing = if sun { SUN } else { MOON };
    div().flex_none().size(rems(1.25)).child(
        svg()
            .data(drawing.as_bytes())
            .size_full()
            .text_color(colors.text),
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::ui::palette::grounds;
    use gpui::SvgRenderer;
    use memora::domain::{color::Color, preferences::Theme};

    /// Pixels du dessin à cette taille, bleu, vert, rouge et opacité.
    fn drawn(drawing: &Drawing, side: i32) -> Vec<[u8; 4]> {
        let renderer = SvgRenderer::new(Arc::new(()));
        let parsed = renderer.parse_svg(drawing.svg.as_bytes()).unwrap();
        let exact = SvgSize::ExactSize(size(side.into(), side.into()));
        let image = renderer.render_parsed(&parsed, exact).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), (side * side * 4) as usize);
        bytes.as_chunks::<4>().0.to_vec()
    }

    /// Couleurs des pixels d'une opacité supérieure à `alpha`.
    pub fn seen(drawing: &Drawing, side: i32, alpha: u8) -> Vec<Color> {
        let pixels = drawn(drawing, side).into_iter().filter(|p| p[3] > alpha);
        pixels.map(|p| Color::rgb(p[2], p[1], p[0])).collect()
    }

    pub fn alpha(drawing: &Drawing, side: i32) -> Vec<u8> {
        drawn(drawing, side).iter().map(|p| p[3]).collect()
    }

    fn pixels(drawing: &Drawing, side: i32) -> Vec<Color> {
        seen(drawing, side, 250)
    }

    /// La silhouette se détache de chaque fond : l'essentiel de sa surface garde 3:1. Le
    /// reste est le détail clair posé dessus, qui doit lui aussi exister en petit.
    #[test]
    fn relief_icons_stand_out_in_both_themes_at_every_size() {
        for drawing in RELIEF {
            for side in [16, 20, 24, 32, 48] {
                let all = pixels(&drawing, side);
                let area = all.len() as f32 / (side * side) as f32;
                assert!(
                    (0.3..0.95).contains(&area),
                    "{} {side}: {area}",
                    drawing.name
                );
                for theme in [Theme::Dark, Theme::Light] {
                    for ground in grounds(theme) {
                        let clear = all.iter().filter(|p| p.contrast(ground) >= 3.).count();
                        let share = clear as f32 / all.len() as f32;
                        assert!(share >= 0.6, "{} {side} {theme:?}: {share}", drawing.name);
                    }
                }
                let light = all.iter().filter(|p| p.contrast(Color::rgb(0, 0, 0)) > 10.);
                assert!(light.count() > 3, "{} {side}: détail perdu", drawing.name);
            }
        }
    }

    #[test]
    fn each_topic_has_its_own_file_and_nothing_foreign() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/navigation");
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".svg"))
            .collect();
        files.sort();
        let mut names = RELIEF.map(|drawing| format!("{}.svg", drawing.name));
        names.sort();
        assert_eq!(files, names);
        for (rank, drawing) in RELIEF.iter().enumerate() {
            for foreign in ["<text", "<image", "href", "<style", "<script"] {
                assert!(!drawing.svg.contains(foreign), "{} {foreign}", drawing.name);
            }
            let same = |other: &Drawing| pixels(other, 24) == pixels(drawing, 24);
            assert!(!RELIEF[..rank].iter().any(same), "{}", drawing.name);
        }
    }

    #[test]
    fn the_logo_and_its_single_color_variants_are_drawn_when_small() {
        let plain = |svg| Drawing { name: "", svg };
        let solid = include_str!("../../../assets/logos/echo/monochrome-plein.svg");
        let line = include_str!("../../../assets/logos/echo/monochrome-trait.svg");
        for side in [16, 24, 32] {
            assert!(!pixels(&LOGO, side).is_empty());
            let area = |svg| seen(&plain(svg), side, 128).len() as f32 / (side * side) as f32;
            assert!(area(solid) > area(line) && area(line) > 0.1, "{side}");
        }
        for svg in [solid, line] {
            assert!(svg.contains("currentColor") && !svg.contains("url(#echo"));
        }
    }
}
