//! Analyse facultative d'un document : aperçu, accord, tâche et reprise.
//!
//! Sans fournisseur ou sans activation, rien ne part et la saisie manuelle
//! ([`documents::write`](super::documents::write)) reste entière. Un client appelle
//! [`advance`] hors de son fil d'affichage, avec son propre `Store`, au lancement, après
//! chaque accord, annulation, coupure ou suppression, puis à l'heure que rend
//! [`next_due`] tant qu'il y en a une. Après une erreur, il attend au moins une minute.
//! L'ordre des écritures est décrit dans
//! `docs/documents.md`.
use super::{
    Error,
    courses::{Write, written},
};
use crate::{
    analysis::{Analyst, Failure, Known, Progress},
    domain::{
        course::NotionId,
        document::{PageEdit, PageId, Passage, Untrusted},
        extraction::{
            About, AgeBand, Answer, Cause, Consent, LEASE_SECONDS, LONGEST_WAIT,
            MAX_REFERENCE_BYTES, Material, Preview, Purpose, State, Task, digest, passages, wait,
        },
        marked_copy::{self, Question},
        mock_exam::{self, Asked, Brief, Mark, MockQuestion},
        new_course::RequestKey,
        picture::Picture,
        profile::{Invalid, ProfileId},
        redaction,
        support_draft::{self, Format, Proposed},
    },
};

/// Ce dont une demande est tirée. S'il change, ni l'envoi ni la réponse ne valent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stamp {
    /// `content_version` du document.
    Pages(i64),
    /// Rattachement de la copie, `content_version`, et version du texte de l'élève.
    Copy { key: String, pages: i64, text: i64 },
    /// Commande d'un sujet blanc, figée. Une page changée ou un exemple supprimé annule
    /// la tâche dans la même transaction.
    Plan,
    /// Brouillon de supports. Sa sélection est fixe : il n'est valable que si elle est
    /// encore entièrement dans ses sources.
    Excerpts,
}

/// Document prêt à être masqué, copie ou passages prêts à partir, lus d'un seul tenant.
pub struct Outgoing {
    pub stamp: Stamp,
    /// `None` si l'image ou les zones d'une page ne se relisent plus. Vide sans image.
    pub pages: Option<Vec<(PageId, Picture, PageEdit)>>,
    pub texts: Vec<Untrusted>,
    pub notions: Vec<(NotionId, String)>,
    pub brief: Option<Brief>,
    pub paper: Vec<Asked>,
    pub formats: Vec<Format>,
}

/// Suite d'une tâche, à écrire si elle est encore là où elle a été lue.
pub enum Step {
    /// Juste avant l'envoi. Rien ne doit avoir changé.
    Send(Stamp),
    /// Rien n'est parti : de nouveau en attente d'envoi.
    Requeue,
    /// Échange coupé : même état, à vérifier plus tard.
    Later,
    Wait {
        reference: Option<String>,
    },
    Finish(Vec<Passage>),
    /// Questions d'une copie. Si elle a changé, la tâche échoue et rien n'est gardé.
    Assess(Stamp, Vec<Question>),
    /// Correction d'un sujet blanc, aux mêmes conditions.
    Grade(Stamp, Vec<Mark>),
    Compose(Vec<MockQuestion>),
    /// Suggestions plausibles, à trier en les enregistrant. Le brouillon est relu avant.
    Propose(Vec<Proposed>),
    Fail(Cause),
}

/// Demande à faire effacer chez le fournisseur.
pub struct Erasure {
    pub key: String,
    pub reference: Option<String>,
}

pub trait Extractions {
    type Error;

