//! Analyse facultative d'un document : aperçu, accord, tâche et reprise.
//!
//! Sans fournisseur ou sans activation, rien ne part et la saisie manuelle
//! ([`documents::write`](super::documents::write)) reste entière. Un client appelle
//! [`advance`] hors de son fil d'affichage, avec son propre `Store`, tant qu'une tâche
//! court ou au lancement. L'ordre des écritures est décrit dans `docs/documents.md`.
use super::{
    Error,
    courses::{Write, written},
};
use crate::{
    analysis::{Analyst, Failure, Known, Progress},
    domain::{
        document::{DocumentId, PageEdit, PageId, Passage},
        extraction::{
            AgeBand, Cause, Consent, LEASE_SECONDS, LONGEST_WAIT, Preview, Purpose, State, Task,
            digest, passages, wait,
        },
        new_course::RequestKey,
        picture::Picture,
        profile::{Invalid, ProfileId},
        redaction,
    },
};

/// Document prêt à être masqué, lu d'un seul tenant.
pub struct Outgoing {
    pub content_version: i64,
    pub pages: Vec<(PageId, Picture, PageEdit)>,
}

/// Suite d'une tâche, à écrire si elle est encore là où elle a été lue.
pub enum Step {
    /// Juste avant l'envoi. Le document doit être resté à cette version.
    Send {
        content_version: i64,
    },
    /// Rien n'est parti : de nouveau en attente d'envoi.
    Requeue,
    /// Échange coupé : même état, à vérifier plus tard.
    Later,
    Wait {
        reference: Option<String>,
    },
    Finish(Vec<Passage>),
    Fail(Cause),
}

/// Demande à faire effacer chez le fournisseur.
pub struct Erasure {
    pub key: String,
    pub reference: Option<String>,
}

pub trait Extractions {
    type Error;

    /// `None` si le profil n'existe pas.
    fn extraction_allowed(&self, owner: &ProfileId) -> Result<Option<bool>, Self::Error>;
    /// Couper annule aussi les tâches en cours. Faux si le profil n'existe pas.
    fn allow_extraction(
        &self,
        owner: &ProfileId,
        allowed: bool,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
    fn new_extraction_key(&self) -> Result<RequestKey, Self::Error>;
    fn load_outgoing(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Option<Outgoing>, Self::Error>;
    /// Enregistre l'accord et sa tâche. La même clé, ou une tâche semblable en cours,
    /// rend la tâche existante. Refusé si l'analyse est coupée ou le document modifié.
    fn insert_extraction(
        &self,
        owner: &ProfileId,
        consent: &Consent,
        content_version: i64,
        now_utc: i64,
    ) -> Result<Write<Task>, Self::Error>;
    /// Dernière tâche du document. `Ok(None)` si le document n'existe pas.
    fn last_extraction(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
    ) -> Result<Option<Option<Task>>, Self::Error>;
    /// Plus ancienne tâche en cours dont l'heure est venue, pour ce fournisseur, ou
    /// expirée.
    fn due_extraction(
        &self,
        owner: &ProfileId,
        analyst: Option<&str>,
        now_utc: i64,
    ) -> Result<Option<Task>, Self::Error>;
    /// Écrit la suite si la tâche n'a changé ni d'état ni d'envoi. `None` sinon : un
    /// autre fil l'a prise, ou elle est annulée ou supprimée.
    fn step_extraction(
        &self,
        owner: &ProfileId,
        task: &Task,
        step: Step,
        now_utc: i64,
        next_utc: i64,
    ) -> Result<Option<Task>, Self::Error>;
    fn cancel_extraction(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
    /// Effacements dus à ce fournisseur. Les trop anciens sont abandonnés.
    fn due_erasures(
        &self,
        owner: &ProfileId,
        analyst: &str,
        now_utc: i64,
    ) -> Result<Vec<Erasure>, Self::Error>;
    /// `retry_utc` absent : c'est effacé.
    fn settle_erasure(
        &self,
        owner: &ProfileId,
        key: &str,
        retry_utc: Option<i64>,
    ) -> Result<(), Self::Error>;
}

/// Coupée au départ, pour tous.
pub fn is_enabled<S: Extractions>(store: &S, owner: &ProfileId) -> Result<bool, Error<S::Error>> {
    (store.extraction_allowed(owner).map_err(Error::Storage)?).ok_or(Error::NotFound)
}

/// Active l'analyse pour ce profil. Avant 15 ans, ou sans réponse, elle reste fermée
/// tant que l'accord parental ne peut pas être recueilli. N'envoie rien : chaque envoi
/// demande encore son aperçu et son accord.
pub fn enable<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    age: Option<AgeBand>,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    if age != Some(AgeBand::From15) {
        return Err(Error::Invalid(Invalid::ParentalConsent));
    }
    analyst.ok_or(Error::Invalid(Invalid::NoAnalyst))?;
    allow(store, owner, true, now_utc)
}

/// Coupe l'analyse et annule les tâches en cours. Documents et textes restent.
pub fn disable<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    allow(store, owner, false, now_utc)
}

fn allow<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    allowed: bool,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    match store.allow_extraction(owner, allowed, now_utc) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::NotFound),
        Err(cause) => Err(Error::Storage(cause)),
    }
}

