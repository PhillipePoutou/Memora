//! Saisie groupée : plusieurs formulaires « Nouveau J », confirmés un à un.
//! Les lignes vivent en mémoire ; abandonner celles qui ne sont pas créées suffit à les annuler.
use super::new_course::{CreatedCourse, NewCourse};

/// Une ligne proposée. Chacune porte sa propre clé de soumission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub form: NewCourse,
    /// L'élève a confirmé cette ligne. Sans cela, rien n'est créé.
    pub confirmed: bool,
    /// Le cours et son J0 une fois créés : la ligne n'est alors plus soumise.
    pub created: Option<CreatedCourse>,
}

impl Line {
    /// Ligne à confirmer, d'après un brouillon de saisie ou une suggestion.
    pub fn new(form: NewCourse) -> Self {
        Self {
            form,
            confirmed: false,
            created: None,
        }
    }
}
