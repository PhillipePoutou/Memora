//! Copie corrigée (MJ-IA-003) : la rattacher à son évaluation, relire ses questions, puis
//! répondre à ce que son écart avec l'auto-évaluation suggère.
//!
//! L'analyse facultative passe par [`extractions`](super::extractions), avec
//! [`Purpose::Assess`](crate::domain::extraction::Purpose::Assess) ; sans elle, l'élève
//! saisit les questions lui-même. Rien ici n'écrit la note de l'évaluation ni le score
//! d'un J. Seule [`accept`] touche un cycle : elle avance sa prochaine date.
use super::{
    Error,
    courses::{Write, written},
    documents::Documents,
    profiles::{self, Profiles},
};
use crate::domain::{
    document::DocumentId,
    exam::ExamId,
    marked_copy::{self, Decision, MarkedCopy, Question, Seen, Suggestion},
    profile::ProfileId,
};
use chrono::NaiveDate;

/// Stockage des copies, une évaluation au plus par document. Chaque accès porte le profil
/// propriétaire.
pub trait MarkedCopies {
    type Error;

    /// Rattacher à une autre évaluation efface les questions. À la même, ne change rien.
    fn attach_copy(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        exam: &ExamId,
    ) -> Result<Write<MarkedCopy>, Self::Error>;
    /// Faux si le document n'était pas rattaché.
    fn detach_copy(&self, owner: &ProfileId, document: &DocumentId) -> Result<bool, Self::Error>;
    fn load_copy(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Option<MarkedCopy>, Self::Error>;
    /// `None` si l'évaluation n'existe pas.
    fn list_copies(
        &self,
        owner: &ProfileId,
        exam: &ExamId,
    ) -> Result<Option<Vec<DocumentId>>, Self::Error>;
    /// Écrit les questions de l'élève, sans toucher à celles de l'analyse. `Stale` si les
    /// questions, le texte, les pages ou le rattachement ne sont plus ceux de `seen`.
    fn save_questions(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        questions: &[Question],
    ) -> Result<Write<MarkedCopy>, Self::Error>;
    /// Calculées au jour `today`, sans rien écrire. `None` sans copie.
    fn list_suggestions(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        today: NaiveDate,
    ) -> Result<Option<Vec<Suggestion>>, Self::Error>;
    /// En une seule transaction : rend la réponse déjà donnée s'il y en a une, sinon
    /// recalcule la proposition, l'exige identique à `shown`, puis enregistre la réponse
    /// et, si elle est acceptée, avance le J.
    fn decide_suggestion(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        shown: &Suggestion,
        accepted: bool,
        today: NaiveDate,
    ) -> Result<Write<Decision>, Self::Error>;
}

/// Rattache un document à une évaluation du profil. Ses chapitres sont ceux de la copie,
/// et suivent l'évaluation si elle change.
pub fn attach<S: MarkedCopies>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    exam: &ExamId,
) -> Result<MarkedCopy, Error<S::Error>> {
    written(store.attach_copy(owner, document, exam))
}

/// Détache le document et efface ses questions. Le document, son texte, l'évaluation et
/// un J déjà avancé restent.
pub fn detach<S: MarkedCopies>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<bool, Error<S::Error>> {
    store.detach_copy(owner, document).map_err(Error::Storage)
}

/// La copie, si le document est rattaché à une évaluation.
pub fn open<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<MarkedCopy>, Error<E>>
where
    S: MarkedCopies<Error = E> + Documents<Error = E>,
{
    // Le document d'un autre est introuvable, pas seulement sans évaluation.
    (store.load_document(owner, document))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    store.load_copy(owner, document).map_err(Error::Storage)
}

/// Documents rattachés à cette évaluation.
pub fn of_exam<S: MarkedCopies>(
    store: &S,
    owner: &ProfileId,
    exam: &ExamId,
) -> Result<Vec<DocumentId>, Error<S::Error>> {
    (store.list_copies(owner, exam))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Enregistre les questions saisies ou corrigées par l'élève. `Question::confirmed` est à
/// lui : un client ne le met à vrai que sur son geste. Sans cela, des nombres absents de la
/// copie restent à vérifier. `seen` est celui de la copie ouverte.
pub fn correct<S: MarkedCopies>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    seen: &Seen,
    questions: &[Question],
) -> Result<MarkedCopy, Error<S::Error>> {
    marked_copy::checked(questions).map_err(Error::Invalid)?;
    written(store.save_questions(owner, document, seen, questions))
}

/// Écarts importants entre la copie et l'auto-évaluation, avec ce qui est proposé. À
/// montrer avec [`marked_copy::ADVICE`]. N'écrit rien : ignorer, c'est ne rien appeler.
pub fn suggestions<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<Vec<Suggestion>, Error<E>>
where
    S: MarkedCopies<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    (store.list_suggestions(owner, document, today))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)
}

/// Avance le prochain J à la date montrée. Son palier, ses scores et ses règles ne
/// changent pas, et le déplacement s'annule comme un autre
/// ([`reschedule::undo`](super::reschedule::undo)). `Conflict` si quoi que ce soit a
/// changé depuis : la proposition est à relire. Accepter deux fois n'avance qu'une fois.
pub fn accept<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    shown: &Suggestion,
    now_utc: i64,
) -> Result<Decision, Error<E>>
where
    S: MarkedCopies<Error = E> + Profiles<Error = E>,
{
    decide(store, owner, document, shown, true, now_utc)
}

/// Refuse la proposition, qui ne revient plus. Aucun cycle ne change.
pub fn refuse<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    shown: &Suggestion,
    now_utc: i64,
) -> Result<Decision, Error<E>>
where
    S: MarkedCopies<Error = E> + Profiles<Error = E>,
{
    decide(store, owner, document, shown, false, now_utc)
}

fn decide<S, E>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    shown: &Suggestion,
    accepted: bool,
    now_utc: i64,
) -> Result<Decision, Error<E>>
where
    S: MarkedCopies<Error = E> + Profiles<Error = E>,
{
    let today = profiles::today(store, owner, now_utc)?;
    written(store.decide_suggestion(owner, document, shown, accepted, today))
}