    /// Activation en cours, différente à chaque fois. `None` si le profil n'existe pas.
    fn extraction_grant(&self, owner: &ProfileId) -> Result<Option<Option<String>>, Self::Error>;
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
        about: &About,
        purpose: Purpose,
    ) -> Result<Write<Outgoing>, Self::Error>;
    /// Origine de la réponse attendue d'une analyse de copie, et ses notions dans
    /// l'ordre de l'envoi.
    fn load_origin(
        &self,
        owner: &ProfileId,
        key: &RequestKey,
    ) -> Result<Option<(Stamp, Vec<NotionId>)>, Self::Error>;
    /// Enregistre l'accord et sa tâche. La même clé, ou une tâche semblable en cours,
    /// rend la tâche existante. Refusé si l'analyse est coupée ou le document modifié.
    fn insert_extraction(
        &self,
        owner: &ProfileId,
        consent: &Consent,
        outgoing: &Outgoing,
        now_utc: i64,
    ) -> Result<Write<Task>, Self::Error>;
    /// Dernière tâche de ce document ou brouillon. `Ok(None)` s'il n'existe pas.
    fn last_extraction(
        &self,
        owner: &ProfileId,
        about: &About,
    ) -> Result<Option<Option<Task>>, Self::Error>;
    /// Ferme d'abord les demandes expirées d'un type que cette version ne connaît pas.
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
        about: &About,
        now_utc: i64,
    ) -> Result<bool, Self::Error>;
    /// Heure du prochain pas possible avec ce fournisseur, tâche ou effacement, abandon
    /// compris. `None` s'il ne reste rien.
    fn next_extraction(
        &self,
        owner: &ProfileId,
        analyst: Option<&str>,
        now_utc: i64,
    ) -> Result<Option<i64>, Self::Error>;
    /// Effacements dus à ce fournisseur. Les trop anciens, de tous, sont abandonnés.
    fn due_erasures(
        &self,
        owner: &ProfileId,
        analyst: Option<&str>,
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
    grant(store, owner).map(|grant| grant.is_some())
}

fn grant<S: Extractions>(store: &S, owner: &ProfileId) -> Result<Option<String>, Error<S::Error>> {
    (store.extraction_grant(owner).map_err(Error::Storage)?).ok_or(Error::NotFound)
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

/// Coupe l'analyse, annule les tâches en cours et périme les accords pas encore
/// utilisés, même si elle est réactivée. Documents et textes restent.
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

/// Contenu tel qu'il partirait. `None` si une page ne se lit plus.
fn redacted(outgoing: &Outgoing) -> Option<Material> {
    let pages = (outgoing.pages.as_ref()?.iter())
        .map(|(_, picture, edit)| redaction::outgoing(picture, edit))
        .collect::<Option<_>>()?;
    let titles = outgoing.notions.iter().map(|(_, title)| title.clone());
    Some(Material {
        pages,
        texts: outgoing.texts.clone(),
        notions: titles.collect(),
        brief: outgoing.brief.clone(),
        paper: outgoing.paper.clone(),
        formats: outgoing.formats.clone(),
    })
}

/// Montre exactement ce qui partirait. N'écrit et n'envoie rien : refuser, c'est
/// abandonner l'aperçu. Le calcul est lourd. Pour [`Purpose::Assess`], le document est
/// rattaché à une évaluation et son texte relu par l'élève : seuls partent ce texte et
/// les titres des notions. Pour [`Purpose::Compose`], `about` est un sujet blanc préparé :
/// partent les textes relus de ses exemples, les titres de ses notions et sa consigne, avec
/// les noms de la matière et des chapitres.
/// Pour [`Purpose::Grade`], c'est la copie d'un sujet blanc : partent son texte relu, le
/// sujet et ses réponses attendues.
/// Pour [`Purpose::Propose`], `about` est un brouillon de supports : seuls partent ses
/// passages, les titres des notions choisies et les formats.
pub fn preview<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    about: impl Into<About>,
    purpose: Purpose,
) -> Result<Preview, Error<S::Error>> {
    let about = about.into();
    // Le document d'un autre est introuvable avant toute autre réponse.
    let outgoing = written(store.load_outgoing(owner, &about, purpose))?;
    let analyst = analyst.ok_or(Error::Invalid(Invalid::NoAnalyst))?;
    let grant = grant(store, owner)?.ok_or(Error::Invalid(Invalid::ExtractionOff))?;
    let material = redacted(&outgoing).ok_or(Error::Invalid(Invalid::DocumentPicture))?;
    let key = store.new_extraction_key().map_err(Error::Storage)?;
    Ok(Preview::new(
        key,
        grant,
        about,
        analyst.name().to_owned(),
        purpose,
        material,
    ))
}

/// Met l'envoi accepté en file, sans rien envoyer encore. À appeler au moment même du
/// geste : `now_utc` date l'accord. Le répéter rend la même tâche.
pub fn request<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    consent: &Consent,
    now_utc: i64,
) -> Result<Task, Error<S::Error>> {
    let outgoing = written(store.load_outgoing(owner, &consent.about, consent.purpose))?;
    let same = redacted(&outgoing)
        .is_some_and(|shown| digest(&consent.analyst, consent.purpose, &shown) == consent.digest);
    if !same {
        return Err(Error::Invalid(Invalid::PreviewChanged));
    }
    written(store.insert_extraction(owner, consent, &outgoing, now_utc))
}

