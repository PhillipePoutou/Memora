//! Documents privés (#28) : pages, zones à cacher, et texte qu'on en tire.
use super::{picture::Picture, profile::Invalid, program::text};
use serde_json::{Value, json};
use std::{fmt, ops::Not};
use unicode_segmentation::UnicodeSegmentation;

/// Provisoire, comme les bornes suivantes (docs/decisions.md).
pub const MAX_PAGES: usize = 10;
pub const MAX_MASKS: usize = 50;
pub const MAX_TITLE_CHARS: usize = 200;
/// Passages d'un texte, et longueur de l'ensemble.
pub const MAX_PASSAGES: usize = 2000;
pub const MAX_TEXT_BYTES: usize = 200 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DocumentId(String);

impl DocumentId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PageId(String);

impl PageId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Rectangle en pixels de la page redressée, depuis son coin haut gauche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Zone {
    fn fits(&self, width: u32, height: u32) -> bool {
        let inside = |start: u32, length: u32, side: u32| {
            length > 0 && start.checked_add(length).is_some_and(|end| end <= side)
        };
        inside(self.x, self.w, width) && inside(self.y, self.h, height)
    }
}

/// Ce que l'élève retire d'une page avant l'envoi. Un masque se place sur la page
/// entière : changer le recadrage ne le déplace pas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageEdit {
    pub crop: Option<Zone>,
    pub masks: Vec<Zone>,
}

impl PageEdit {
    pub fn fits(&self, width: u32, height: u32) -> bool {
        self.masks.len() <= MAX_MASKS
            && (self.crop.iter())
                .chain(&self.masks)
                .all(|zone| zone.fits(width, height))
    }

    pub(crate) fn encode(&self) -> String {
        let zone = |z: &Zone| json!([z.x, z.y, z.w, z.h]);
        let masks: Vec<Value> = self.masks.iter().map(zone).collect();
        json!({ "crop": self.crop.as_ref().map(zone), "masks": masks }).to_string()
    }

    /// Une valeur inconnue rend la page illisible : l'ignorer pourrait oublier un masque.
    pub(crate) fn decode(raw: &str) -> Option<Self> {
        let zone = |value: &Value| {
            let [x, y, w, h] = value.as_array()?.as_slice() else {
                return None;
            };
            let side = |value: &Value| u32::try_from(value.as_u64()?).ok();
            Some(Zone {
                x: side(x)?,
                y: side(y)?,
                w: side(w)?,
                h: side(h)?,
            })
        };
        let value: Value = serde_json::from_str(raw).ok()?;
        let fields = value.as_object().filter(|fields| fields.len() == 2)?;
        Some(Self {
            crop: match fields.get("crop")? {
                Value::Null => None,
                value => Some(zone(value)?),
            },
            masks: (fields.get("masks")?.as_array()?.iter())
                .map(zone)
                .collect::<Option<_>>()?,
        })
    }
}

/// Page sans son image, qui se lit à part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: PageId,
    /// Taille de la page redressée.
    pub width: u32,
    pub height: u32,
    /// `None` si les zones enregistrées ne se relisent pas : la page ne part plus tant
    /// que l'élève ne les a pas refaites.
    pub edit: Option<PageEdit>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Document {
    pub id: DocumentId,
    pub version: i64,
    /// Version du dernier changement des pages, de leur ordre ou de leurs zones.
    pub content_version: i64,
    pub created_utc: i64,
    pub title: Option<String>,
    /// Dans l'ordre choisi par l'élève.
    pub pages: Vec<Page>,
}

/// Le titre peut porter un nom : il reste hors des mises au point.
impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("id", &self.id)
            .field("version", &self.version)
            .field("content_version", &self.content_version)
            .field("pages", &self.pages)
            .finish_non_exhaustive()
    }
}

/// Image contrôlée, décodée en entier une fois.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPage {
    pub(crate) picture: Picture,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl NewPage {
    /// PNG ou JPEG, dans les bornes des images de fiche : le client réduit les photos.
    /// Lieu, appareil et date sont retirés dès l'ajout.
    pub fn new(bytes: &[u8]) -> Result<Self, Invalid> {
        let picture = Picture::new(bytes).ok_or(Invalid::DocumentPicture)?;
        let (width, height) = super::redaction::size(&picture).ok_or(Invalid::DocumentPicture)?;
        Ok(Self {
            picture,
            width,
            height,
        })
    }
}

/// Modification d'un document. Toutes, sauf le titre, périment l'aperçu et annulent
/// l'analyse en cours.
#[derive(Clone, PartialEq, Eq)]
pub enum Change {
    Title(Option<String>),
    /// À la suite des autres.
    Add(Vec<NewPage>),
    /// Efface la page et le texte qui en vient.
    Remove(PageId),
    Order(Vec<PageId>),
    Edit(PageId, PageEdit),
}

impl fmt::Debug for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Title(_) => f.write_str("Title(..)"),
            Self::Add(pages) => f.debug_tuple("Add").field(pages).finish(),
            Self::Remove(page) => f.debug_tuple("Remove").field(page).finish(),
            Self::Order(pages) => f.debug_tuple("Order").field(pages).finish(),
            Self::Edit(page, edit) => f.debug_tuple("Edit").field(page).field(edit).finish(),
        }
    }
}

