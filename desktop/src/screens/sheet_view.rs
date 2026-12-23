//! Une fiche mise en forme, en lecture : titres, passages, images et pictogrammes. Un bloc
//! d'une version plus récente est signalé, jamais caché.
use crate::ui::{
    controls::{heading, paragraph},
    palette::Palette,
    text_field::family,
};
use gpui::{
    AnyElement, App, Div, FontWeight, HighlightStyle, Image, ImageFormat, ObjectFit, Role,
    SharedString, StyledText, div, img, prelude::*, rems,
};
use memora::domain::sheet::{Block, Figure, Picture, Sheet, Span, glyph};
use std::{ops::Range, sync::Arc};

pub const UNSUPPORTED: &str = "Bloc non pris en charge par cette version. Il est conservé.";

/// Image prête à afficher. Elle se décode hors du fil d'affichage.
pub fn image(picture: &Picture) -> Arc<Image> {
    let format = if picture.mime() == "image/png" {
        ImageFormat::Png
    } else {
        ImageFormat::Jpeg
    };
    Arc::new(Image::from_bytes(format, picture.bytes().to_vec()))
}

/// Fiche ouverte, avec ses images préparées une fois pour toutes.
pub struct Shown {
    sheet: Sheet,
    images: Vec<Option<Arc<Image>>>,
}

/// Image d'une fiche, décrite pour qui ne la voit pas. Indécodable, elle le dit.
pub fn picture(rank: usize, shown: &Arc<Image>, alt: &str, colors: Palette) -> AnyElement {
    let broken = colors.danger;
    div()
        .id(("image", rank))
        .role(Role::Image)
        .aria_label(SharedString::from(alt.to_owned()))
        .child(
            img(shown.clone())
                .max_w_full()
                .max_h(rems(24.))
                .object_fit(ObjectFit::Contain)
                .with_fallback(move || {
                    let text = "Image illisible sur cet ordinateur.";
                    paragraph("image-illisible", text)
                        .text_color(broken)
                        .into_any_element()
                }),
        )
        .into_any_element()
}

/// Texte entier, découpage à marquer et polices par passage.
struct Styles {
    text: String,
    marks: Vec<(Range<usize>, HighlightStyle)>,
    fonts: Vec<(Range<usize>, SharedString)>,
}

fn styles(spans: &[Span], colors: Palette) -> Styles {
    let mut styles = Styles {
        text: String::new(),
        marks: Vec::new(),
        fonts: Vec::new(),
    };
    for span in spans {
        let range = styles.text.len()..styles.text.len() + span.text.len();
        styles.text.push_str(&span.text);
        let font = family(span.font);
        // GPUI ne change de police qu'aux bords d'un découpage : un passage en police
        // seule en demande un, même sans autre marque.
        if span.bold || span.highlight || font.is_some() {
            let style = HighlightStyle {
                font_weight: span.bold.then_some(FontWeight::BOLD),
                background_color: span.highlight.then(|| colors.accent.opacity(0.25)),
                ..Default::default()
            };
            styles.marks.push((range.clone(), style));
        }
        if let Some(family) = font {
            styles.fonts.push((range, SharedString::from(family)));
        }
    }
    styles
}

/// Passages mis en forme. Le texte lu est le texte entier.
fn rich(id: (&'static str, usize), spans: &[Span], colors: Palette) -> gpui::Stateful<Div> {
    let Styles { text, marks, fonts } = styles(spans, colors);
    div()
        .id(id)
        .role(Role::Paragraph)
        .aria_label(SharedString::from(text.clone()))
        .min_w_0()
        .child(
            StyledText::new(text)
                .with_highlights(marks)
                .with_font_family_overrides(fonts),
        )
}

/// Libère une image qui ne s'affiche plus : GPUI la garderait décodée jusqu'à la fermeture.
pub fn forget(image: Arc<Image>, cx: &mut App) {
    cx.defer(move |cx| {
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, cx| {
                if let Some(drawn) = image.clone().get_render_image(window, cx) {
                    cx.drop_image(drawn, Some(window));
                }
            });
        }
        image.remove_asset(cx);
    });
}

fn figure(rank: usize, figure: &Figure, shown: &Arc<Image>, colors: Palette) -> AnyElement {
    let caption = &figure.caption;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(picture(rank, shown, &figure.alt, colors))
        .children(
            (!caption.is_empty())
                .then(|| paragraph(("legende", rank), caption.clone()).text_color(colors.muted)),
        )
        .into_any_element()
}

impl Shown {
    pub fn forget(self, cx: &mut App) {
        for image in self.images.into_iter().flatten() {
            forget(image, cx);
        }
    }

    pub fn new(sheet: Sheet) -> Self {
        let images = sheet.blocks.iter().map(|block| match block {
            Block::Illustration(figure) | Block::Schema(figure) => Some(image(&figure.picture)),
            _ => None,
        });
        Self {
            images: images.collect(),
            sheet,
        }
    }

    pub fn render(&self, colors: Palette) -> Vec<AnyElement> {
        let title = heading("titre-fiche", 2, self.sheet.title.clone()).into_any_element();
        let blocks = self.sheet.blocks.iter().zip(&self.images).enumerate();
        let blocks = blocks.map(|(rank, (block, shown))| match block {
            Block::Heading { level, text } => {
                let size = match level {
                    1 => 1.35,
                    2 => 1.2,
                    _ => 1.05,
                };
                rich(("intertitre", rank), text, colors)
                    .role(Role::Heading)
                    .aria_level(usize::from(*level) + 2)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(rems(size))
                    .into_any_element()
            }
            Block::Text(text) => rich(("texte", rank), text, colors).into_any_element(),
            Block::Example(text) => rich(("exemple", rank), text, colors)
                .pl_3()
                .border_l_2()
                .border_color(colors.muted)
                .into_any_element(),
            Block::Definition { term, text } => div()
                .flex()
                .flex_col()
                .children(
                    (!term.is_empty())
                        .then(|| rich(("terme", rank), term, colors).font_weight(FontWeight::BOLD)),
                )
                .child(rich(("definition", rank), text, colors).pl_3())
                .into_any_element(),
            Block::Illustration(value) | Block::Schema(value) => match shown {
                Some(shown) => figure(rank, value, shown, colors),
                None => div().into_any_element(),
            },
            Block::Pictogram { name, label } => {
                let text = match glyph(name) {
                    Some(glyph) => format!("{glyph} {label}"),
                    None => label.clone(),
                };
                paragraph(("pictogramme", rank), text).into_any_element()
            }
            Block::Unknown(_) => paragraph(("inconnu", rank), UNSUPPORTED)
                .text_color(colors.muted)
                .into_any_element(),
        });
        std::iter::once(title).chain(blocks).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::palette::palette;
    use memora::domain::preferences::Theme;
    use memora::domain::sheet::Font;

    #[test]
    fn a_font_alone_still_cuts_the_text() {
        let serif = Span {
            text: "mot".into(),
            font: Font::Serif,
            ..Span::plain("")
        };
        let spans = [Span::plain("un "), serif, Span::plain(" seul")];
        let styles = styles(&spans, palette(Theme::default()));
        let marked: Vec<_> = styles
            .marks
            .iter()
            .map(|(range, _)| range.clone())
            .collect();
        assert_eq!(marked, std::slice::from_ref(&(3..6)));
        assert_eq!(styles.fonts[0].0, 3..6);
    }
}