/// Dernière tâche du document ou du brouillon, s'il y en a eu une.
pub fn status<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    about: impl Into<About>,
) -> Result<Option<Task>, Error<S::Error>> {
    (store
        .last_extraction(owner, &about.into())
        .map_err(Error::Storage)?)
    .ok_or(Error::NotFound)
}

/// Annule la tâche en cours. Une réponse arrivée ensuite est jetée. Faux si rien ne
/// courait.
pub fn cancel<S: Extractions>(
    store: &S,
    owner: &ProfileId,
    about: impl Into<About>,
    now_utc: i64,
) -> Result<bool, Error<S::Error>> {
    let about = about.into();
    status(store, owner, &about)?;
    (store.cancel_extraction(owner, &about, now_utc)).map_err(Error::Storage)
}

/// Quand rappeler [`advance`] : il reste une tâche, ou un effacement à obtenir du
/// fournisseur. Sans le fournisseur concerné, c'est l'heure de leur abandon. `None`
/// s'il ne reste rien.
pub fn next_due<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    now_utc: i64,
) -> Result<Option<i64>, Error<S::Error>> {
    (store.next_extraction(owner, analyst.map(Analyst::name), now_utc)).map_err(Error::Storage)
}

/// Fait avancer d'un pas la plus ancienne tâche due, et rend son nouvel état. `None` si
/// rien n'est dû, ou si un autre fil s'en est chargé. Demande ensuite les effacements
/// dus. Bloque le temps des échanges avec le fournisseur, sans tenir la base pendant ce
/// temps. `clock` rend l'heure UTC : elle est relue juste avant chaque écriture, car
/// masquer les pages puis attendre le réseau prend du temps.
pub fn advance<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    clock: &dyn Fn() -> i64,
) -> Result<Option<Task>, Error<S::Error>> {
    let advanced = exchange(store, analyst, owner, clock);
    let erased = erase(store, analyst, owner, clock);
    let task = advanced?;
    erased.map(|()| task)
}

