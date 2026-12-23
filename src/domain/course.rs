//! Matière → chapitre → cours daté → notions ordonnées.
use super::{
    profile::Invalid,
    program::text,
    subject::{SubjectId, spaced},
};
use chrono::NaiveDate;

/// Identifiant stable d'un chapitre, qui ne change pas avec son titre.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChapterId(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CourseId(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NotionId(String);

macro_rules! identifier {
    ($($name:ident),*) => {$(
        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    )*};
}
identifier!(ChapterId, CourseId, NotionId);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterDetails {
    pub title: String,
    pub description: Option<String>,
}

impl ChapterDetails {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
        }
    }

    pub fn normalized(self) -> Result<Self, Invalid> {
        let title = spaced(&self.title);
        if title.is_empty() {
            return Err(Invalid::EmptyChapterTitle);
        }
        Ok(Self {
            title,
            description: self.description.as_deref().and_then(text),
        })
    }
}

/// Ce qui a été appris un jour donné. Sans titre, le cours reprend celui de son
/// chapitre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourseDetails {
    pub title: Option<String>,
    pub description: Option<String>,
    pub date: NaiveDate,
    /// Jour où le cours doit être su, par exemple celui d'un contrôle.
    pub deadline: Option<NaiveDate>,
}

impl CourseDetails {
    pub fn new(date: NaiveDate) -> Self {
        Self {
            title: None,
            description: None,
            date,
            deadline: None,
        }
    }

    /// Un titre vide vaut un titre absent : aucune saisie n'est refusée ici.
    pub fn normalized(self) -> Self {
        Self {
            title: self
                .title
                .map(|title| spaced(&title))
                .filter(|title| !title.is_empty()),
            description: self.description.as_deref().and_then(text),
            date: self.date,
            deadline: self.deadline,
        }
    }

    /// Titre affiché et comparé.
    pub fn title_in<'a>(&'a self, chapter: &'a ChapterDetails) -> &'a str {
        self.title.as_deref().unwrap_or(&chapter.title)
    }
}

/// Élément d'un cours. La marquer difficile ne crée ni notion ni cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotionDetails {
    pub title: String,
    pub difficult: bool,
}

impl NotionDetails {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            difficult: false,
        }
    }

    pub fn normalized(self) -> Result<Self, Invalid> {
        let title = spaced(&self.title);
        if title.is_empty() {
            return Err(Invalid::EmptyNotionTitle);
        }
        Ok(Self { title, ..self })
    }
}

/// Les versions augmentent à chaque modification, pour refuser une écriture
/// périmée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub id: ChapterId,
    pub subject_id: SubjectId,
    pub version: i64,
    pub created_utc: i64,
    pub details: ChapterDetails,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Course {
    pub id: CourseId,
    pub chapter_id: ChapterId,
    /// Augmente aussi quand l'ordre des notions change.
    pub version: i64,
    pub created_utc: i64,
    pub details: CourseDetails,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notion {
    pub id: NotionId,
    pub course_id: CourseId,
    pub version: i64,
    pub created_utc: i64,
    pub details: NotionDetails,
}
