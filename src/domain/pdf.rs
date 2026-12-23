//! Petit PDF A4 : du texte, des lignes pour écrire et des cases à cocher.
//!
//! Polices standard du format (Helvetica et Symbol), donc aucune à joindre. Rien n'est
//! compressé : ce que contient le fichier se vérifie en le lisant. Ni auteur, ni date,
//! ni nom d'outil dans ses métadonnées.
use super::profile::Invalid;
use std::fmt::Write as _;
use unicode_normalization::UnicodeNormalization;

const MM: f32 = 72.0 / 25.4;
/// 210 sur 297 mm.
const WIDTH: f32 = 210.0 * MM;
const HEIGHT: f32 = 297.0 * MM;
const MARGIN: f32 = 18.0 * MM;
/// Bas de la zone écrite, au-dessus du pied de page.
const BOTTOM: f32 = HEIGHT - 22.0 * MM;
/// Entre deux lignes à remplir à la main.
const RULE: f32 = 8.0 * MM;
const BOX: f32 = 3.5 * MM;
const LEADING: f32 = 1.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Font {
    Regular,
    Bold,
    Symbol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shift {
    None,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Glyph {
    font: Font,
    code: u8,
    /// En millièmes du corps.
    width: u16,
    shift: Shift,
}

impl Glyph {
    fn scale(self) -> f32 {
        if self.shift == Shift::None { 1.0 } else { 0.65 }
    }
}

/// Chasses de 0x20 à 0x7E.
const ASCII: [[u16; 95]; 2] = [
    [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
        500, 334, 260, 334, 584,
    ],
    [
        278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722,
        722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611,
        611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556,
        500, 389, 280, 389, 584,
    ],
];
/// Chasses de 0xA0 à 0xFF.
const LATIN: [[u16; 96]; 2] = [
    [
        278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 584,
        333, 333, 333, 556, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611, 667, 667, 667, 667,
        667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778, 778,
        778, 584, 778, 722, 722, 722, 722, 667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 500,
        556, 556, 556, 556, 278, 278, 278, 278, 556, 556, 556, 556, 556, 556, 556, 584, 611, 556,
        556, 556, 556, 500, 556, 500,
    ],
    [
        278, 333, 556, 556, 556, 556, 280, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 584,
        333, 333, 333, 611, 556, 278, 333, 333, 365, 556, 834, 834, 834, 611, 722, 722, 722, 722,
        722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778, 778,
        778, 584, 778, 722, 722, 722, 722, 667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 556,
        556, 556, 556, 556, 278, 278, 278, 278, 611, 611, 611, 611, 611, 611, 611, 584, 611, 611,
        611, 611, 611, 556, 611, 556,
    ],
];
/// Caractère, code WinAnsi, chasse normale, chasse grasse.
const EXTRA: &[(char, u8, u16, u16)] = &[
    ('€', 0x80, 556, 556),
    ('‚', 0x82, 222, 278),
    ('ƒ', 0x83, 556, 556),
    ('„', 0x84, 333, 500),
    ('…', 0x85, 1000, 1000),
    ('†', 0x86, 556, 556),
    ('‡', 0x87, 556, 556),
    ('ˆ', 0x88, 333, 333),
    ('‰', 0x89, 1000, 1000),
    ('Š', 0x8A, 667, 667),
    ('‹', 0x8B, 333, 333),
    ('Œ', 0x8C, 1000, 1000),
    ('Ž', 0x8E, 611, 611),
    ('‘', 0x91, 222, 278),
    ('’', 0x92, 222, 278),
    ('“', 0x93, 333, 500),
    ('”', 0x94, 333, 500),
    ('•', 0x95, 350, 350),
    ('–', 0x96, 556, 556),
    ('—', 0x97, 1000, 1000),
    ('˜', 0x98, 333, 333),
    ('™', 0x99, 1000, 1000),
    ('š', 0x9A, 500, 556),
    ('›', 0x9B, 333, 333),
    ('œ', 0x9C, 944, 944),
    ('ž', 0x9E, 500, 500),
    ('Ÿ', 0x9F, 667, 667),
];
/// Police Symbol : caractère, code, chasse.
#[rustfmt::skip]
const SYMBOL: &[(char, u8, u16)] = &[
    ('∀', 0x22, 713), ('∃', 0x24, 549), ('∋', 0x27, 439), ('∗', 0x2A, 500), ('−', 0x2D, 549),
    ('≅', 0x40, 549), ('Α', 0x41, 722), ('Β', 0x42, 667), ('Χ', 0x43, 722), ('Δ', 0x44, 612),
    ('Ε', 0x45, 611), ('Φ', 0x46, 763), ('Γ', 0x47, 603), ('Η', 0x48, 722), ('Ι', 0x49, 333),
    ('ϑ', 0x4A, 631), ('Κ', 0x4B, 722), ('Λ', 0x4C, 686), ('Μ', 0x4D, 889), ('Ν', 0x4E, 722),
    ('Ο', 0x4F, 722), ('Π', 0x50, 768), ('Θ', 0x51, 741), ('Ρ', 0x52, 556), ('Σ', 0x53, 592),
    ('Τ', 0x54, 611), ('Υ', 0x55, 690), ('ς', 0x56, 439), ('Ω', 0x57, 768), ('Ξ', 0x58, 645),
    ('Ψ', 0x59, 795), ('Ζ', 0x5A, 611), ('∴', 0x5C, 863), ('⊥', 0x5E, 658), ('α', 0x61, 631),
    ('β', 0x62, 549), ('χ', 0x63, 549), ('δ', 0x64, 494), ('ε', 0x65, 439), ('φ', 0x66, 521),
    ('γ', 0x67, 411), ('η', 0x68, 603), ('ι', 0x69, 329), ('ϕ', 0x6A, 603), ('κ', 0x6B, 549),
    ('λ', 0x6C, 549), ('μ', 0x6D, 576), ('ν', 0x6E, 521), ('ο', 0x6F, 549), ('π', 0x70, 549),
    ('θ', 0x71, 521), ('ρ', 0x72, 549), ('σ', 0x73, 603), ('τ', 0x74, 439), ('υ', 0x75, 576),
    ('ϖ', 0x76, 713), ('ω', 0x77, 686), ('ξ', 0x78, 493), ('ψ', 0x79, 686), ('ζ', 0x7A, 494),
    ('∼', 0x7E, 549), ('ϒ', 0xA1, 620), ('′', 0xA2, 247), ('≤', 0xA3, 549), ('⁄', 0xA4, 167),
    ('∞', 0xA5, 713), ('↔', 0xAB, 1042), ('←', 0xAC, 987), ('↑', 0xAD, 603), ('→', 0xAE, 987),
    ('↓', 0xAF, 603), ('″', 0xB2, 411), ('≥', 0xB3, 549), ('∝', 0xB5, 713), ('∂', 0xB6, 494),
    ('≠', 0xB9, 549), ('≡', 0xBA, 549), ('≈', 0xBB, 549), ('ℵ', 0xC0, 823), ('ℑ', 0xC1, 686),
    ('ℜ', 0xC2, 795), ('℘', 0xC3, 987), ('⊗', 0xC4, 768), ('⊕', 0xC5, 768), ('∅', 0xC6, 823),
    ('∩', 0xC7, 768), ('∪', 0xC8, 768), ('⊃', 0xC9, 713), ('⊇', 0xCA, 713), ('⊄', 0xCB, 713),
    ('⊂', 0xCC, 713), ('⊆', 0xCD, 713), ('∈', 0xCE, 713), ('∉', 0xCF, 713), ('∠', 0xD0, 768),
    ('∇', 0xD1, 713), ('∏', 0xD5, 823), ('√', 0xD6, 549), ('⋅', 0xD7, 250), ('∧', 0xD9, 603),
    ('∨', 0xDA, 603), ('⇔', 0xDB, 1042), ('⇐', 0xDC, 987), ('⇑', 0xDD, 603), ('⇒', 0xDE, 987),
    ('⇓', 0xDF, 603), ('◊', 0xE0, 494), ('⟨', 0xE1, 329), ('∑', 0xE5, 713), ('⟩', 0xF1, 329),
    ('∫', 0xF2, 274),
];
/// Exposants puis indices, avec le caractère à décaler.
const RAISED: (&str, &str) = ("⁰⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱˣᵉʳᵈˢᵗᵐ", "0456789+-=()nixerdstm");
const LOWERED: (&str, &str) = (
    "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₙᵢₓₐₑₒₕₖₗₘₚₛₜ",
    "0123456789+-=()nixaeohklmpst",
);

/// Même signe, écrit autrement.
fn usual(c: char) -> char {
    match c {
        '\t' | '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' => ' ',
        '\u{2010}' | '\u{2011}' => '-',
        '\u{2015}' => '—',
        '\u{2bc}' => '’',
        '⟂' => '⊥',
        '∘' => '°',
        // Lettres et chiffres mathématiques : la même lettre, sans son style.
        '\u{1d400}'..='\u{1d7ff}' => std::iter::once(c).nfkc().next().unwrap_or(c),
        '⩽' => '≤',
        '⩾' => '≥',
        'ϵ' => 'ε',
        '∆' => 'Δ',
        '\u{2126}' => 'Ω',
        '⟶' => '→',
        '⟹' => '⇒',
        '⟺' => '⇔',
        '∕' => '/',
        'ℓ' => 'l',
        '●' | '▪' | '◦' | '‣' => '•',
        other => other,
    }
}

fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

fn glyph(c: char, bold: bool) -> Option<Glyph> {
    let c = usual(c);
    let font = if bold { Font::Bold } else { Font::Regular };
    let plain = |font, code, width| Glyph {
        font,
        code,
        width,
        shift: Shift::None,
    };
    let point = u32::from(c);
    if let (0x20..=0x7e | 0xa0..=0xff, Ok(code)) = (point, u8::try_from(point)) {
        let at = usize::from(code);
        let width = if at < 0x7f {
            ASCII[usize::from(bold)][at - 0x20]
        } else {
            LATIN[usize::from(bold)][at - 0xa0]
        };
        return Some(plain(font, code, width));
    }
    if let Some((_, code, regular, heavy)) = EXTRA.iter().find(|(known, ..)| *known == c) {
        return Some(plain(font, *code, if bold { *heavy } else { *regular }));
    }
    if let Some((_, code, width)) = SYMBOL.iter().find(|(known, ..)| *known == c) {
        return Some(plain(Font::Symbol, *code, *width));
    }
    // Ensembles de nombres : en gras, l'autre notation d'usage.
    if let Some(at) = "ℂℕℚℝℤ".chars().position(|known| known == c) {
        return glyph(char::from(b"CNQRZ"[at]), true);
    }
    for ((from, to), shift) in [(RAISED, Shift::Up), (LOWERED, Shift::Down)] {
        if let Some(at) = from.chars().position(|known| known == c) {
            let base = glyph(to.chars().nth(at)?, bold)?;
            return Some(Glyph { shift, ..base });
        }
    }
    None
}

/// Le texte sans ce que ces polices n'impriment pas. Pour un intitulé seulement : une
/// question, elle, se refuse.
pub(crate) fn printable(text: &str) -> String {
    text.nfc()
        .filter(|c| glyph(*c, false).is_some())
        .collect::<String>()
}

/// Un caractère absent des polices arrête tout : le retirer changerait la question.
fn glyphs(text: &str, bold: bool) -> Result<Vec<Glyph>, Invalid> {
    text.nfc()
        .filter(|c| !is_invisible(*c))
        .map(|c| glyph(c, bold).ok_or(Invalid::Unprintable))
        .collect()
}

/// Tout le texte s'imprime.
pub(crate) fn prints(text: &str) -> bool {
    (text.split(['\n', '\r'])).all(|line| glyphs(line, false).is_ok())
}

fn width(glyphs: &[Glyph], size: f32) -> f32 {
    let one = |g: &Glyph| f32::from(g.width) / 1000.0 * g.scale() * size;
    glyphs.iter().map(one).sum()
}

/// Coupe entre les mots, ou dans un mot plus long que la ligne.
fn wrapped(text: &str, bold: bool, size: f32, room: f32) -> Result<Vec<Vec<Glyph>>, Invalid> {
    let space = glyphs(" ", bold)?;
    let mut lines = Vec::new();
    for paragraph in text.split(['\n', '\r']) {
        let mut line: Vec<Glyph> = Vec::new();
        for word in paragraph.split([' ', '\t']).filter(|word| !word.is_empty()) {
            let mut word = glyphs(word, bold)?;
            if !line.is_empty() {
                if width(&line, size) + width(&space, size) + width(&word, size) <= room {
                    line.extend(&space);
                    line.append(&mut word);
                    continue;
                }
                lines.push(std::mem::take(&mut line));
            }
            for one in word {
                if !line.is_empty() && width(&line, size) + width(&[one], size) > room {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(one);
            }
        }
        lines.push(line);
    }
    while lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    Ok(lines)
}

/// Écrit des signes à partir de ce point, compté depuis le haut de la page.
fn show(page: &mut String, line: &[Glyph], size: f32, x: f32, baseline: f32) {
    let _ = write!(page, "BT {x:.2} {:.2} Td", HEIGHT - baseline);
    for run in line.chunk_by(|a, b| a.font == b.font && a.shift == b.shift) {
        let name = match run[0].font {
            Font::Regular => "F1",
            Font::Bold => "F2",
            Font::Symbol => "F3",
        };
        let rise = match run[0].shift {
            Shift::None => 0.0,
            Shift::Up => size * 0.35,
            Shift::Down => size * -0.15,
        };
        let size = size * run[0].scale();
        let _ = write!(page, " /{name} {size:.2} Tf {rise:.2} Ts (");
        for one in run {
            match one.code {
                b'(' | b')' | b'\\' => {
                    page.push('\\');
                    page.push(char::from(one.code));
                }
                0x20..=0x7e => page.push(char::from(one.code)),
                code => {
                    let _ = write!(page, "\\{code:03o}");
                }
            }
        }
        page.push_str(") Tj");
    }
    page.push_str(" ET\n");
}

/// Style d'un texte : corps, graisse et retrait à gauche.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    pub size: f32,
    pub bold: bool,
    pub indent: f32,
}

pub(crate) const BODY: Style = Style {
    size: 11.0,
    bold: false,
    indent: 0.0,
};
pub(crate) const STRONG: Style = Style { bold: true, ..BODY };
pub(crate) const TITLE: Style = Style {
    size: 16.0,
    ..STRONG
};
pub(crate) const SMALL: Style = Style { size: 9.0, ..BODY };

/// Document en cours d'écriture, page après page.
pub(crate) struct Pdf {
    title: String,
    footer: String,
    pages: Vec<String>,
    /// Depuis le haut de la page courante.
    y: f32,
}

impl Pdf {
    /// `title` est la seule métadonnée. `footer` revient sur chaque page.
    pub fn new(title: &str, footer: &str) -> Self {
        Self {
            title: title.to_owned(),
            footer: footer.to_owned(),
            pages: vec![String::new()],
            y: MARGIN,
        }
    }

    fn page(&mut self) -> &mut String {
        self.pages.last_mut().expect("toujours une page")
    }

    /// Rend vrai si une page est commencée pour garder cette hauteur d'un tenant.
    fn keep(&mut self, height: f32) -> bool {
        let full = self.y + height > BOTTOM && self.y > MARGIN;
        if full {
            self.pages.push(String::new());
            self.y = MARGIN;
        }
        full
    }

    pub fn gap(&mut self, millimetres: f32) {
        self.y += millimetres * MM;
    }

    /// Garde un titre avec les premières lignes de ce qui le suit.
    pub fn heading(&mut self, text: &str, style: Style) -> Result<(), Invalid> {
        self.keep(style.size * LEADING + 24.0 * MM);
        self.text(text, style)
    }

    pub fn text(&mut self, text: &str, style: Style) -> Result<(), Invalid> {
        let left = MARGIN + style.indent;
        let room = WIDTH - MARGIN - left;
        for line in wrapped(text, style.bold, style.size, room)? {
            self.keep(style.size * LEADING);
            self.y += style.size * LEADING;
            let baseline = self.y - style.size * 0.3;
            show(self.page(), &line, style.size, left, baseline);
        }
        Ok(())
    }

    /// Case à cocher suivie de son texte.
    pub fn choice(&mut self, text: &str) -> Result<(), Invalid> {
        let left = MARGIN + BOX + 3.0 * MM;
        let lines = wrapped(text, false, BODY.size, WIDTH - MARGIN - left)?;
        for (index, line) in lines.iter().enumerate() {
            self.keep(BODY.size * LEADING + 1.0 * MM);
            self.y += BODY.size * LEADING + 1.0 * MM;
            let baseline = self.y - BODY.size * 0.3;
            if index == 0 {
                let bottom = HEIGHT - baseline - 1.0;
                let square = format!("0.8 w 0 G {MARGIN:.2} {bottom:.2} {BOX:.2} {BOX:.2} re S\n");
                self.page().push_str(&square);
            }
            show(self.page(), line, BODY.size, left, baseline);
        }
        Ok(())
    }

    /// Lignes à remplir à la main. Sur une nouvelle page, `again` rappelle la question.
    pub fn rules(&mut self, count: usize, again: &str) -> Result<(), Invalid> {
        for _ in 0..count {
            if self.keep(RULE) {
                self.text(again, SMALL)?;
            }
            self.y += RULE;
            let (y, right) = (HEIGHT - self.y, WIDTH - MARGIN);
            let line = format!("0.5 w 0.6 G {MARGIN:.2} {y:.2} m {right:.2} {y:.2} l S\n");
            self.page().push_str(&line);
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<u8>, Invalid> {
        let count = self.pages.len();
        let base = HEIGHT - 10.0 * MM;
        for (index, page) in self.pages.iter_mut().enumerate() {
            let left = glyphs(&self.footer, false)?;
            show(page, &left, SMALL.size, MARGIN, base);
            let number = glyphs(&format!("Page {} sur {count}", index + 1), false)?;
            let x = WIDTH - MARGIN - width(&number, SMALL.size);
            show(page, &number, SMALL.size, x, base);
        }
        let font = |name: &str, encoding: &str| {
            format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name}{encoding} >>")
        };
        let latin = " /Encoding /WinAnsiEncoding";
        let kids: String = (0..count).map(|i| format!("{} 0 R ", 7 + 2 * i)).collect();
        let title: String = (self.title.encode_utf16())
            .map(|unit| format!("{unit:04X}"))
            .collect();
        let mut objects = vec![
            // Imprimer sans mise à l'échelle : les lignes gardent leurs 8 mm.
            "<< /Type /Catalog /Pages 2 0 R /Lang (fr-FR) \
             /ViewerPreferences << /PrintScaling /None /DisplayDocTitle true >> >>"
                .to_owned(),
            format!(
                "<< /Type /Pages /Count {count} /Kids [ {kids}] \
                 /MediaBox [0 0 {WIDTH:.3} {HEIGHT:.3}] /Resources << /Font \
                 << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>"
            ),
            font("Helvetica", latin),
            font("Helvetica-Bold", latin),
            font("Symbol", ""),
            format!("<< /Title <FEFF{title}> >>"),
        ];
        for (index, page) in self.pages.iter().enumerate() {
            let content = 8 + 2 * index;
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /Contents {content} 0 R >>"
            ));
            objects.push(format!(
                "<< /Length {} >>\nstream\n{page}endstream",
                page.len()
            ));
        }
        let mut out = String::from("%PDF-1.4\n");
        let mut table = String::from("0000000000 65535 f \n");
        for (index, object) in objects.iter().enumerate() {
            let _ = writeln!(table, "{:010} 00000 n ", out.len());
            let _ = write!(out, "{} 0 obj\n{object}\nendobj\n", index + 1);
        }
        let (start, size) = (out.len(), objects.len() + 1);
        let _ = write!(
            out,
            "xref\n0 {size}\n{table}trailer\n<< /Size {size} /Root 1 0 R /Info 6 0 R >>\n\
             startxref\n{start}\n%%EOF\n"
        );
        Ok(out.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_fit_and_lose_nothing() {
        let long = "a".repeat(400);
        let text = format!("Énoncé où x² ≤ √2 et H₂O, u₁₀ ∈ ℝ {long} fin");
        let lines = wrapped(&text, false, 11.0, 300.0).unwrap();
        assert!(lines.iter().all(|line| width(line, 11.0) <= 300.0));
        let kept: usize = lines.iter().map(Vec::len).sum();
        assert_eq!(
            kept,
            text.chars().filter(|c| *c != ' ').count() + {
                let spaces = |line: &Vec<Glyph>| line.iter().filter(|g| g.code == 0x20).count();
                lines.iter().map(spaces).sum::<usize>()
            }
        );
    }

    #[test]
    fn a_character_without_a_glyph_is_refused_not_dropped() {
        for text in ["Привет", "你好", "u\u{20d7}", "😀"] {
            assert_eq!(glyphs(text, false), Err(Invalid::Unprintable), "{text}");
        }
        // Un accent écrit à part se recompose.
        assert_eq!(glyphs("e\u{301}", false), glyphs("é", false));
        assert_eq!(printable("Maths 😀"), "Maths ");
    }

    /// Chaque objet est bien là où la table l'annonce.
    #[test]
    fn the_file_is_well_formed_a4() {
        let mut pdf = Pdf::new("Essai", "Pied");
        pdf.rules(80, "Suite").unwrap();
        let file = String::from_utf8(pdf.finish().unwrap()).unwrap();
        assert!(file.contains("/MediaBox [0 0 595.276 841.890]"));
        let start = file.rsplit("startxref\n").next().unwrap();
        let start: usize = start.lines().next().unwrap().parse().unwrap();
        let mut table = file[start..].lines().skip(3);
        let count = file.matches(" 0 obj\n").count();
        for number in 1..=count {
            let at: usize = table.next().unwrap()[..10].parse().unwrap();
            assert!(file[at..].starts_with(&format!("{number} 0 obj\n")));
        }
        assert!(file.contains("(Page 1 sur 3)"));
    }
}