fn exchange<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    clock: &dyn Fn() -> i64,
) -> Result<Option<Task>, Error<S::Error>> {
    let now = clock();
    let due = store.due_extraction(owner, analyst.map(Analyst::name), now);
    let Some(task) = due.map_err(Error::Storage)? else {
        return Ok(None);
    };
    let step = |task: &Task, step: Step, now: i64, next: i64| {
        (store.step_extraction(owner, task, step, now, next)).map_err(Error::Storage)
    };
    let fail = |task: &Task, cause: Cause| step(task, Step::Fail(cause), now, now);
    if task.expired(now) {
        return fail(&task, Cause::Expired);
    }
    // L'accord ne vaut que pour le fournisseur montré : sans lui, la tâche attend.
    let Some(analyst) = analyst.filter(|analyst| analyst.name() == task.analyst) else {
        return Ok(None);
    };
    let outgoing = store.load_outgoing(owner, &task.about, task.purpose);
    let outgoing = match outgoing.map_err(Error::Storage)? {
        Write::Done(outgoing) => outgoing,
        // Copie détachée, texte à relire, ou passage disparu.
        Write::Refused(_) => return fail(&task, Cause::Changed),
        Write::Missing | Write::Stale => return Ok(None),
    };
    // Une page abîmée arrête sa tâche, sans retenir celles des autres documents.
    let Some(pages) = &outgoing.pages else {
        return fail(&task, Cause::Unreadable);
    };
    let ids: Vec<PageId> = pages.iter().map(|(id, ..)| id.clone()).collect();
    let queued = task.state == State::Queued;
    let (task, answer) = if queued {
        let ready = redacted(&outgoing)
            .filter(|ready| digest(&task.analyst, task.purpose, ready) == task.digest);
        let Some(ready) = ready else {
            return fail(&task, Cause::Changed);
        };
        // La réponse serait jetée : autant ne rien envoyer.
        if matches!(outgoing.stamp, Stamp::Copy { .. }) {
            let origin = store.load_origin(owner, &task.key);
            let origin = origin.map_err(Error::Storage)?;
            if origin.is_none_or(|(stamp, _)| stamp != outgoing.stamp) {
                return fail(&task, Cause::Changed);
            }
        }
        // Écrit avant d'envoyer : un arrêt pendant l'envoi laisse une trace. Le délai
        // laissé à l'envoi part d'ici, pas du début du calcul.
        let send = Step::Send(outgoing.stamp.clone());
        let start = clock();
        let Some(sending) = step(&task, send, start, start + LEASE_SECONDS)? else {
            return Ok(None);
        };
        let answer = analyst.submit(&sending.request(ready)).map(Known::Found);
        (sending, answer)
    } else {
        let answer = analyst.check(task.key.as_str(), task.reference.as_deref());
        (task, answer)
    };
    let now = clock();
    let later = |retry_after| now + wait(now - task.consented_utc, retry_after);
    let (next, at) = match answer {
        Ok(Known::Found(Progress::Pending { reference })) => match reference {
            Some(long) if long.len() > MAX_REFERENCE_BYTES => {
                (Step::Fail(Cause::Incompatible), now)
            }
            reference => (Step::Wait { reference }, later(None)),
        },
        Ok(Known::Found(Progress::Done(answer))) => {
            let step = match (task.purpose, answer) {
                (Purpose::Transcribe, Answer::Text(reads)) => {
                    passages(&ids, reads).map(Step::Finish)
                }
                (Purpose::Assess, Answer::Questions(raw)) => {
                    let origin = store.load_origin(owner, &task.key);
                    match origin.map_err(Error::Storage)? {
                        Some((stamp, notions)) if stamp == outgoing.stamp => {
                            marked_copy::questions(raw, &notions, &outgoing.texts)
                                .map(|questions| Step::Assess(stamp, questions))
                        }
                        _ => Some(Step::Fail(Cause::Changed)),
                    }
                }
                (Purpose::Grade, Answer::Grades(raw)) => {
                    let origin = store.load_origin(owner, &task.key);
                    match origin.map_err(Error::Storage)? {
                        Some((stamp, _)) if stamp == outgoing.stamp => {
                            mock_exam::graded(raw, &outgoing.paper, &outgoing.texts)
                                .map(|marks| Step::Grade(stamp, marks))
                        }
                        _ => Some(Step::Fail(Cause::Changed)),
                    }
                }
                (Purpose::Compose, Answer::Subject(raw)) => {
                    let notions: Vec<_> = outgoing.notions.iter().map(|(n, _)| n.clone()).collect();
                    // Notions et exemples doivent être ceux de l'envoi, pour y relier et y
                    // comparer les questions. L'empreinte couvre toute la demande : un
                    // chapitre renommé entre-temps demande aussi un nouvel accord.
                    let same = redacted(&outgoing).is_some_and(|sent| {
                        digest(&task.analyst, task.purpose, &sent) == task.digest
                    });
                    (outgoing.brief.as_ref()).map(|brief| {
                        if !same {
                            return Step::Fail(Cause::Changed);
                        }
                        mock_exam::composed(raw, brief, &notions, &outgoing.texts)
                            .map_or_else(Step::Fail, Step::Compose)
                    })
                }
                (Purpose::Propose, Answer::Supports(raw)) => {
                    let (texts, notions) = (outgoing.texts.len(), outgoing.notions.len());
                    support_draft::plausible(&raw, texts, notions).then_some(Step::Propose(raw))
                }
                _ => None,
            };
            (step.unwrap_or(Step::Fail(Cause::Incompatible)), now)
        }
        // Jamais reçue : l'accord donné vaut encore, et rien n'a été traité.
        Ok(Known::Absent) if task.state == State::Sending => (Step::Requeue, now),
        Ok(Known::Absent | Known::Unknown) => (Step::Fail(Cause::Interrupted), now),
        Err(Failure::NotSent { retry_after }) if queued => (Step::Requeue, later(retry_after)),
        Err(Failure::NotSent { retry_after }) => (Step::Later, later(retry_after)),
        Err(Failure::Uncertain) => (Step::Later, later(None)),
        Err(Failure::Refused) => (Step::Fail(Cause::Refused), now),
        Err(Failure::Incompatible) => (Step::Fail(Cause::Incompatible), now),
    };
    step(&task, next, now, at)
}

/// Demande au fournisseur d'effacer ce qu'il garde des demandes closes. Un échec sera
/// retenté, sans gêner la suite.
fn erase<S: Extractions>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    owner: &ProfileId,
    clock: &dyn Fn() -> i64,
) -> Result<(), Error<S::Error>> {
    let due = store.due_erasures(owner, analyst.map(Analyst::name), clock());
    let due = due.map_err(Error::Storage)?;
    let Some(analyst) = analyst else {
        return Ok(());
    };
    for Erasure { key, reference } in due {
        let retry = match analyst.erase(&key, reference.as_deref()) {
            Ok(()) => None,
            Err(_) => Some(clock() + LONGEST_WAIT),
        };
        (store.settle_erasure(owner, &key, retry)).map_err(Error::Storage)?;
    }
    Ok(())
}
