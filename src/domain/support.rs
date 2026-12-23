//! Supports de révision saisis à la main : cartes, fiches mémo et paquets.
//!
//! Ni le verso d'une carte ni les solutions d'un texte à trous ne figurent dans ce
//! qu'une lecture montre : ils se demandent à part, quand l'élève les révèle.
use super::{
    cycle::Target,
    profile::Invalid,
    program::text,
    subject::{SubjectId, spaced},
};
use std::{fmt, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SupportId(String);

impl SupportId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeckId(String);

impl DeckId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Les deux bibliothèques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Card,
    Sheet,
}

/// Morceau d'un texte à trous. Mis bout à bout, les morceaux redonnent le texte
/// saisi, au caractère près.
#[derive(Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    /// Fragment masqué : une solution.
    Hidden(String),
}

/// La solution reste hors des messages de mise au point.
impl fmt::Debug for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => f.debug_tuple("Text").field(text).finish(),
            Self::Hidden(_) => f.write_str("Hidden(..)"),
        }
    }
}

/// Morceau d'un texte à trous avant révélation : un trou ne dit rien de ce qu'il
/// cache, pas même sa longueur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Gap,
}

/// Ce que la révélation d'une carte découvre.
#[derive(Clone, PartialEq, Eq)]
pub enum Answer {
    /// Verso d'une carte recto/verso.
    Back(String),
    /// Texte à trous entier, solutions comprises.
    Cloze(Vec<Segment>),
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Back(_) => f.write_str("Back(..)"),
            Self::Cloze(segments) => f.debug_tuple("Cloze").field(segments).finish(),
        }
    }
}

/// Texte entier et octets qu'occupent les fragments masqués.
pub(crate) fn layout(segments: &[Segment]) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut gaps = Vec::new();
    for segment in segments {
        match segment {
            Segment::Text(part) => text.push_str(part),
            Segment::Hidden(part) => {
                gaps.push(text.len()..text.len() + part.len());
                text.push_str(part);
            }
        }
    }
    (text, gaps)
}

/// Inverse de [`layout`]. Rien si les octets ne découpent pas ce texte. Les trous
/// se lisent un à un : le premier faux arrête tout.
pub(crate) fn cut(
    text: &str,
    gaps: impl IntoIterator<Item = Option<Range<usize>>>,
) -> Option<Vec<Segment>> {
    let mut segments = Vec::new();
    cut_with(text, gaps, |piece, hidden| {
        let piece = piece.to_owned();
        segments.push(if hidden {
            Segment::Hidden(piece)
        } else {
            Segment::Text(piece)
        });
    })?;
    Some(segments)
}

/// [`cut`] sans rien construire : chaque morceau est montré à `each`, avec vrai
/// pour un trou.
pub(crate) fn cut_with(
    text: &str,
    gaps: impl IntoIterator<Item = Option<Range<usize>>>,
    mut each: impl FnMut(&str, bool),
) -> Option<()> {
    let mut done = 0;
    for gap in gaps {
        let gap = gap?;
        let before = text.get(done..gap.start)?;
        let hidden = text.get(gap.clone()).filter(|hidden| !hidden.is_empty())?;
        if !before.is_empty() {
            each(before, false);
        }
        each(hidden, true);
        done = gap.end;
    }
    let rest = text.get(done..)?;
    if !rest.is_empty() {
        each(rest, false);
    }
    Some(())
}

/// Contrôle d'un texte à trous. Rien n'est retiré ni recomposé : la mise en page
/// est celle de la saisie. Seuls les morceaux voisins non masqués sont réunis.
fn checked(segments: Vec<Segment>) -> Result<Vec<Segment>, Invalid> {
    let (text, gaps) = layout(&segments);
    if gaps.is_empty() {
        return Err(Invalid::NoGap);
    }
    if gaps.iter().any(|gap| visible(&text[gap.clone()]).is_none()) {
        return Err(Invalid::EmptyGap);
    }
    // Un bord de trou au milieu d'un caractère composé en masquerait un morceau.
    let mut boundaries: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
    boundaries.push(text.len());
    if gaps
        .iter()
        .flat_map(|gap| [gap.start, gap.end])
        .any(|edge| boundaries.binary_search(&edge).is_err())
    {
        return Err(Invalid::SplitCharacter);
    }
    cut(&text, gaps.into_iter().map(Some)).ok_or(Invalid::SplitCharacter)
}

