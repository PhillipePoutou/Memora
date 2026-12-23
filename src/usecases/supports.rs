//! Cartes, fiches et paquets : saisie, bibliothèques, révélation et accès depuis un J.
//!
//! Rien ici n'écrit dans un cours, un cycle, une séance ou un résultat.
use super::{
    Error,
    courses::{self, Write},
    group::{self, Groups},
    profiles::Profiles,
};
use crate::domain::{
    cycle::Target,
    profile::{Invalid, ProfileId},
    review::ReviewId,
    subject::{SubjectId, spaced},
    support::{Answer, Content, Deck, DeckId, Draft, Filter, Kind, Revision, Support, SupportId},
};

/// Stockage des supports. Chaque écriture est atomique et porte le profil
/// propriétaire : ce qui appartient à un autre est introuvable.
pub trait Supports {
    type Error;

    fn insert_deck(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        name: &str,
    ) -> Result<Write<Deck>, Self::Error>;
    /// Par ordre de création. `None` si le profil ou la matière n'existe pas.
    fn list_decks(
        &self,
        owner: &ProfileId,
        subject: Option<&SubjectId>,
    ) -> Result<Option<Vec<Deck>>, Self::Error>;
    fn rename_deck(
        &self,
        owner: &ProfileId,
        id: &DeckId,
        version: i64,
        name: &str,
    ) -> Result<Write<Deck>, Self::Error>;
    /// Retire le paquet, jamais ses cartes.
    fn delete_deck(
        &self,
        owner: &ProfileId,
        id: &DeckId,
        version: i64,
    ) -> Result<Write<()>, Self::Error>;

    fn insert_support(
        &self,
        owner: &ProfileId,
        draft: &Draft,
    ) -> Result<Write<Support>, Self::Error>;
    fn load_support(
        &self,
        owner: &ProfileId,
        id: &SupportId,
    ) -> Result<Option<Support>, Self::Error>;
    /// Ajoute une rédaction. La même deux fois de suite n'en ajoute pas.
    fn update_support(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: i64,
        content: &Content,
    ) -> Result<Write<Support>, Self::Error>;
    /// Range une carte dans un paquet, ou l'en sort (`None`).
    fn place_card(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        deck: Option<&DeckId>,
    ) -> Result<Write<Support>, Self::Error>;
    /// Pose (`linked`) ou retire une liaison, sans toucher aux autres.
    fn set_link(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        target: &Target,
        linked: bool,
    ) -> Result<Write<Support>, Self::Error>;
    /// Retire le support, ses rédactions et ses liaisons, rien d'autre.
    fn delete_support(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: i64,
    ) -> Result<Write<()>, Self::Error>;
    /// Par ordre de création. `None` si le profil, ou un objet cité par le
    /// filtre, n'existe pas.
    fn list_supports(
        &self,
        owner: &ProfileId,
        kind: Kind,
        filter: &Filter,
    ) -> Result<Option<Vec<Support>>, Self::Error>;
    /// Supports de la cible d'une séance, refusés avant son score.
    fn review_supports(
        &self,
        owner: &ProfileId,
        review: &ReviewId,
    ) -> Result<Write<Vec<Support>>, Self::Error>;
    /// De la première à la courante.
    fn list_revisions(
        &self,
        owner: &ProfileId,
        id: &SupportId,
    ) -> Result<Option<Vec<Revision>>, Self::Error>;
    /// Verso ou solutions d'une rédaction, la courante sans numéro. `None` pour
    /// une fiche.
    fn load_answer(
        &self,
        owner: &ProfileId,
        id: &SupportId,
        version: Option<i64>,
    ) -> Result<Option<Answer>, Self::Error>;
}

fn found<T, E>(read: Result<Option<T>, E>) -> Result<T, Error<E>> {
    read.map_err(Error::Storage)?.ok_or(Error::NotFound)
}

fn deck_name<E>(name: &str) -> Result<String, Error<E>> {
    let name = spaced(name);
    if name.is_empty() {
        return Err(Error::Invalid(Invalid::EmptyDeckName));
    }
    Ok(name)
}

