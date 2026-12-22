//! Lecture facultative des données scolaires (MJ-SYNC-001).
//!
//! Le reste du cœur ne dépend pas de ce module : sans fournisseur, la saisie
//! manuelle ne change pas. Voir `docs/audit-pronote.md`.
//!
//! Chaque lecture a trois issues à ne pas confondre :
//! - `Ok(Reading::Available(..))` : la source a répondu, la liste peut être vide ;
//! - `Ok(Reading::Unavailable(..))` : la source ne fournit pas ce champ ;
//! - `Err(..)` : la lecture a échoué, on ne sait rien de nouveau.
//!
//! Seule une liste `Available` renseigne sur le contenu de la source. Aucune des
//! deux autres issues ne doit faire effacer ou modifier une donnée locale.
//!
//! Les dates sont civiles (`AAAA-MM-JJ`), les heures locales (`HH:MM`), les
//! bornes `from` et `to` sont incluses. Aucun identifiant de connexion ne passe
//! par cette interface : l'authentification appartient au fournisseur.

use std::time::Duration;

mod fake;
pub use fake::FakeSource;

#[derive(Clone, Debug, PartialEq)]
pub enum Reading<T> {
    Available(Vec<T>),
    Unavailable(Unavailable),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// Aucun fournisseur configuré : mode manuel.
    NoProvider,
    /// Le fournisseur ne sait pas lire ce champ.
    NotSupported,
    /// Le fournisseur sait le lire, mais l'établissement ne le publie pas.
    NotShared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// Réseau, délai dépassé, maintenance ou quota : réessayer plus tard,
    /// après `retry_after` si la source l'indique.
    Transient { retry_after: Option<Duration> },
    /// Session expirée, révoquée ou refusée : demander à l'élève de se
    /// reconnecter, sans réessai automatique.
    Unauthorized,
    /// Réponse incomprise (version ou format modifié) : ne rien importer,
    /// sans réessai automatique.
    Incompatible,
}

pub type Read<T> = Result<Reading<T>, ReadError>;

#[derive(Clone, Debug, PartialEq)]
pub struct Subject {
    pub external_id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lesson {
    pub external_id: String,
    pub subject_id: Option<String>,
    pub date: String,
    pub start: String,
    pub end: String,
    /// `None` : la source ne permet pas de le savoir.
    pub cancelled: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Homework {
    pub external_id: String,
    pub subject_id: Option<String>,
    pub due: String,
    pub description: String,
}

/// Contrôle annoncé.
#[derive(Clone, Debug, PartialEq)]
pub struct Test {
    pub external_id: String,
    pub subject_id: Option<String>,
    pub date: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Points {
        value: f64,
        out_of: f64,
    },
    /// Mention non numérique (absent, non noté…), jamais comptée comme zéro.
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grade {
    pub external_id: String,
    pub subject_id: Option<String>,
    pub date: String,
    pub mark: Mark,
    pub coefficient: Option<f64>,
}

/// Moyenne publiée par la source, jamais recalculée.
#[derive(Clone, Debug, PartialEq)]
pub struct Average {
    pub subject_id: Option<String>,
    pub mark: Mark,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeacherAbsence {
    pub external_id: String,
    pub subject_id: Option<String>,
    pub date: String,
}

/// Port de lecture seule. Les annulations sont portées par [`Lesson::cancelled`].
pub trait SchoolSource {
    fn subjects(&self) -> Read<Subject>;
    fn lessons(&self, from: &str, to: &str) -> Read<Lesson>;
    /// Filtre sur la date de rendu.
    fn homework(&self, from: &str, to: &str) -> Read<Homework>;
    fn tests(&self, from: &str, to: &str) -> Read<Test>;
    fn grades(&self, from: &str, to: &str) -> Read<Grade>;
    /// Moyennes de la période scolaire en cours.
    fn averages(&self) -> Read<Average>;
    fn teacher_absences(&self, from: &str, to: &str) -> Read<TeacherAbsence>;
}

/// `None` représente le mode manuel.
impl<S: SchoolSource> SchoolSource for Option<S> {
    fn subjects(&self) -> Read<Subject> {
        self.as_ref().map_or_else(manual, S::subjects)
    }
    fn lessons(&self, from: &str, to: &str) -> Read<Lesson> {
        self.as_ref().map_or_else(manual, |s| s.lessons(from, to))
    }
    fn homework(&self, from: &str, to: &str) -> Read<Homework> {
        self.as_ref().map_or_else(manual, |s| s.homework(from, to))
    }
    fn tests(&self, from: &str, to: &str) -> Read<Test> {
        self.as_ref().map_or_else(manual, |s| s.tests(from, to))
    }
    fn grades(&self, from: &str, to: &str) -> Read<Grade> {
        self.as_ref().map_or_else(manual, |s| s.grades(from, to))
    }
    fn averages(&self) -> Read<Average> {
        self.as_ref().map_or_else(manual, S::averages)
    }
    fn teacher_absences(&self, from: &str, to: &str) -> Read<TeacherAbsence> {
        self.as_ref()
            .map_or_else(manual, |s| s.teacher_absences(from, to))
    }
}

fn manual<T>() -> Read<T> {
    Ok(Reading::Unavailable(Unavailable::NoProvider))
}
