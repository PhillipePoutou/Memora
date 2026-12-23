//! Saisie rapide d'un cours : un brouillon en mémoire, créé d'un bloc avec son J0.
use super::{
    course::{ChapterDetails, ChapterId, Course, CourseDetails, NotionDetails},
    cycle::Cycle,
    profile::Invalid,
    subject::SubjectId,
};

/// Identifie une saisie : la soumettre deux fois ne crée rien de plus.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RequestKey(String);

impl RequestKey {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChapterChoice {
    Existing(ChapterId),
    /// Titre saisi : le chapitre de la matière qui le porte, sinon un nouveau.
    Titled(String),
}

/// Formulaire « Nouveau J ». Seuls la matière et le chapitre sont à renseigner.
/// Rien n'est enregistré avant sa soumission : l'abandonner suffit à l'annuler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCourse {
    pub key: RequestKey,
    pub subject: Option<SubjectId>,
    pub chapter: ChapterChoice,
    /// Sa date est aussi le jour J0.
    pub course: CourseDetails,
    pub notions: Vec<NotionDetails>,
}

impl NewCourse {
    /// Met les textes au propre et refuse une saisie incomplète.
    pub fn normalized(self) -> Result<Self, Invalid> {
        if self.subject.is_none() {
            return Err(Invalid::MissingSubject);
        }
        let chapter = match self.chapter {
            ChapterChoice::Titled(title) => {
                ChapterChoice::Titled(ChapterDetails::new(title).normalized()?.title)
            }
            existing => existing,
        };
        Ok(Self {
            chapter,
            course: self.course.normalized(),
            notions: self
                .notions
                .into_iter()
                .map(NotionDetails::normalized)
                .collect::<Result<_, _>>()?,
            ..self
        })
    }
}

/// Le cours et son J0, créés ensemble.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedCourse {
    pub course: Course,
    pub cycle: Cycle,
}