pub fn create_deck<S: Supports>(
    store: &S,
    owner: &ProfileId,
    subject: &SubjectId,
    name: &str,
) -> Result<Deck, Error<S::Error>> {
    let name = deck_name(name)?;
    courses::written(store.insert_deck(owner, subject, &name))
}

pub fn decks<S: Supports>(
    store: &S,
    owner: &ProfileId,
    subject: Option<&SubjectId>,
) -> Result<Vec<Deck>, Error<S::Error>> {
    found(store.list_decks(owner, subject))
}

pub fn rename_deck<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &DeckId,
    version: i64,
    name: &str,
) -> Result<Deck, Error<S::Error>> {
    let name = deck_name(name)?;
    courses::written(store.rename_deck(owner, id, version, &name))
}

pub fn delete_deck<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &DeckId,
    version: i64,
) -> Result<(), Error<S::Error>> {
    courses::written(store.delete_deck(owner, id, version))
}

pub fn create<S: Supports>(
    store: &S,
    owner: &ProfileId,
    draft: Draft,
) -> Result<Support, Error<S::Error>> {
    let draft = draft.normalized().map_err(Error::Invalid)?;
    courses::written(store.insert_support(owner, &draft))
}

pub fn support<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
) -> Result<Support, Error<S::Error>> {
    found(store.load_support(owner, id))
}

/// Réécrit une carte ou une fiche. `version` est celle du support affiché.
pub fn edit<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    version: i64,
    content: Content,
) -> Result<Support, Error<S::Error>> {
    let content = content.normalized().map_err(Error::Invalid)?;
    courses::written(store.update_support(owner, id, version, &content))
}

pub fn place<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    deck: Option<&DeckId>,
) -> Result<Support, Error<S::Error>> {
    courses::written(store.place_card(owner, id, deck))
}

pub fn attach<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    target: &Target,
) -> Result<Support, Error<S::Error>> {
    courses::written(store.set_link(owner, id, target, true))
}

/// Retire une seule liaison : le support reste dans sa bibliothèque.
pub fn detach<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    target: &Target,
) -> Result<Support, Error<S::Error>> {
    courses::written(store.set_link(owner, id, target, false))
}

pub fn delete<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    version: i64,
) -> Result<(), Error<S::Error>> {
    courses::written(store.delete_support(owner, id, version))
}

/// Bibliothèque des cartes ou des fiches. Celle d'un cours se lit en filtrant
/// sur lui.
pub fn library<S: Supports>(
    store: &S,
    owner: &ProfileId,
    kind: Kind,
    filter: &Filter,
) -> Result<Vec<Support>, Error<S::Error>> {
    found(store.list_supports(owner, kind, filter))
}

/// Cartes et fiches proposées dans un J, après l'auto-évaluation de tous les J de
/// son chapitre dus au jour du profil à l'instant `now_utc` (#16) : sinon
/// `MissingRecallScore`. La séance n'est pas modifiée : la reprendre rend son score
/// et ses cases.
pub fn for_review<S, E>(
    store: &S,
    owner: &ProfileId,
    review: &ReviewId,
    now_utc: i64,
) -> Result<Vec<Support>, Error<E>>
where
    S: Supports<Error = E> + Groups<Error = E> + Profiles<Error = E>,
{
    let supports = courses::written(store.review_supports(owner, review))?;
    if !group::scores_complete(store, owner, review, now_utc)? {
        return Err(Error::Invalid(Invalid::MissingRecallScore));
    }
    Ok(supports)
}

pub fn history<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
) -> Result<Vec<Revision>, Error<S::Error>> {
    found(store.list_revisions(owner, id))
}

/// Verso d'une carte ou solutions de son texte à trous, à n'appeler que lorsque
/// l'élève demande à les voir, ou à corriger la carte. Rien n'est écrit : aucun J
/// n'est validé.
pub fn reveal<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
) -> Result<Answer, Error<S::Error>> {
    found(store.load_answer(owner, id, None))
}

/// Verso ou solutions d'une rédaction de l'historique.
pub fn reveal_revision<S: Supports>(
    store: &S,
    owner: &ProfileId,
    id: &SupportId,
    version: i64,
) -> Result<Answer, Error<S::Error>> {
    found(store.load_answer(owner, id, Some(version)))
}
