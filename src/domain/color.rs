//! Couleur choisie par l'élève, et ses variantes lisibles dans les deux thèmes.
use super::{preferences::Theme, profile::Invalid};
use std::{fmt, str::FromStr};

/// Couleur opaque, enregistrée et affichée en `#RRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

/// Coordonnées de la roue chromatique : teinte en degrés (0 à 360), saturation
/// et luminosité en pourcentage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub hue: f64,
    pub saturation: f64,
    pub brightness: f64,
}

/// Contraste minimal d'un texte courant (WCAG 2.1, niveau AA).
pub const TEXT_CONTRAST: f64 = 4.5;

const BLACK: Color = Color::rgb(0, 0, 0);
const WHITE: Color = Color::rgb(255, 255, 255);

/// Fonds des deux thèmes, blanc lavande et noir violet. Valeurs provisoires : la
/// charte de l'interface les fixera.
pub fn background(theme: Theme) -> Color {
    match theme {
        Theme::Light => Color::rgb(0xF7, 0xF5, 0xFF),
        Theme::Dark => Color::rgb(0x12, 0x0F, 0x1F),
    }
}

impl Color {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    pub fn from_hsv(hsv: Hsv) -> Result<Self, Invalid> {
        let Hsv {
            hue,
            saturation,
            brightness,
        } = hsv;
        let percent = 0.0..=100.0;
        if !(0.0..=360.0).contains(&hue)
            || !percent.contains(&saturation)
            || !percent.contains(&brightness)
        {
            return Err(Invalid::Color);
        }
        let value = brightness / 100.0;
        let chroma = value * saturation / 100.0;
        let channel = |offset: f64| {
            let k = (offset + hue / 60.0) % 6.0;
            let level = value - chroma * k.min(4.0 - k).clamp(0.0, 1.0);
            (level * 255.0).round() as u8
        };
        Ok(Self::rgb(channel(5.0), channel(3.0), channel(1.0)))
    }

    /// Position sur la roue. Un gris a une teinte nulle.
    pub fn to_hsv(self) -> Hsv {
        let [r, g, b] = [self.red, self.green, self.blue].map(f64::from);
        let max = r.max(g).max(b);
        let chroma = max - r.min(g).min(b);
        let sector = if chroma == 0.0 {
            0.0
        } else if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        Hsv {
            hue: sector * 60.0,
            saturation: if max == 0.0 {
                0.0
            } else {
                chroma / max * 100.0
            },
            brightness: max / 255.0 * 100.0,
        }
    }

    /// Rapport de contraste WCAG, de 1 à 21.
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Noir ou blanc, pour écrire sur un aplat de cette couleur.
    pub fn text_on(self) -> Self {
        if self.contrast(BLACK) >= self.contrast(WHITE) {
            BLACK
        } else {
            WHITE
        }
    }

    /// La couleur elle-même si elle se lit sur le fond du thème, sinon la nuance
    /// la plus proche, assombrie ou éclaircie, qui s'y lit. Le choix enregistré
    /// ne change pas.
    pub fn readable_on(self, theme: Theme) -> Self {
        let background = background(theme);
        let towards = background.text_on();
        (0..=100)
            .map(|percent| self.mix(towards, percent))
            .find(|shade| shade.contrast(background) >= TEXT_CONTRAST)
            .unwrap_or(towards)
    }

    fn mix(self, other: Self, percent: u16) -> Self {
        let mix = |from: u8, to: u8| {
            ((u16::from(from) * (100 - percent) + u16::from(to) * percent + 50) / 100) as u8
        };
        Self::rgb(
            mix(self.red, other.red),
            mix(self.green, other.green),
            mix(self.blue, other.blue),
        )
    }

    fn luminance(self) -> f64 {
        let linear = |channel: u8| {
            let c = f64::from(channel) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }
}

/// Saisie HEX : six chiffres, avec ou sans `#`.
impl FromStr for Color {
    type Err = Invalid;
    fn from_str(input: &str) -> Result<Self, Invalid> {
        let input = input.trim();
        let digits = input.strip_prefix('#').unwrap_or(input);
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Invalid::Color);
        }
        let value = u32::from_str_radix(digits, 16).map_err(|_| Invalid::Color)?;
        let [_, red, green, blue] = value.to_be_bytes();
        Ok(Self::rgb(red, green, blue))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 18 niveaux par canal, extrêmes compris.
    fn samples() -> impl Iterator<Item = Color> {
        let levels = || (0..=255).step_by(15);
        levels()
            .flat_map(move |r| levels().flat_map(move |g| levels().map(move |b| (r, g, b))))
            .map(|(r, g, b)| Color::rgb(r, g, b))
    }

    #[test]
    fn hex_accepts_only_six_digits() {
        for input in ["#4338CA", "4338ca", " #4338Ca "] {
            assert_eq!(input.parse::<Color>().unwrap().to_string(), "#4338CA");
        }
        for input in [
            "",
            "#",
            "#FFF",
            "#4338C",
            "#4338CAFF",
            "#GG0000",
            "+12345",
            "##123456",
            "#é1234",
            "rouge",
        ] {
            assert_eq!(input.parse::<Color>(), Err(Invalid::Color), "{input}");
        }
    }

    #[test]
    fn wheel_and_hex_describe_the_same_color() {
        let hsv = |hue, saturation, brightness| {
            Color::from_hsv(Hsv {
                hue,
                saturation,
                brightness,
            })
            .map(|c| c.to_string())
        };
        assert_eq!(hsv(0.0, 100.0, 100.0).unwrap(), "#FF0000");
        assert_eq!(hsv(360.0, 100.0, 100.0).unwrap(), "#FF0000");
        assert_eq!(hsv(120.0, 100.0, 50.0).unwrap(), "#008000");
        assert_eq!(hsv(240.0, 50.0, 100.0).unwrap(), "#8080FF");
        assert_eq!(hsv(200.0, 0.0, 100.0).unwrap(), "#FFFFFF");
        assert_eq!(hsv(200.0, 80.0, 0.0).unwrap(), "#000000");
        for color in samples() {
            assert_eq!(Color::from_hsv(color.to_hsv()), Ok(color));
        }
        for (h, s, v) in [
            (-1.0, 0.0, 0.0),
            (361.0, 0.0, 0.0),
            (0.0, 101.0, 0.0),
            (0.0, 0.0, -0.1),
            (f64::NAN, 0.0, 0.0),
            (0.0, f64::INFINITY, 0.0),
        ] {
            assert_eq!(hsv(h, s, v), Err(Invalid::Color));
        }
    }

    #[test]
    fn every_color_stays_readable_in_both_themes() {
        assert!((BLACK.contrast(WHITE) - 21.0).abs() < 1e-9);
        for color in samples() {
            assert!(color.contrast(color.text_on()) >= TEXT_CONTRAST, "{color}");
            for theme in [Theme::Light, Theme::Dark] {
                let shade = color.readable_on(theme);
                assert!(
                    shade.contrast(background(theme)) >= TEXT_CONTRAST,
                    "{color}"
                );
                if color.contrast(background(theme)) >= TEXT_CONTRAST {
                    assert_eq!(shade, color);
                }
            }
        }
    }
}
