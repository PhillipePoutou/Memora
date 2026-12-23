//! Mise en page d'un champ de plusieurs lignes : retour à la ligne automatique,
//! passages masqués surlignés et soulignés, curseur et sélection.
use super::{TextField, family};
use crate::ui::controls::{PageScroll, reveal};
use gpui::{
    App, AvailableSpace, Bounds, ContentMask, ElementId, ElementInputHandler, Entity, FontWeight,
    GlobalElementId, LayoutId, Pixels, Point, SharedString, Style, TextAlign, TextRun,
    UnderlineStyle, Window, WrappedLine, fill, point, px, relative, size,
};
use std::ops::Range;

/// Lignes saisies mises en page, avec l'octet où chacune commence.
#[derive(Default)]
pub(super) struct Rows {
    lines: Vec<(usize, WrappedLine)>,
    height: Pixels,
}

impl Rows {
    /// Coin haut du curseur placé à cet octet, depuis le haut du champ.
    fn position(&self, offset: usize) -> Option<Point<Pixels>> {
        let mut top = px(0.);
        for (start, line) in &self.lines {
            if (*start..=start + line.len()).contains(&offset) {
                let within = offset - start;
                // Là où la ligne se replie, le curseur est au début de la suite, pas au
                // bout de ce qui précède.
                let folded = line.wrap_boundaries.iter().position(|fold| {
                    let run = &line.unwrapped_layout.runs[fold.run_ix];
                    run.glyphs[fold.glyph_ix].index == within
                });
                let at = match folded {
                    Some(row) => point(px(0.), self.height * (row + 1) as f32),
                    None => line.position_for_index(within, self.height)?,
                };
                return Some(point(at.x, top + at.y));
            }
            top += line.size(self.height).height;
        }
        None
    }

    fn offset(&self, position: Point<Pixels>) -> usize {
        let mut top = px(0.);
        for (rank, (start, line)) in self.lines.iter().enumerate() {
            let height = line.size(self.height).height;
            if position.y < top + height || rank + 1 == self.lines.len() {
                // Sous le texte, un clic vise sa dernière ligne.
                let y = (position.y - top).min(height - px(1.)).max(px(0.));
                let within = point(position.x, y);
                let found = line.closest_index_for_position(within, self.height);
                return start + found.unwrap_or_else(|closest| closest);
            }
            top += height;
        }
        0
    }
}

