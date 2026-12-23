//! Ce qui s'imprime d'une fiche : son contenu seul, sans rien de l'éditeur.
//!
//! Le client pagine [`Page::parts`] lui-même ou imprime [`Page::html`] par le
//! système. Une partie `unbreakable` ne se coupe pas entre deux pages.
use super::sheet::{Block, Font, Rich, Sheet, glyph};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub unbreakable: bool,
    pub block: Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub parts: Vec<Part>,
}

/// Aucun script, aucune ressource hors du document. Une image est bornée à la
/// hauteur d'une page A4 : plus haute, elle serait coupée malgré tout.
const HEAD: &str = r#"<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
<style>
@page { size: A4; margin: 15mm; }
body { font-family: system-ui, sans-serif; font-size: 11pt; margin: 0; }
h1, h2, h3, h4 { break-after: avoid; page-break-after: avoid; }
p, figcaption { white-space: pre-wrap; overflow-wrap: anywhere; }
.serif { font-family: Georgia, serif; }
.mono { font-family: ui-monospace, monospace; }
mark { background: #fff19c; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
figure { margin: 1em 0; break-inside: avoid; page-break-inside: avoid; }
img { display: block; max-width: 100%; max-height: 220mm; }
figcaption { max-height: 30mm; overflow: hidden; }
.example { border-left: 3px solid #999; padding-left: 1em; }
.pictogram { break-inside: avoid; page-break-inside: avoid; }
</style>
"#;

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
}

fn element(tag: &str, class: &str, text: &str, out: &mut String) {
    out.push('<');
    out.push_str(tag);
    if !class.is_empty() {
        let _ = write!(out, " class=\"{class}\"");
    }
    out.push('>');
    escape(text, out);
    let _ = write!(out, "</{tag}>");
}

fn spans(spans: &Rich, out: &mut String) {
    for span in spans {
        let class = match span.font {
            Font::Sans => "",
            Font::Serif => "serif",
            Font::Mono => "mono",
        };
        let tags = [(span.highlight, "mark"), (span.bold, "strong")];
        for (_, tag) in tags.iter().filter(|(on, _)| *on) {
            let _ = write!(out, "<{tag}>");
        }
        element("span", class, &span.text, out);
        for (_, tag) in tags.iter().rev().filter(|(on, _)| *on) {
            let _ = write!(out, "</{tag}>");
        }
    }
}

fn paragraph(class: &str, text: &Rich, out: &mut String) {
    let _ = write!(out, "<p class=\"{class}\">");
    spans(text, out);
    out.push_str("</p>\n");
}

impl Page {
    pub fn new(sheet: Sheet) -> Self {
        let parts = sheet
            .blocks
            .into_iter()
            .map(|block| Part {
                unbreakable: matches!(
                    block,
                    Block::Illustration(_) | Block::Schema(_) | Block::Pictogram { .. }
                ),
                block,
            })
            .collect();
        Self {
            title: sheet.title,
            parts,
        }
    }

    /// Document complet et autonome. Tout texte saisi y est échappé.
    pub fn html(&self) -> String {
        let mut out = String::from(HEAD);
        element("title", "", &self.title, &mut out);
        out.push_str("\n</head>\n<body>\n");
        element("h1", "", &self.title, &mut out);
        out.push('\n');
        for part in &self.parts {
            match &part.block {
                Block::Heading { level, text } => {
                    let level = level.clamp(&1, &3) + 1;
                    let _ = write!(out, "<h{level}>");
                    spans(text, &mut out);
                    let _ = writeln!(out, "</h{level}>");
                }
                Block::Text(text) => paragraph("text", text, &mut out),
                Block::Definition { term, text } => {
                    out.push_str("<p class=\"definition\">");
                    if !term.is_empty() {
                        out.push_str("<strong>");
                        spans(term, &mut out);
                        out.push_str("</strong> : ");
                    }
                    spans(text, &mut out);
                    out.push_str("</p>\n");
                }
                Block::Example(text) => paragraph("example", text, &mut out),
                Block::Illustration(figure) | Block::Schema(figure) => {
                    let _ = write!(
                        out,
                        "<figure><img src=\"data:{};base64,{}\" alt=\"",
                        figure.picture.mime(),
                        STANDARD.encode(figure.picture.bytes())
                    );
                    escape(&figure.alt, &mut out);
                    out.push_str("\">");
                    if !figure.caption.is_empty() {
                        element("figcaption", "", &figure.caption, &mut out);
                    }
                    out.push_str("</figure>\n");
                }
                Block::Pictogram { name, label } => {
                    let text = match glyph(name) {
                        Some(glyph) => format!("{glyph} {label}"),
                        None => label.clone(),
                    };
                    element("p", "pictogram", &text, &mut out);
                    out.push('\n');
                }
                // Le signaler vaut mieux qu'imprimer une fiche qui semble complète.
                Block::Unknown(_) => {
                    out.push_str("<p>[Bloc non pris en charge par cette version]</p>\n");
                }
            }
        }
        out.push_str("</body>\n</html>\n");
        out
    }
}
