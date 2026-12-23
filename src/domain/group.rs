//! Groupement par chapitre (MJ-ALGO-004) : une bulle, une section par J.
//!
//! Le groupement ne change rien aux J : chacun garde son score, sa checklist, son
//! seuil, sa suite et sa transaction. Il n'est pas enregistré, mais recalculé à
//! partir des J dus.
use super::{course::ChapterId, priority::Item, review::Session};
use chrono::NaiveDate;

/// Les J d'un même chapitre à faire le même jour, dans un même profil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub chapter: ChapterId,
    /// Jour où ils sont à faire. Un J en retard est à faire le jour même, sa date
    /// prévue restant dans son `Item`.
    pub date: NaiveDate,
    /// Jamais vide, le plus prioritaire en tête.
    pub items: Vec<Item>,
}

impl Group {
    /// Nombre de cycles regroupés : chacun compte pour une révision dans la
    /// charge (#13, #17).
    pub fn cycles(&self) -> usize {
        self.items.len()
    }
}

/// Regroupe les J à faire le jour `date`, sans changer leur ordre : un groupe
/// prend la place de son J le plus prioritaire.
pub fn by_chapter(date: NaiveDate, items: Vec<Item>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for item in items {
        match groups.iter_mut().find(|g| g.chapter == item.chapter) {
            Some(group) => group.items.push(item),
            None => groups.push(Group {
                chapter: item.chapter.clone(),
                date,
                items: vec![item],
            }),
        }
    }
    groups
}

/// Séances des J d'un groupe. Tant qu'un score manque, aucune section ne porte sa
/// checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSession {
    pub chapter: ChapterId,
    /// Une séance par cycle, dans l'ordre du groupe. Jamais vide.
    pub sections: Vec<Session>,
}

impl GroupSession {
    /// Rassemble les séances d'un groupe et retire les checklists s'il manque un
    /// score.
    pub fn new(chapter: ChapterId, mut sections: Vec<Session>) -> Self {
        if sections.iter().any(|s| s.review.score.is_none()) {
            for section in &mut sections {
                section.review.items.clear();
            }
        }
        Self { chapter, sections }
    }

    /// Tous les scores sont recueillis : le contenu commun peut être révélé.
    pub fn all_scored(&self) -> bool {
        self.sections.iter().all(|s| s.review.score.is_some())
    }

    /// Nombre de cycles encore regroupés.
    pub fn cycles(&self) -> usize {
        self.sections.len()
    }
}
