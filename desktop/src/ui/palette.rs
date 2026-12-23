//! Couleurs des deux thèmes. Le fond vient du cœur, qui garantit la lisibilité des
//! couleurs de matière dessus. Les autres sont provisoires.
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
    pub panel: C,
    /// Contour des contrôles.
    pub border: C,
    pub text: C,
    pub muted: C,
    pub accent: C,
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
            panel: Color::rgb(0x1a, 0x14, 0x30),
            border: Color::rgb(0x7d, 0x6f, 0xa8),
            text: Color::rgb(0xf3, 0xef, 0xfc),
            muted: Color::rgb(0xb9, 0xae, 0xd6),
            accent: Color::rgb(0xa5, 0x8b, 0xff),
            on_accent: Color::rgb(0x12, 0x0a, 0x26),
            focus: Color::rgb(0x54, 0xe1, 0xef),
            danger: Color::rgb(0xff, 0x9a, 0x9a),
            theme,
        },
        Theme::Light => Palette {
            background,
            panel: Color::rgb(0xff, 0xff, 0xff),
            border: Color::rgb(0x80, 0x73, 0xa8),
            text: Color::rgb(0x1d, 0x15, 0x33),
            muted: Color::rgb(0x5a, 0x4f, 0x7a),
            accent: Color::rgb(0x5b, 0x36, 0xc9),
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
        border: paint(shades.border),
        text: paint(shades.text),
        muted: paint(shades.muted),
        accent: paint(shades.accent),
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

#[cfg(test)]
mod tests {
    use super::*;
    use memora::domain::{color::TEXT_CONTRAST, subject::PALETTE};

    #[test]
    fn subject_icons_stand_out_on_the_window_and_on_panels() {
        for theme in [Theme::Dark, Theme::Light] {
            let p = shades(theme);
            for color in PALETTE {
                let tint = color.readable_on(theme);
                for ground in [p.background, p.panel] {
                    assert!(tint.contrast(ground) >= 3., "{theme:?} {color:?}");
                }
            }
        }
    }

    #[test]
    fn both_themes_stay_readable() {
        for theme in [Theme::Dark, Theme::Light] {
            let p = shades(theme);
            assert!(p.on_accent.contrast(p.accent) >= TEXT_CONTRAST);
            for ground in [p.background, p.panel] {
                for ink in [p.text, p.muted, p.danger] {
                    assert!(ink.contrast(ground) >= TEXT_CONTRAST, "{theme:?} {ink:?}");
                }
                for line in [p.border, p.focus, p.accent] {
                    assert!(line.contrast(ground) >= 3., "{theme:?} {line:?}");
                }
            }
        }
    }
}
