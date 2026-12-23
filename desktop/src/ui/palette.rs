//! Couleurs des deux thèmes, blanc lavande et noir violet. Le fond vient du cœur, qui
//! garantit la lisibilité des couleurs de matière dessus. Les autres sont provisoires. Un
//! texte ou un trait porteur de sens peut se poser sur n'importe lequel des quatre fonds
//! (`grounds`) : les tests calculent chaque contraste.
use gpui::{Hsla, rgb};
use memora::domain::{
    color::{Color, background},
    preferences::Theme,
};

/// `C` est la couleur du cœur dans les contrôles de contraste, celle de GPUI à
/// l'affichage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette<C = Hsla> {
    pub background: C,
    /// Cartes et menu.
    pub panel: C,
    /// Boutons, étiquettes et rangées, posés sur une carte.
    pub raised: C,
    /// Survol d'un bouton, et rubrique affichée.
    pub soft: C,
    /// Filet d'une carte : décoratif, il ne porte aucun sens.
    pub line: C,
    /// Contour d'un champ ou d'une option, qui aide à le reconnaître.
    pub border: C,
    pub text: C,
    pub muted: C,
    pub accent: C,
    /// Autre bout du dégradé des boutons principaux.
    pub accent_light: C,
    pub on_accent: C,
    pub focus: C,
    pub danger: C,
    /// La teinte d'une matière en dépend.
    pub theme: Theme,
}

fn shades(theme: Theme) -> Palette<Color> {
    let background = background(theme);
    match theme {
        Theme::Dark => Palette {
            background,
            panel: Color::rgb(0x1b, 0x16, 0x30),
            raised: Color::rgb(0x25, 0x1e, 0x40),
            soft: Color::rgb(0x2e, 0x25, 0x52),
            line: Color::rgb(0x2f, 0x27, 0x4e),
            border: Color::rgb(0x8c, 0x7e, 0xb8),
            text: Color::rgb(0xf3, 0xef, 0xfc),
            muted: Color::rgb(0xb9, 0xae, 0xd6),
            accent: Color::rgb(0xa5, 0x8b, 0xff),
            accent_light: Color::rgb(0xbd, 0xa9, 0xff),
            on_accent: Color::rgb(0x12, 0x0a, 0x26),
            focus: Color::rgb(0x54, 0xe1, 0xef),
            danger: Color::rgb(0xff, 0x9a, 0x9a),
            theme,
        },
        Theme::Light => Palette {
            background,
            panel: Color::rgb(0xff, 0xff, 0xff),
            raised: Color::rgb(0xf0, 0xec, 0xfc),
            soft: Color::rgb(0xe4, 0xdc, 0xfa),
            line: Color::rgb(0xe2, 0xdc, 0xf3),
            border: Color::rgb(0x7a, 0x6d, 0xa2),
            text: Color::rgb(0x1d, 0x15, 0x33),
            muted: Color::rgb(0x5a, 0x4f, 0x7a),
            accent: Color::rgb(0x5b, 0x36, 0xc9),
            accent_light: Color::rgb(0x70, 0x4a, 0xdd),
            on_accent: Color::rgb(0xff, 0xff, 0xff),
            focus: Color::rgb(0x0b, 0x6e, 0x8a),
            danger: Color::rgb(0xb3, 0x26, 0x1e),
            theme,
        },
    }
}

pub fn palette(theme: Theme) -> Palette {
    let shades = shades(theme);
    Palette {
        background: paint(shades.background),
        panel: paint(shades.panel),
        raised: paint(shades.raised),
        soft: paint(shades.soft),
        line: paint(shades.line),
        border: paint(shades.border),
        text: paint(shades.text),
        muted: paint(shades.muted),
        accent: paint(shades.accent),
        accent_light: paint(shades.accent_light),
        on_accent: paint(shades.on_accent),
        focus: paint(shades.focus),
        danger: paint(shades.danger),
        theme,
    }
}

/// Couleur du cœur, telle que GPUI l'affiche.
pub fn paint(color: Color) -> Hsla {
    rgb(u32::from_be_bytes([0, color.red, color.green, color.blue])).into()
}

/// Tout ce sur quoi un texte ou une icône peut être posé.
#[cfg(test)]
pub fn grounds(theme: Theme) -> [Color; 4] {
    let p = shades(theme);
    [p.background, p.panel, p.raised, p.soft]
}

#[cfg(test)]
mod tests {
    use super::*;
    use memora::domain::{color::TEXT_CONTRAST, subject::PALETTE};

    /// Icônes porteuses de sens, contours et focus.
    const SIGN_CONTRAST: f64 = 3.;

    #[test]
    fn subject_icons_stand_out_on_every_ground() {
        for theme in [Theme::Dark, Theme::Light] {
            for color in PALETTE {
                let tint = color.readable_on(theme);
                for ground in grounds(theme) {
                    let contrast = tint.contrast(ground);
                    assert!(contrast >= SIGN_CONTRAST, "{theme:?} {color:?} {contrast}");
                }
            }
        }
    }

    #[test]
    fn both_themes_stay_readable() {
        for theme in [Theme::Dark, Theme::Light] {
            let p = shades(theme);
            for fill in [p.accent, p.accent_light] {
                assert!(p.on_accent.contrast(fill) >= TEXT_CONTRAST, "{theme:?}");
            }
            for ground in grounds(theme) {
                for ink in [p.text, p.muted, p.danger, p.accent] {
                    let contrast = ink.contrast(ground);
                    assert!(
                        contrast >= TEXT_CONTRAST,
                        "{theme:?} {ink} {ground} {contrast}"
                    );
                }
                for line in [p.border, p.focus] {
                    let contrast = line.contrast(ground);
                    assert!(
                        contrast >= SIGN_CONTRAST,
                        "{theme:?} {line} {ground} {contrast}"
                    );
                }
            }
        }
    }

    /// Le pictogramme posé sur un carré de sa propre teinte (`tile`).
    #[test]
    fn a_subject_icon_stands_out_on_its_tile() {
        let mix = |from: u8, to: u8| {
            let share = crate::ui::controls::TILE;
            (f32::from(from) * (1. - share) + f32::from(to) * share).round() as u8
        };
        for theme in [Theme::Dark, Theme::Light] {
            for color in PALETTE {
                let tint = color.readable_on(theme);
                // Jamais posé sur la rubrique affichée ni sur un survol.
                for ground in &grounds(theme)[..3] {
                    let tile = Color::rgb(
                        mix(ground.red, tint.red),
                        mix(ground.green, tint.green),
                        mix(ground.blue, tint.blue),
                    );
                    let contrast = tint.contrast(tile);
                    assert!(contrast >= SIGN_CONTRAST, "{theme:?} {color} {contrast}");
                }
            }
        }
    }

    /// Le focus se voit aussi autour d'un bouton plein, séparé de lui par le fond.
    #[test]
    fn the_focus_ring_is_told_apart_from_what_it_surrounds() {
        for theme in [Theme::Dark, Theme::Light] {
            let p = shades(theme);
            assert!(p.focus.contrast(p.background) >= SIGN_CONTRAST);
            assert!(p.accent.contrast(p.background) >= SIGN_CONTRAST);
        }
    }
}
