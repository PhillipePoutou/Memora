//! Couleurs des deux thèmes, provisoires tant que la maquette n'est pas arrêtée.
use gpui::{Hsla, rgb};
use memora::domain::preferences::Theme;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Hsla,
    pub panel: Hsla,
    /// Contour des contrôles.
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub focus: Hsla,
    pub danger: Hsla,
}

pub fn palette(theme: Theme) -> Palette {
    let [
        background,
        panel,
        border,
        text,
        muted,
        accent,
        on_accent,
        focus,
        danger,
    ] = match theme {
        Theme::Dark => [
            0x0f0b1a, 0x1a1430, 0x7d6fa8, 0xf3effc, 0xb9aed6, 0xa58bff, 0x120a26, 0x54e1ef,
            0xff9a9a,
        ],
        Theme::Light => [
            0xf7f4ff, 0xffffff, 0x8073a8, 0x1d1533, 0x5a4f7a, 0x5b36c9, 0xffffff, 0x0b6e8a,
            0xb3261e,
        ],
    }
    .map(|color| rgb(color).into());
    Palette {
        background,
        panel,
        border,
        text,
        muted,
        accent,
        on_accent,
        focus,
        danger,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Rgba;

    /// Rapport de contraste WCAG.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let light = |color: Hsla| {
            let Rgba { r, g, b, .. } = color.into();
            let [r, g, b] = [r, g, b].map(|c| {
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn both_themes_stay_readable() {
        for theme in [Theme::Dark, Theme::Light] {
            let p = palette(theme);
            assert!(contrast(p.on_accent, p.accent) >= 4.5, "{theme:?}");
            for ground in [p.background, p.panel] {
                for ink in [p.text, p.muted, p.danger] {
                    assert!(contrast(ink, ground) >= 4.5, "{theme:?} {ink:?}");
                }
                for line in [p.border, p.focus, p.accent] {
                    assert!(contrast(line, ground) >= 3., "{theme:?} {line:?}");
                }
            }
        }
    }
}