/// Pages telles qu'elles partiraient. `None` si l'une ne se lit plus.
fn redacted(outgoing: &Outgoing) -> Option<Vec<Picture>> {
    (outgoing.pages.iter())
        .map(|(_, picture, edit)| redaction::outgoing(picture, edit))
        .collect()
}

/// Montre exactement ce qui partirait. N'écrit et n'envoie rien : refuser, c'est
/// abandonner l'aperçu. Le calcul est lourd.
pub fn preview<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    document: &DocumentId,
    purpose: Purpose,
) -> Result<Preview, Error<S::Error>> {
    // Le document d'un autre est introuvable avant toute autre réponse.
    let outgoing = (store
        .load_outgoing(owner, document)
        .map_err(Error::Storage)?)
    .ok_or(Error::NotFound)?;
    let analyst = analyst.ok_or(Error::Invalid(Invalid::NoAnalyst))?;
    if !is_enabled(store, owner)? {
        return Err(Error::Invalid(Invalid::ExtractionOff));
    }
    let pages = redacted(&outgoing).ok_or(Error::Invalid(Invalid::DocumentPicture))?;
    let key = store.new_extraction_key().map_err(Error::Storage)?;
    Ok(Preview::new(
        key,
        document.clone(),
        analyst.name().to_owned(),
        purpose,
        pages,
    ))
}

/// Met l'envoi accepté en file, sans rien envoyer encore. Le répéter rend la même tâche.
pub fn request<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    consent: &Consent,
    now_utc: i64,
) -> Result<Task, Error<S::Error>> {
    let outgoing = (store.load_outgoing(owner, &consent.document))
        .map_err(Error::Storage)?
        .ok_or(Error::NotFound)?;
    let same = redacted(&outgoing)
        .is_some_and(|pages| digest(&consent.analyst, consent.purpose, &pages) == consent.digest);
    if !same {
        return Err(Error::Invalid(Invalid::PreviewChanged));
    }
    written(store.insert_extraction(owner, consent, outgoing.content_version, now_utc))
}

/// Dernière tâche du document, s'il y en a eu une.
pub fn status<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<Task>, Error<S::Error>> {
    (store
        .last_extraction(owner, document)
        .map_err(Error::Storage)?)
    .ok_or(Error::NotFound)
}

/// Annule la tâche en cours. Une réponse arrivée ensuite est jetée. Faux si rien ne
/// courait.
pub fn cancel<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    document: &DocumentId,
    now_utc: i64,
) -> Result<bool, Error<S::Error>> {
    status(store, owner, document)?;
    (store.cancel_extraction(owner, document, now_utc)).map_err(Error::Storage)
}

