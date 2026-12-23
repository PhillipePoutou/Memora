//! Supports de révision saisis à la main : cartes, fiches mémo et paquets.
//!
//! Le verso d'une carte ne figure dans aucun de ces objets : il se demande à part,
//! quand l'élève le révèle.
use super::{
    cycle::Target,
    profile::Invalid,
    program::text,
    subject::{SubjectId, spaced},
};
use std::fmt;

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

/// Rédaction saisie par l'élève.
#[derive(Clone, PartialEq, Eq)]
pub enum Content {
    Card { front: String, back: String },
    Sheet { title: String, body: String },
}

impl Content {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Card { .. } => Kind::Card,
            Self::Sheet { .. } => Kind::Sheet,
        }
    }

    /// Recto, titre et textes sans espaces autour ; les retours à la ligne
    /// intérieurs sont gardés. Aucun n'est facultatif.
    pub fn normalized(self) -> Result<Self, Invalid> {
        Ok(match self {
            Self::Card { front, back } => Self::Card {
                front: visible(&front).ok_or(Invalid::EmptyCardFront)?,
                back: visible(&back).ok_or(Invalid::EmptyCardBack)?,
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
            Self::Sheet { title, body } => f
                .debug_struct("Sheet")
                .field("title", title)
                .field("body", body)
                .finish(),
        }
    }
}

/// Ce qu'une lecture montre : d'une carte, son seul recto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Face {
    Card { front: String },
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