/// Rédaction saisie par l'élève.
#[derive(Clone, PartialEq, Eq)]
pub enum Content {
    Card {
        front: String,
        back: String,
    },
    /// Carte en texte à trous.
    Cloze {
        segments: Vec<Segment>,
    },
    Sheet {
        title: String,
        body: String,
    },
}

impl Content {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Card { .. } | Self::Cloze { .. } => Kind::Card,
            Self::Sheet { .. } => Kind::Sheet,
        }
    }

    /// Recto, titre et textes sans espaces autour ; les retours à la ligne
    /// intérieurs sont gardés. Aucun n'est facultatif. Un texte à trous est gardé
    /// tel quel : il lui faut au moins un trou, et rien de vide à découvrir.
    pub fn normalized(self) -> Result<Self, Invalid> {
        Ok(match self {
            Self::Card { front, back } => Self::Card {
                front: visible(&front).ok_or(Invalid::EmptyCardFront)?,
                back: visible(&back).ok_or(Invalid::EmptyCardBack)?,
            },
            Self::Cloze { segments } => Self::Cloze {
                segments: checked(segments)?,
            },
            Self::Sheet { title, body } => {
                let title = spaced(&title);
                if title.is_empty() {
                    return Err(Invalid::EmptySheetTitle);
                }
                Self::Sheet {
                    title,
                    body: visible(&body).ok_or(Invalid::EmptySheetBody)?,
                }
            }
        })
    }
}

/// Texte sans espaces autour, ou rien s'il ne montre aucun caractère.
fn visible(value: &str) -> Option<String> {
    text(value).filter(|value| !spaced(value).is_empty())
}

/// Le verso reste hors des messages de mise au point.
impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Card { front, .. } => f
                .debug_struct("Card")
                .field("front", front)
                .finish_non_exhaustive(),
            Self::Cloze { segments } => {
                f.debug_struct("Cloze").field("segments", segments).finish()
            }
            Self::Sheet { title, body } => f
                .debug_struct("Sheet")
                .field("title", title)
                .field("body", body)
                .finish(),
        }
    }
}

/// Ce qu'une lecture montre : d'une carte, son seul recto ou son texte troué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Face {
    Card { front: String },
    Cloze { pieces: Vec<Piece> },
    Sheet { title: String, body: String },
}

/// Saisie d'un nouveau support.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub subject_id: SubjectId,
    /// Paquet de la même matière, pour une carte seulement.
    pub deck_id: Option<DeckId>,
    pub content: Content,
    /// Chapitres, cours et notions de la même matière.
    pub links: Vec<Target>,
}

impl Draft {
    pub fn normalized(self) -> Result<Self, Invalid> {
        let content = self.content.normalized()?;
        if self.deck_id.is_some() && content.kind() != Kind::Card {
            return Err(Invalid::NotACard);
        }
        Ok(Self { content, ..self })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Support {
    pub id: SupportId,
    pub subject_id: SubjectId,
    pub deck_id: Option<DeckId>,
    /// Numéro de la rédaction, à joindre à la suivante. Lier ou ranger le
    /// support ne le change pas.
    pub version: i64,
    pub created_utc: i64,
    pub face: Face,
    /// Liaisons directes, par ordre d'ajout.
    pub links: Vec<Target>,
}

/// Rédaction passée ou courante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub version: i64,
    pub created_utc: i64,
    pub face: Face,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deck {
    pub id: DeckId,
    pub subject_id: SubjectId,
    pub version: i64,
    pub created_utc: i64,
    pub name: String,
}

/// Filtres d'une bibliothèque, cumulés. Vide, elle montre tout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub subject: Option<SubjectId>,
    /// Chapitre, cours ou notion, avec ce qu'il contient.
    pub within: Option<Target>,
    pub deck: Option<DeckId>,
}