/// Fait avancer d'un pas la plus ancienne tâche due, et rend son nouvel état. `None` si
/// rien n'est dû, ou si un autre fil s'en est chargé. Bloque le temps d'un échange avec
/// le fournisseur, sans tenir la base pendant ce temps.
pub fn advance<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<Option<Task>, Error<S::Error>> {
    if let Some(analyst) = analyst {
        erase(store, analyst, owner, now_utc)?;
    }
    let due = store.due_extraction(owner, analyst.map(Analyst::name), now_utc);
    let Some(task) = due.map_err(Error::Storage)? else {
        return Ok(None);
    };
    let step = |task: &Task, step: Step, next_utc: i64| {
        (store.step_extraction(owner, task, step, now_utc, next_utc)).map_err(Error::Storage)
    };
    if task.expired(now_utc) {
        return step(&task, Step::Fail(Cause::Expired), now_utc);
    }
    // L'accord ne vaut que pour le fournisseur montré : sans lui, la tâche attend.
    let Some(analyst) = analyst.filter(|analyst| analyst.name() == task.analyst) else {
        return Ok(None);
    };
    let outgoing = store.load_outgoing(owner, &task.document);
    let Some(outgoing) = outgoing.map_err(Error::Storage)? else {
        return Ok(None);
    };
    let queued = task.state == State::Queued;
    let (task, answer) = if queued {
        let pages = redacted(&outgoing)
            .filter(|pages| digest(&task.analyst, task.purpose, pages) == task.digest);
        let Some(pages) = pages else {
            return step(&task, Step::Fail(Cause::Changed), now_utc);
        };
        // Écrit avant d'envoyer : un arrêt pendant l'envoi laisse une trace.
        let content_version = outgoing.content_version;
        let send = Step::Send { content_version };
        let Some(sending) = step(&task, send, now_utc + LEASE_SECONDS)? else {
            return Ok(None);
        };
        let answer = analyst.submit(&sending.request(pages)).map(Known::Found);
        (sending, answer)
    } else {
        let answer = analyst.check(task.key.as_str(), task.reference.as_deref());
        (task, answer)
    };
    let later = |retry_after| now_utc + wait(now_utc - task.consented_utc, retry_after);
    let (next, at) = match answer {
        Ok(Known::Found(Progress::Pending { reference })) => {
            (Step::Wait { reference }, later(None))
        }
        Ok(Known::Found(Progress::Done(reads))) => {
            let pages: Vec<PageId> = outgoing.pages.into_iter().map(|(id, ..)| id).collect();
            let step =
                passages(&pages, reads).map_or(Step::Fail(Cause::Incompatible), Step::Finish);
            (step, now_utc)
        }
        // Jamais reçue : l'accord donné vaut encore, et rien n'a été traité.
        Ok(Known::Absent) if task.state == State::Sending => (Step::Requeue, now_utc),
        Ok(Known::Absent | Known::Unknown) => (Step::Fail(Cause::Interrupted), now_utc),
        Err(Failure::NotSent { retry_after }) if queued => (Step::Requeue, later(retry_after)),
        Err(Failure::NotSent { retry_after }) => (Step::Later, later(retry_after)),
        Err(Failure::Uncertain) => (Step::Later, later(None)),
        Err(Failure::Refused) => (Step::Fail(Cause::Refused), now_utc),
        Err(Failure::Incompatible) => (Step::Fail(Cause::Incompatible), now_utc),
    };
    step(&task, next, at)
}

/// Demande au fournisseur d'effacer ce qu'il garde des demandes closes. Un échec sera
/// retenté, sans gêner la suite.
fn erase<S: Extractions>(
    store: &S,
    analyst: &dyn Analyst,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    let due = store.due_erasures(owner, analyst.name(), now_utc);
    for Erasure { key, reference } in due.map_err(Error::Storage)? {
        let retry = match analyst.erase(&key, reference.as_deref()) {
            Ok(()) => None,
            Err(_) => Some(now_utc + LONGEST_WAIT),
        };
        (store.settle_erasure(owner, &key, retry)).map_err(Error::Storage)?;
    }
    Ok(())
}
