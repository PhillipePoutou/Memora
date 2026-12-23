//! Photo du cahier (MJ-IA-002) : proposer un brouillon depuis le texte d'un document,
//! le corriger, puis l'accepter ou l'abandonner.
//!
//! Seul [`accept`] crée un cours, et il passe par la saisie rapide
//! ([`new_course::submit`]). La clé du brouillon rend une seconde validation sans
//! effet, même après un arrêt brutal. Tout reste sur l'appareil.
use super::{
    Error,
    courses::{self, Courses, Write, written},
    documents::Documents,
    new_course::{self, NewCourses},
    profiles::{self, Profiles},
    subjects::{self, Subjects},
};
use crate::domain::{
    course::{ChapterDetails, Course},
    course_draft::{self, CourseDraft, Doubt, DraftForm, LIFETIME_SECONDS},
    document::DocumentId,
    new_course::{ChapterChoice, CreatedCourse, RequestKey},
    profile::{Invalid, ProfileId},
    subject::name_key,
};

/// Stockage des brouillons, un par document au plus. Chaque accès porte le profil
/// propriétaire.
pub trait CourseDrafts {
    type Error;

    /// Efface les brouillons de ce profil inchangés depuis `before_utc` compris.
    fn purge_drafts(&self, owner: &ProfileId, before_utc: i64) -> Result<(), Self::Error>;
    /// Enregistre un premier brouillon. S'il y en a déjà un, le rend sans rien écrire.
    /// `Missing` si le document n'existe pas.
    fn insert_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        key: &RequestKey,
        form: &DraftForm,
        doubts: &[Doubt],
        now_utc: i64,
    ) -> Result<Write<CourseDraft>, Self::Error>;
    fn load_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Option<CourseDraft>, Self::Error>;
    /// Refusé si le brouillon est accepté.
    fn save_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        version: i64,
        form: &DraftForm,
        now_utc: i64,
    ) -> Result<Write<CourseDraft>, Self::Error>;
    /// Faux s'il n'y avait pas de brouillon.
    fn delete_draft(&self, owner: &ProfileId, document: &DocumentId) -> Result<bool, Self::Error>;
}

fn purge<S: CourseDrafts>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    (store.purge_drafts(owner, now_utc - LIFETIME_SECONDS)).map_err(Error::Storage)
}

/// Brouillon en cours du document, s'il y en a un. Efface d'abord les abandonnés : un
/// client l'appelle aussi au lancement, pour chaque document.
pub fn open<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<Option<CourseDraft>, Error<E>>
where
    S: CourseDrafts<Error = E> + Documents<Error = E>,
{
    purge(store, owner, now_utc)?;
    // Le document d'un autre est introuvable, pas seulement sans brouillon.
    (store.load_document(owner, document))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    store.load_draft(owner, document).map_err(Error::Storage)
}

/// Propose un brouillon depuis le texte à jour du document : celui de l'élève, sinon
/// celui de l'analyse. Un brouillon déjà là est rendu tel quel, corrections comprises.
pub fn propose<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<CourseDraft, Error<E>>
where
    S: CourseDrafts<Error = E>
        + Documents<Error = E>
        + NewCourses<Error = E>
        + Profiles<Error = E>
        + Subjects<Error = E>,
{
    if let Some(draft) = open(store, owner, document, now_utc)? {
        return Ok(draft);
    }
    let texts = (store.load_texts(owner, document))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    let text = [texts.written, texts.extracted]
        .into_iter()
        .flatten()
        .find(|text| !text.outdated)
        .ok_or(Error::Invalid(Invalid::NoDocumentText))?;
    let today = profiles::today(store, owner, now_utc)?;
    let known = subjects::list(store, owner)?;
    let form = course_draft::propose(&text.passages, &known, today);
    let key = store.new_request_key().map_err(Error::Storage)?;
    let doubts = course_draft::doubts(&text.passages);
    written(store.insert_draft(owner, document, &key, &form, &doubts, now_utc))
}

/// Remplace le contenu du brouillon : corriger un champ, retirer une notion mal lue,
/// rattacher à une matière existante. `version` est celle du brouillon ouvert.
pub fn edit<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    version: i64,
    form: DraftForm,
    now_utc: i64,
) -> Result<CourseDraft, Error<E>>
where
    S: CourseDrafts<Error = E> + Subjects<Error = E>,
{
    purge(store, owner, now_utc)?;
    if let Some(subject) = &form.subject {
        subjects::get(store, owner, subject)?;
    }
    written(store.save_draft(owner, document, version, &form, now_utc))
}

/// Abandonne le brouillon. Aucun cours ni J n'est créé, et un cours déjà accepté
/// reste. Faux s'il n'y avait rien à abandonner.
pub fn discard<S: CourseDrafts>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<bool, Error<S::Error>> {
    store.delete_draft(owner, document).map_err(Error::Storage)
}

/// Cours de la matière choisie qui portent déjà le titre du brouillon, quelle que soit
/// leur date.
fn same_courses<S: Courses>(
    store: &S,
    owner: &ProfileId,
    form: &DraftForm,
) -> Result<Vec<Course>, Error<S::Error>> {
    let Some(subject) = &form.subject else {
        return Ok(Vec::new());
    };
    let chapters = courses::chapters(store, owner, subject)?;
    let chapter_title = match &form.chapter {
        ChapterChoice::Titled(title) => title,
        ChapterChoice::Existing(id) => chapters
            .iter()
            .find(|chapter| chapter.id == *id)
            .map(|chapter| &chapter.details.title)
            .ok_or(Error::NotFound)?,
    };
    let draft = ChapterDetails::new(chapter_title.as_str());
    let course = form.course.clone().normalized();
    let wanted = name_key(course.title_in(&draft));
    let mut found = Vec::new();
    for chapter in &chapters {
        let same = courses::courses(store, owner, &chapter.id)?;
        found.extend(
            (same.into_iter())
                .filter(|course| name_key(course.details.title_in(&chapter.details)) == wanted),
        );
    }
    Ok(found)
}

/// Cours déjà présents qui ressemblent au brouillon, à montrer avant de l'accepter.
/// Vide une fois accepté.
pub fn duplicates<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<Vec<Course>, Error<E>>
where
    S: CourseDrafts<Error = E> + Courses<Error = E> + Documents<Error = E>,
{
    let draft = open(store, owner, document, now_utc)?.ok_or(Error::NotFound)?;
    if draft.accepted {
        return Ok(Vec::new());
    }
    same_courses(store, owner, &draft.form)
}

/// Crée le cours, ses notions et son J0 depuis le brouillon tel qu'enregistré.
/// `despite_duplicates` confirme après avoir montré [`duplicates`]. Sur un brouillon
/// déjà accepté, rend le même cours et le même J0 sans rien écrire.
pub fn accept<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    version: i64,
    despite_duplicates: bool,
    now_utc: i64,
) -> Result<CreatedCourse, Error<E>>
where
    S: CourseDrafts<Error = E> + Courses<Error = E> + Documents<Error = E> + NewCourses<Error = E>,
{
    let draft = open(store, owner, document, now_utc)?.ok_or(Error::NotFound)?;
    if !draft.accepted {
        if draft.version != version {
            return Err(Error::Conflict);
        }
        if !despite_duplicates && !same_courses(store, owner, &draft.form)?.is_empty() {
            return Err(Error::Invalid(Invalid::PossibleDuplicate));
        }
    }
    new_course::submit(store, owner, draft.new_course())
}
