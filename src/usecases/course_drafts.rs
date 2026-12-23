//! Photo du cahier (MJ-IA-002) : proposer un brouillon depuis le texte d'un document,
//! le corriger, puis l'accepter ou l'abandonner.
//!
//! Seul [`accept`] crée un cours, avec les contrôles et l'écriture de la saisie rapide
//! ([`new_course`]). La clé du brouillon rend une seconde validation sans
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
    course::Course,
    course_draft::{self, CourseDraft, Doubt, DraftForm, LIFETIME_SECONDS, Seen},
    document::DocumentId,
    new_course::{ChapterChoice, CreatedCourse, NewCourse, RequestKey},
    profile::{Invalid, ProfileId},
};

/// Premier brouillon, tiré du document à `content_version`.
pub struct FirstDraft {
    pub content_version: i64,
    /// Texte lu : `student:` ou `analysis:`, puis sa version.
    pub text: String,
    pub key: RequestKey,
    pub form: DraftForm,
    pub doubts: Vec<Doubt>,
}

/// Stockage des brouillons, un par document au plus. Chaque accès porte le profil
/// propriétaire.
pub trait CourseDrafts {
    type Error;

    /// Efface les brouillons de ce profil, non acceptés, inchangés depuis `before_utc`
    /// compris.
    fn purge_drafts(&self, owner: &ProfileId, before_utc: i64) -> Result<(), Self::Error>;
    /// Enregistre un premier brouillon. S'il y en a déjà un, le rend sans rien écrire.
    /// `Stale` si les pages ou le texte ont changé depuis sa lecture.
    fn insert_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        first: &FirstDraft,
        now_utc: i64,
    ) -> Result<Write<CourseDraft>, Self::Error>;
    fn load_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Option<CourseDraft>, Self::Error>;
    /// Refusé si le brouillon est accepté. `Stale` si le brouillon, les pages ou le texte
    /// ne sont plus ceux de `seen` : l'élève n'a pas relu avec ce qui a changé.
    fn save_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        form: &DraftForm,
        now_utc: i64,
    ) -> Result<Write<CourseDraft>, Self::Error>;
    /// En une seule transaction : revérifie que le brouillon est là, à cette version et
    /// à jour, cherche les doublons, puis crée `form` comme la saisie rapide. Une clé
    /// déjà aboutie rend le cours créé alors.
    fn accept_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        despite_duplicates: bool,
        form: &NewCourse,
    ) -> Result<Write<CreatedCourse>, Self::Error>;
    /// Faux s'il n'y avait pas de brouillon non accepté.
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
    // Lue avant le texte : des pages changées entre les deux refusent le brouillon.
    let content_version = (store.load_document(owner, document))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?
        .content_version;
    let texts = (store.load_texts(owner, document))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    let (origin, text) = [("student", texts.written), ("analysis", texts.extracted)]
        .into_iter()
        .filter_map(|(origin, text)| Some((origin, text?)))
        .find(|(_, text)| !text.outdated)
        .ok_or(Error::Invalid(Invalid::NoDocumentText))?;
    let today = profiles::today(store, owner, now_utc)?;
    let known = subjects::list(store, owner)?;
    let first = FirstDraft {
        content_version,
        text: format!("{origin}:{}", text.version),
        form: course_draft::propose(&text.passages, &known, today),
        key: store.new_request_key().map_err(Error::Storage)?,
        doubts: course_draft::doubts(&text.passages),
    };
    written(store.insert_draft(owner, document, &first, now_utc))
}

/// Remplace le contenu du brouillon : corriger un champ, retirer une notion mal lue,
/// rattacher à une matière existante. `seen` est celui du brouillon ouvert.
pub fn edit<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    seen: &Seen,
    form: DraftForm,
    now_utc: i64,
) -> Result<CourseDraft, Error<E>>
where
    S: CourseDrafts<Error = E> + Courses<Error = E> + Subjects<Error = E>,
{
    purge(store, owner, now_utc)?;
    if let Some(subject) = &form.subject {
        subjects::get(store, owner, subject)?;
        if let ChapterChoice::Existing(id) = &form.chapter
            && courses::chapter(store, owner, id)?.subject_id != *subject
        {
            return Err(Error::Invalid(Invalid::ChapterSubject));
        }
    }
    written(store.save_draft(owner, document, seen, &form, now_utc))
}

/// Abandonne le brouillon : aucun cours ni J n'est créé. Faux s'il n'y avait rien à
/// abandonner. Un brouillon accepté reste, avec son cours : sa clé empêche que le même
/// document en crée un second.
pub fn discard<S: CourseDrafts>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<bool, Error<S::Error>> {
    store.delete_draft(owner, document).map_err(Error::Storage)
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
    let Some(subject) = &draft.form.subject else {
        return Ok(Vec::new());
    };
    let mut chapters = Vec::new();
    for chapter in courses::chapters(store, owner, subject)? {
        let inside = courses::courses(store, owner, &chapter.id)?;
        chapters.push((chapter, inside));
    }
    let form = &draft.form;
    Ok(course_draft::same_courses(
        &form.chapter,
        &form.course,
        &chapters,
    ))
}

/// Crée le cours, ses notions et son J0 depuis le brouillon tel qu'enregistré.
/// `despite_duplicates` confirme après avoir montré [`duplicates`]. Sur un brouillon
/// déjà accepté, rend le même cours et le même J0 sans rien écrire.
pub fn accept<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    seen: &Seen,
    despite_duplicates: bool,
    now_utc: i64,
) -> Result<CreatedCourse, Error<E>>
where
    S: CourseDrafts<Error = E> + Documents<Error = E> + NewCourses<Error = E>,
{
    let draft = open(store, owner, document, now_utc)?.ok_or(Error::NotFound)?;
    if draft.key != seen.key {
        return Err(Error::Conflict);
    }
    if draft.accepted {
        // La clé seule suffit à retrouver le cours.
        return written(store.insert_new_course(owner, &draft.new_course()));
    }
    if draft.version != seen.version {
        return Err(Error::Conflict);
    }
    let form = new_course::prepared(draft.new_course())?;
    written(store.accept_draft(owner, document, seen, despite_duplicates, &form))
}