/// Titre sans espaces autour. Vide, il est absent.
pub fn title(raw: Option<&str>) -> Result<Option<String>, Invalid> {
    let title = raw.and_then(text);
    match &title {
        Some(title) if title.graphemes(true).count() > MAX_TITLE_CHARS => {
            Err(Invalid::DocumentTitle)
        }
        _ => Ok(title),
    }
}

/// Texte lu par une machine dans un document. Ce n'est ni une consigne ni une donnée
/// sûre : une copie peut contenir n'importe quelle phrase. Rien ne l'interprète, et il
/// se demande par un nom qui le rappelle.
#[derive(Clone, PartialEq, Eq)]
pub struct Untrusted(String);

impl Untrusted {
    /// Retire les caractères de contrôle et ceux qui inversent le sens d'affichage : ils
    /// feraient lire autre chose que ce qui est enregistré.
    pub fn new(raw: &str) -> Self {
        let hidden = |c: char| {
            (c.is_control() && c != '\n' && c != '\t')
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        };
        Self(raw.chars().filter(|c| hidden(*c).not()).collect())
    }

    /// Rien à lire : vide, ou fait d'espaces et de caractères invisibles.
    pub fn is_blank(&self) -> bool {
        (self.0.chars()).all(|c| {
            c.is_whitespace()
                || matches!(c,
                    '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}'
                    | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
                    | '\u{2060}'..='\u{2064}' | '\u{2800}' | '\u{3164}'
                    | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}'
                    | '\u{e0000}'..='\u{e0fff}')
        })
    }

    pub fn as_untrusted(&self) -> &str {
        &self.0
    }
}

/// Le contenu d'une copie ne va dans aucun message.
impl fmt::Debug for Untrusted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Untrusted({} octets)", self.0.len())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    Sure,
    /// Lu avec un doute, à montrer comme tel.
    Uncertain,
    /// Rien d'exploitable à cet endroit.
    Illegible,
}

impl Certainty {
    pub(crate) const ALL: [Self; 3] = [Self::Sure, Self::Uncertain, Self::Illegible];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Sure => "sure",
            Self::Uncertain => "uncertain",
            Self::Illegible => "illegible",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub page: PageId,
    pub certainty: Certainty,
    pub text: Untrusted,
}

/// Bornes communes au texte lu et au texte saisi. Une page muette ajoute un passage.
pub(crate) fn within_bounds(passages: &[Passage]) -> bool {
    passages.len() <= MAX_PASSAGES + MAX_PAGES
        && (passages.iter())
            .map(|passage| passage.text.0.len())
            .sum::<usize>()
            <= MAX_TEXT_BYTES
}

/// Texte d'un document, d'une seule origine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    /// À joindre à l'enregistrement suivant.
    pub version: i64,
    /// Pages modifiées depuis : le texte peut ne plus leur correspondre.
    pub outdated: bool,
    pub passages: Vec<Passage>,
}

/// Où en est le texte d'un document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Empty,
    /// Lu par une machine, ou écrit avant un changement des pages. Rien ne doit s'en
    /// servir avant la relecture de l'élève.
    ToVerify,
    Verified,
}

/// Les deux textes d'un document. L'un ne remplace jamais l'autre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Texts {
    pub extracted: Option<Transcript>,
    /// Saisi ou corrigé par l'élève.
    pub written: Option<Transcript>,
}

impl Texts {
    pub fn standing(&self) -> Standing {
        match (&self.written, &self.extracted) {
            (Some(written), _) if !written.outdated => Standing::Verified,
            (None, None) => Standing::Empty,
            _ => Standing::ToVerify,
        }
    }
}

impl Transcript {
    /// Pages à regarder en premier : un passage douteux ou illisible, ou aucun texte.
    pub fn doubtful<'a>(&self, document: &'a Document) -> Vec<&'a PageId> {
        let doubtful = |page: &&PageId| {
            let mut found = self.passages.iter().filter(|p| p.page == **page).peekable();
            found.peek().is_none() || found.any(|p| p.certainty != Certainty::Sure)
        };
        (document.pages.iter())
            .map(|page| &page.id)
            .filter(doubtful)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_are_kept_exactly_or_refused() {
        let zone = |x, y, w, h| Zone { x, y, w, h };
        let edit = PageEdit {
            crop: Some(zone(1, 2, 3, 4)),
            masks: vec![zone(0, 0, 10, 10)],
        };
        assert_eq!(PageEdit::decode(&edit.encode()), Some(edit.clone()));
        assert!(edit.fits(10, 10) && !edit.fits(9, 10));
        for bad in [zone(0, 0, 0, 1), zone(u32::MAX, 0, 2, 1), zone(5, 5, 6, 1)] {
            let edit = PageEdit {
                crop: None,
                masks: vec![bad],
            };
            assert!(!edit.fits(10, 10));
        }
        for bad in [
            "",
            "{}",
            r#"{"crop":null}"#,
            r#"{"crop":null,"masks":[[1,2,3]]}"#,
            r#"{"crop":null,"masks":[],"blur":[]}"#,
            r#"{"crop":null,"masks":[[-1,2,3,4]]}"#,
        ] {
            assert_eq!(PageEdit::decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn untrusted_text_loses_what_would_hide_it_and_never_shows_in_debug() {
        let text = Untrusted::new("a\u{202e}b\0c\nd\u{2066}");
        assert_eq!(text.as_untrusted(), "abc\nd");
        assert!(!format!("{text:?}").contains("abc"));
    }
}