impl TextField {
    pub(super) fn row_offset_at(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.bounds else { return 0 };
        let offset = self.rows.offset(position - bounds.origin);
        // Une mise en page d'avant la dernière frappe ne coupe pas un caractère.
        let mut offset = offset.min(self.content.len());
        while !self.content.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    /// Octet atteint en montant (-1) ou descendant (1) d'une ligne affichée.
    pub(super) fn vertically(&self, rows: f32) -> usize {
        let Some(at) = self.rows.position(self.cursor()) else {
            return self.cursor();
        };
        let y = at.y + self.rows.height * (rows + 0.5);
        if y < px(0.) {
            return 0;
        }
        let height = self.rows.lines.iter();
        let height = height.fold(px(0.), |sum, (_, line)| {
            sum + line.size(self.rows.height).height
        });
        if y > height {
            return self.content.len();
        }
        self.rows.offset(point(at.x, y)).min(self.content.len())
    }

    pub(super) fn row_bounds(
        &self,
        range: &Range<usize>,
        bounds: Bounds<Pixels>,
    ) -> Option<Bounds<Pixels>> {
        let at = self.rows.position(range.start)?;
        let end = self.rows.position(range.end).filter(|end| end.y == at.y);
        let width = end.map_or(px(1.), |end| end.x - at.x);
        Some(Bounds::new(
            bounds.origin + at,
            size(width, self.rows.height),
        ))
    }

    fn runs(&self, window: &Window) -> Vec<TextRun> {
        let style = window.text_style();
        let end = self.content.len();
        let marked = self.marked.clone().unwrap_or(end..end);
        let mut edges = vec![0, end, marked.start, marked.end];
        edges.extend(self.gaps.iter().flat_map(|gap| [gap.start, gap.end]));
        let formats = self.formats.as_ref();
        edges.extend(formats.iter().flat_map(|formats| formats.edges()));
        edges.sort_unstable();
        edges.dedup();
        let shaped = formats.map(|formats| formats.along(&edges).collect::<Vec<_>>());
        let runs = edges.windows(2).enumerate().map(|(rank, edge)| {
            let (from, to) = (edge[0], edge[1]);
            let hidden = self.gaps.iter().any(|g| g.start <= from && to <= g.end);
            let composing = marked.start <= from && to <= marked.end;
            let format = shaped
                .as_ref()
                .map(|shaped| shaped[rank])
                .unwrap_or_default();
            let mut font = style.font();
            if format.bold {
                font.weight = FontWeight::BOLD;
            }
            if let Some(family) = family(format.font) {
                font.family = family.into();
            }
            let marked_out = hidden || format.highlight;
            TextRun {
                len: to - from,
                font,
                color: self.colors.text,
                background_color: marked_out.then(|| self.colors.accent.opacity(0.25)),
                underline: (hidden || composing).then_some(UnderlineStyle {
                    color: None,
                    thickness: px(if hidden { 2. } else { 1. }),
                    wavy: false,
                }),
                strikethrough: None,
            }
        });
        runs.collect()
    }

    fn shape(&self, width: Pixels, window: &mut Window) -> Vec<(usize, WrappedLine)> {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let text: SharedString = self.content.clone();
        let runs = self.runs(window);
        let shaped =
            window
                .text_system()
                .shape_text(text, font_size, &runs, Some(width.max(px(1.))), None);
        // Un texte que le moteur graphique refuse reste modifiable.
        let mut start = 0;
        let lines = shaped.into_iter().flatten().map(|line| {
            let at = start;
            start += line.len() + 1;
            (at, line)
        });
        lines.collect()
    }
}

pub(super) struct Area(pub Entity<TextField>);

impl gpui::Element for Area {
    type RequestLayoutState = ();
    type PrepaintState = Vec<(usize, WrappedLine)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let field = self.0.clone();
        let layout = window.request_measured_layout(style, move |known, available, window, cx| {
            let height = window.line_height();
            let width = match (known.width, available.width) {
                (Some(width), _) | (None, AvailableSpace::Definite(width)) => width,
                // Aucune largeur à imposer : le texte se plie à celle de la page.
                (None, AvailableSpace::MinContent) => return size(px(0.), height * 3.),
                (None, AvailableSpace::MaxContent) => px(320.),
            };
            let lines = field.read(cx).shape(width, window);
            let tall = lines
                .iter()
                .fold(px(0.), |sum, (_, line)| sum + line.size(height).height);
            // Trois lignes au moins : on voit qu'il s'agit d'un texte.
            size(width, tall.max(height * 3.))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.0.read(cx).shape(bounds.size.width, window)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        lines: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let height = window.line_height();
        let field = self.0.read(cx);
        let (focus, colors) = (field.focus.clone(), field.colors);
        let (selected, cursor) = (field.selected.clone(), field.cursor());
        let handler = ElementInputHandler::new(bounds, self.0.clone());
        window.handle_input(&focus, handler, cx);
        let rows = Rows {
            lines: std::mem::take(lines),
            height,
        };
        let focused = focus.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if focused && !selected.is_empty() {
                let ends = (rows.position(selected.start), rows.position(selected.end));
                if let (Some(from), Some(to)) = ends {
                    let color = colors.accent.opacity(0.35);
                    let mut y = from.y;
                    // Une bande par ligne affichée.
                    while y <= to.y {
                        let left = if y == from.y { from.x } else { px(0.) };
                        let right = if y == to.y { to.x } else { bounds.size.width };
                        let corner = bounds.origin + point(left, y);
                        let band = Bounds::new(corner, size(right - left, height));
                        window.paint_quad(fill(band, color));
                        y += height;
                    }
                }
            }
            let mut origin = bounds.origin;
            for (_, line) in &rows.lines {
                let _ = line.paint_background(origin, height, TextAlign::Left, None, window, cx);
                let _ = line.paint(origin, height, TextAlign::Left, None, window, cx);
                origin.y += line.size(height).height;
            }
            if focused
                && selected.is_empty()
                && let Some(at) = rows.position(cursor)
            {
                let caret = Bounds::new(bounds.origin + at, size(px(2.), height));
                window.paint_quad(fill(caret, colors.focus));
            }
        });
        let caret = rows.position(cursor);
        let follow = self.0.update(cx, |field, _| {
            field.rows = rows;
            field.bounds = Some(bounds);
            focused && std::mem::take(&mut field.follow_caret)
        });
        if let Some(at) = caret.filter(|_| follow) {
            let caret = Bounds::new(bounds.origin + at, size(px(2.), height));
            cx.default_global::<PageScroll>();
            reveal(caret, window, cx);
        }
    }
}
