//! Cartes, fiches et paquets. Comme le reste de la session, seuls des appels aux cas
//! d'usage.
use super::{Catalog, Problem, Session};
use memora::{
    domain::{
        course::Notion,
        cycle::Target,
        review::ReviewId,
        subject::SubjectId,
        support::{Answer, Content, Deck, DeckId, Draft, Filter, Kind, Support, SupportId},
    },
    usecases::{courses, supports},
};

/// Une bibliothèque filtrée, et de quoi nommer ce qu'elle montre.
pub struct Library {
    pub catalog: Catalog,
    /// Notions de tous les cours.
    pub notions: Vec<Notion>,
    /// Paquets de toutes les matières.
    pub decks: Vec<Deck>,
    pub supports: Vec<Support>,
}

impl Session {
    pub fn library(&self, kind: Kind, filter: &Filter) -> Result<Library, Problem> {
        let owner = self.owner()?;
        let catalog = self.catalog()?;
        let mut notions = Vec::new();
        let chapters = catalog.iter().flat_map(|(_, chapters)| chapters);
        for course in chapters.flat_map(|(_, courses)| courses) {
            notions.extend(courses::notions(&self.store, owner, &course.id)?);
        }
        Ok(Library {
            catalog,
            notions,
            decks: supports::decks(&self.store, owner, None)?,
            supports: supports::library(&self.store, owner, kind, filter)?,
        })
    }

    /// Cartes et fiches d'un J, refusées tant qu'un J du chapitre attend son score.
    pub fn review_supports(&self, review: &ReviewId) -> Result<Vec<Support>, Problem> {
        supports::for_review(&self.store, self.owner()?, review, self.now())
    }

    pub fn support(&self, id: &SupportId) -> Result<Support, Problem> {
        supports::support(&self.store, self.owner()?, id)
    }

    /// Verso ou solutions : à n'appeler que lorsque l'élève demande à les voir.
    pub fn reveal(&self, id: &SupportId) -> Result<Answer, Problem> {
        supports::reveal(&self.store, self.owner()?, id)
    }

    pub fn create_support(&self, draft: Draft) -> Result<Support, Problem> {
        supports::create(&self.store, self.owner()?, draft)
    }

    pub fn edit_support(
        &self,
        id: &SupportId,
        version: i64,
        content: Content,
    ) -> Result<Support, Problem> {
        supports::edit(&self.store, self.owner()?, id, version, content)
    }

    pub fn create_deck(&self, subject: &SubjectId, name: &str) -> Result<Deck, Problem> {
        supports::create_deck(&self.store, self.owner()?, subject, name)
    }

    pub fn place_card(&self, id: &SupportId, deck: Option<&DeckId>) -> Result<Support, Problem> {
        supports::place(&self.store, self.owner()?, id, deck)
    }

    /// Pose ou retire une seule liaison.
    pub fn link(&self, id: &SupportId, target: &Target, linked: bool) -> Result<Support, Problem> {
        let owner = self.owner()?;
        if linked {
            supports::attach(&self.store, owner, id, target)
        } else {
            supports::detach(&self.store, owner, id, target)
        }
    }
}
