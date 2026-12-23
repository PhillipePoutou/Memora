//! Mise en forme des passages d'un champ de fiche : gras, surlignage et police. Elle suit
//! les modifications du texte.
use super::TextField;
use gpui::{Context, SharedString};
use memora::domain::sheet::{Font, Span};
use std::ops::Range;

/// Mise en forme d'un passage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Format {
    pub bold: bool,
    pub highlight: bool,
    pub font: Font,
}

/// Police du système pour ce choix. Aucune pour la police courante.
pub fn family(font: Font) -> Option<&'static str> {
    let (mac, windows, other) = match font {
        Font::Sans => return None,
        Font::Serif => ("Georgia", "Georgia", "DejaVu Serif"),
        Font::Mono => ("Menlo", "Consolas", "DejaVu Sans Mono"),
    };
    Some(if cfg!(target_os = "macos") {
        mac
    } else if cfg!(windows) {
        windows
    } else {
        other
    })
}

/// Longueurs en octets et mise en forme, bout à bout : ni passage vide, ni deux voisins
/// de même forme.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Runs(Vec<(usize, Format)>);

impl Runs {
    pub fn plain(length: usize) -> Self {
        let mut runs = Self::default();
        runs.push(length, Format::default());
        runs
    }

    fn push(&mut self, length: usize, format: Format) {
        match self.0.last_mut() {
            _ if length == 0 => {}
            Some((last, same)) if *same == format => *last += length,
            _ => self.0.push((length, format)),
        }
    }

    /// Passages avec leurs bornes.
    fn ranges(&self) -> impl Iterator<Item = (Range<usize>, Format)> + '_ {
        let mut start = 0;
        self.0.iter().map(move |(length, format)| {
            let range = start..start + length;
            start = range.end;
            (range, *format)
        })
    }

    pub fn edges(&self) -> impl Iterator<Item = usize> + '_ {
        self.ranges().map(|(range, _)| range.end)
    }

    /// Forme à chacun de ces octets croissants, en un seul parcours : une fiche reçue
    /// peut compter des milliers de passages.
    pub fn along<'a>(&'a self, offsets: &'a [usize]) -> impl Iterator<Item = Format> + 'a {
        let mut ranges = self.ranges().peekable();
        offsets.iter().map(move |offset| {
            while ranges.next_if(|(range, _)| range.end <= *offset).is_some() {}
            ranges
                .peek()
                .map_or_else(Format::default, |(_, format)| *format)
        })
    }

    pub fn at(&self, offset: usize) -> Format {
        let mut ranges = self.ranges();
        let found = ranges.find(|(range, _)| range.contains(&offset));
        found.map_or_else(Format::default, |(_, format)| format)
    }

    /// Change la forme de `range`.
    fn change(&mut self, range: &Range<usize>, change: impl Fn(&mut Format)) {
        let mut changed = Self::default();
        for (part, format) in self.ranges() {
            let inside = part.start.max(range.start)..part.end.min(range.end);
            if inside.start >= inside.end {
                changed.push(part.len(), format);
                continue;
            }
            let mut new = format;
            change(&mut new);
            changed.push(inside.start - part.start, format);
            changed.push(inside.len(), new);
            changed.push(part.end - inside.end, format);
        }
        *self = changed;
    }

    /// `replaced` devient `length` octets, de la forme de ce qui est remplacé, sinon de
    /// ce qui précède.
    pub fn replace(&mut self, replaced: &Range<usize>, length: usize) {
        let like = if replaced.start < replaced.end {
            replaced.start
        } else {
            replaced.start.saturating_sub(1)
        };
        let format = self.at(like);
        let mut changed = Self::default();
        for (part, format) in self.ranges() {
            changed.push(
                part.end.min(replaced.start).saturating_sub(part.start),
                format,
            );
        }
        changed.push(length, format);
        for (part, format) in self.ranges() {
            changed.push(
                part.end.saturating_sub(part.start.max(replaced.end)),
                format,
            );
        }
        *self = changed;
    }
}

impl TextField {
    /// Champ de plusieurs lignes dont les passages ont chacun leur forme.
    pub fn rich(label: impl Into<SharedString>, spans: &[Span], cx: &mut Context<Self>) -> Self {
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        let mut runs = Runs::default();
        for span in spans {
            let format = Format {
                bold: span.bold,
                highlight: span.highlight,
                font: span.font,
            };
            runs.push(span.text.len(), format);
        }
        Self {
            formats: Some(runs),
            ..Self::area(label, &text, cx)
        }
    }

    pub fn spans(&self) -> Vec<Span> {
        let Some(formats) = &self.formats else {
            return vec![Span::plain(self.text())];
        };
        let spans = formats.ranges().map(|(range, format)| Span {
            text: self.content[range].to_owned(),
            bold: format.bold,
            highlight: format.highlight,
            font: format.font,
        });
        spans.collect()
    }

    /// Forme commune à toute la sélection : ce qu'elle n'a pas partout est faux, ou la
    /// police courante.
    pub fn selection_format(&self) -> Format {
        let Some(formats) = &self.formats else {
            return Format::default();
        };
        let mut chosen = formats
            .ranges()
            .filter(|(r, _)| r.start < self.selected.end && self.selected.start < r.end)
            .map(|(_, format)| format);
        let Some(first) = chosen.next() else {
            return Format::default();
        };
        chosen.fold(first, |common, format| Format {
            bold: common.bold && format.bold,
            highlight: common.highlight && format.highlight,
            font: if common.font == format.font {
                common.font
            } else {
                Font::Sans
            },
        })
    }

    /// Change la forme de la sélection. Faux sans sélection.
    pub fn format(&mut self, change: impl Fn(&mut Format), cx: &mut Context<Self>) -> bool {
        let Some(formats) = &mut self.formats else {
            return false;
        };
        if self.selected.is_empty() {
            return false;
        }
        formats.change(&self.selected, change);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOLD: Format = Format {
        bold: true,
        highlight: false,
        font: Font::Sans,
    };

    fn lengths(runs: &Runs) -> Vec<(usize, bool)> {
        runs.0.iter().map(|(n, f)| (*n, f.bold)).collect()
    }

    #[test]
    fn formats_follow_what_is_typed() {
        let mut runs = Runs::plain(10);
        runs.change(&(2..6), |f| *f = BOLD);
        assert_eq!(lengths(&runs), [(2, false), (4, true), (4, false)]);
        let after = |replaced: Range<usize>, length| {
            let mut runs = runs.clone();
            runs.replace(&replaced, length);
            lengths(&runs)
        };
        // Au bout d'un passage en gras, la suite reste en gras ; à son début, non.
        assert_eq!(after(6..6, 1), [(2, false), (5, true), (4, false)]);
        assert_eq!(after(2..2, 1), [(3, false), (4, true), (4, false)]);
        assert_eq!(after(2..6, 0), [(6, false)]);
        assert_eq!(after(4..8, 1), [(2, false), (3, true), (2, false)]);
        assert_eq!(after(0..10, 0), []);
        assert_eq!(Runs::default().at(0), Format::default());
        let along: Vec<_> = runs.along(&[0, 2, 5, 6, 10]).map(|f| f.bold).collect();
        assert_eq!(along, [false, true, true, false, false]);
    }
}
